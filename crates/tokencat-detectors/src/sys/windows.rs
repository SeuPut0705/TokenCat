//! Win32 FFI: established TCP connections with owning pids, process image names and NTFS file ids.
//!
//! This is the only module in the crate allowed to use `unsafe`; every block is a direct Win32 call or a
//! bounds-checked read of the buffer that call filled.
#![allow(unsafe_code)]

use std::fs::OpenOptions;
use std::io;
use std::mem::{offset_of, size_of};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP_STATE_ESTAB, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use crate::env::FileIdentity;
use crate::os_llm::{ProcessDetails, SocketInspector, TcpConnection};

/// Established IPv4 + IPv6 TCP connections from `GetExtendedTcpTable`, and process names from
/// `QueryFullProcessImageNameW`. Needs no admin rights; processes of other users may lack a name.
#[derive(Debug, Default)]
pub struct WindowsSocketInspector;

impl SocketInspector for WindowsSocketInspector {
    fn established_connections(&self) -> io::Result<Vec<TcpConnection>> {
        let mut out = Vec::new();
        let v4 = fetch_table(AF_INET.into())?;
        for row in
            table_rows::<MIB_TCPROW_OWNER_PID>(&v4, offset_of!(MIB_TCPTABLE_OWNER_PID, table))
        {
            if row.dwState != MIB_TCP_STATE_ESTAB as u32 {
                continue;
            }
            out.push(TcpConnection {
                pid: row.dwOwningPid,
                local: v4_addr(row.dwLocalAddr, row.dwLocalPort),
                remote: v4_addr(row.dwRemoteAddr, row.dwRemotePort),
            });
        }
        // IPv6 may be disabled; that is not an error for the IPv4 results.
        match fetch_table(AF_INET6.into()) {
            Ok(v6) => {
                for row in table_rows::<MIB_TCP6ROW_OWNER_PID>(
                    &v6,
                    offset_of!(MIB_TCP6TABLE_OWNER_PID, table),
                ) {
                    if row.dwState != MIB_TCP_STATE_ESTAB as u32 {
                        continue;
                    }
                    out.push(TcpConnection {
                        pid: row.dwOwningPid,
                        local: v6_addr(row.ucLocalAddr, row.dwLocalPort),
                        remote: v6_addr(row.ucRemoteAddr, row.dwRemotePort),
                    });
                }
            }
            Err(err) => tracing::debug!(%err, "IPv6 TCP table unavailable"),
        }
        Ok(out)
    }

    fn process_details(&self, pid: u32) -> Option<ProcessDetails> {
        let exe = process_image_path(pid)?;
        Some(ProcessDetails::from_exe_path(exe))
    }
}

/// Network-order address and port fields of a `MIB_TCPROW_OWNER_PID`.
fn v4_addr(addr: u32, port: u32) -> SocketAddr {
    SocketAddr::new(
        IpAddr::V4(Ipv4Addr::from(addr.to_ne_bytes())),
        net_port(port),
    )
}

fn v6_addr(addr: [u8; 16], port: u32) -> SocketAddr {
    SocketAddr::new(IpAddr::V6(Ipv6Addr::from(addr)), net_port(port))
}

/// The port lives in the low 16 bits in network byte order.
fn net_port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

/// Calls `GetExtendedTcpTable` until the buffer is large enough. `u64` storage keeps the table aligned.
fn fetch_table(family: u32) -> io::Result<Vec<u64>> {
    let mut buf: Vec<u64> = Vec::new();
    let mut size: u32 = 0;
    for _ in 0..8 {
        let ptr = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            buf.as_mut_ptr().cast()
        };
        // SAFETY: `ptr` is null with `size == 0`, or points to `buf`, which holds exactly `size` bytes.
        let rc = unsafe {
            GetExtendedTcpTable(
                ptr,
                &mut size,
                0,
                family,
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        match rc {
            NO_ERROR => return Ok(buf),
            ERROR_INSUFFICIENT_BUFFER => {
                // Connections can appear between calls; leave headroom.
                let words = (size as usize).div_ceil(8) + 256;
                buf = vec![0u64; words];
                size = u32::try_from(words * 8).unwrap_or(u32::MAX);
            }
            other => return Err(io::Error::from_raw_os_error(other as i32)),
        }
    }
    Err(io::Error::other("TCP table kept growing"))
}

/// Reads the rows of a `MIB_TCP*TABLE_OWNER_PID` (`dwNumEntries` followed by rows at `rows_offset`), never
/// past the end of `buf`.
fn table_rows<T: Copy>(buf: &[u64], rows_offset: usize) -> Vec<T> {
    let bytes = buf.len() * 8;
    if bytes < rows_offset {
        return Vec::new();
    }
    let base = buf.as_ptr().cast::<u8>();
    // SAFETY: the buffer holds at least 4 bytes (rows_offset >= 4) and is 8-byte aligned.
    let declared = unsafe { base.cast::<u32>().read() } as usize;
    let fits = (bytes - rows_offset) / size_of::<T>();
    (0..declared.min(fits))
        .map(|i| {
            // SAFETY: row `i` lies entirely within `buf` because `i < fits`.
            unsafe {
                base.add(rows_offset + i * size_of::<T>())
                    .cast::<T>()
                    .read_unaligned()
            }
        })
        .collect()
}

/// Full Win32 path of `pid`'s executable, or `None` when the process is gone or protected.
fn process_image_path(pid: u32) -> Option<String> {
    if pid == 0 || pid == 4 {
        return None; // System Idle Process and System have no image path.
    }
    // SAFETY: plain Win32 call; a null handle signals failure.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut result = None;
    for capacity in [1024usize, 32_768] {
        let mut buf = vec![0u16; capacity];
        let mut len = capacity as u32;
        // SAFETY: `buf` has room for `len` UTF-16 units; `len` receives the written length.
        let ok = unsafe {
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
        };
        if ok != 0 {
            result = Some(String::from_utf16_lossy(
                &buf[..(len as usize).min(capacity)],
            ));
            break;
        }
        if io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            break;
        }
    }
    // SAFETY: `handle` came from a successful OpenProcess and is closed exactly once.
    unsafe { CloseHandle(handle) };
    result
}

/// NTFS/ReFS volume serial number + 64-bit file index of `path`.
pub(crate) fn file_identity(path: &Path) -> io::Result<FileIdentity> {
    // Access 0 = attributes only; backup semantics lets the same call open directories. The default share
    // mode lets writers keep appending to the log file meanwhile.
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` is an open handle for the duration of the call and `info` is a valid out-pointer.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FileIdentity {
        volume: u64::from(info.dwVolumeSerialNumber),
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn decodes_network_order_fields() {
        // 127.0.0.1:11434 as stored in MIB_TCPROW_OWNER_PID on a little-endian host.
        let addr = u32::from_ne_bytes([127, 0, 0, 1]);
        let port = u32::from(11434u16.to_be());
        assert_eq!(v4_addr(addr, port), "127.0.0.1:11434".parse().unwrap());
    }

    #[test]
    fn real_table_sees_own_loopback_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = listener.local_addr().unwrap();
        let _client = std::net::TcpStream::connect(target).unwrap();
        let _server = listener.accept().unwrap();
        let conns = WindowsSocketInspector.established_connections().unwrap();
        let me = std::process::id();
        assert!(
            conns.iter().any(|c| c.pid == me && c.remote == target),
            "own established loopback connection is listed"
        );
        let details = WindowsSocketInspector.process_details(me).unwrap();
        assert!(
            details
                .exe_path
                .unwrap()
                .to_ascii_lowercase()
                .ends_with(".exe")
        );
    }
}
