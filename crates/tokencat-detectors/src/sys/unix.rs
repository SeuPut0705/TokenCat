//! Unix backend: `/proc/net/tcp{,6}` + `/proc/<pid>/fd` where procfs exists (Linux), `lsof` otherwise (macOS).
//!
//! Without root only the current user's processes are visible, which covers the agents TokenCat tracks.
//! Every failure degrades to "no connections" or an `io::Error`; nothing here panics.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use super::parse::{parse_lsof, parse_proc_net_tcp, socket_inode};
use crate::os_llm::{ProcessDetails, SocketInspector, TcpConnection};
use crate::process_util::run_with_timeout;

/// Unix socket inspector. Remembers the command names `lsof` reported so `process_details` needs no
/// extra subprocess.
#[derive(Debug)]
pub struct UnixSocketInspector {
    lsof_timeout: Duration,
    lsof_names: Mutex<HashMap<u32, String>>,
}

impl Default for UnixSocketInspector {
    fn default() -> Self {
        Self {
            lsof_timeout: Duration::from_secs(5),
            lsof_names: Mutex::new(HashMap::new()),
        }
    }
}

impl UnixSocketInspector {
    fn has_procfs() -> bool {
        Path::new("/proc/net/tcp").exists()
    }

    fn procfs_connections() -> io::Result<Vec<TcpConnection>> {
        let mut rows = parse_proc_net_tcp(&fs::read_to_string("/proc/net/tcp")?);
        if let Ok(v6) = fs::read_to_string("/proc/net/tcp6") {
            rows.extend(parse_proc_net_tcp(&v6));
        }
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let wanted: HashSet<u64> = rows.iter().map(|r| r.inode).filter(|i| *i != 0).collect();
        let owners = socket_owners(&wanted);
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(TcpConnection {
                    pid: *owners.get(&r.inode)?,
                    local: r.local,
                    remote: r.remote,
                })
            })
            .collect())
    }

    fn lsof_connections(&self) -> io::Result<Vec<TcpConnection>> {
        let mut cmd = Command::new("lsof");
        // -n/-P: no DNS or port-name lookups; +c0: full command names; -F pcn: machine-readable fields.
        cmd.args(["-nP", "+c0", "-iTCP", "-sTCP:ESTABLISHED", "-Fpcn"]);
        let out = run_with_timeout(cmd, self.lsof_timeout)?;
        // lsof exits 1 when nothing matched; its output is still valid.
        let conns = parse_lsof(&String::from_utf8_lossy(&out.stdout));
        let mut names = self
            .lsof_names
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        names.clear();
        names.extend(conns.iter().map(|c| (c.pid, c.command.clone())));
        Ok(conns
            .into_iter()
            .map(|c| TcpConnection {
                pid: c.pid,
                local: c.local,
                remote: c.remote,
            })
            .collect())
    }
}

/// Maps socket inodes in `wanted` to the pid holding them by scanning readable `/proc/<pid>/fd` entries.
fn socket_owners(wanted: &HashSet<u64>) -> HashMap<u64, u32> {
    let mut owners = HashMap::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return owners;
    };
    for proc_entry in procs.filter_map(Result::ok) {
        let Some(pid) = proc_entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(fds) = fs::read_dir(proc_entry.path().join("fd")) else {
            continue; // Another user's process or already gone.
        };
        for fd in fds.filter_map(Result::ok) {
            if let Some(inode) = fs::read_link(fd.path())
                .ok()
                .and_then(|t| socket_inode(&t.to_string_lossy()))
                && wanted.contains(&inode)
            {
                owners.entry(inode).or_insert(pid);
            }
        }
        if owners.len() == wanted.len() {
            break;
        }
    }
    owners
}

impl SocketInspector for UnixSocketInspector {
    fn established_connections(&self) -> io::Result<Vec<TcpConnection>> {
        if Self::has_procfs() {
            Self::procfs_connections()
        } else {
            self.lsof_connections()
        }
    }

    fn process_details(&self, pid: u32) -> Option<ProcessDetails> {
        let proc_dir = Path::new("/proc").join(pid.to_string());
        if proc_dir.exists() {
            let exe_path = fs::read_link(proc_dir.join("exe"))
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
            let comm = fs::read_to_string(proc_dir.join("comm"))
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            return match (comm, exe_path) {
                (Some(name), exe_path) => Some(ProcessDetails { name, exe_path }),
                (None, Some(exe)) => Some(ProcessDetails::from_exe_path(exe)),
                (None, None) => None,
            };
        }
        let names = self
            .lsof_names
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        names.get(&pid).map(|name| ProcessDetails {
            name: name.clone(),
            exe_path: None,
        })
    }
}
