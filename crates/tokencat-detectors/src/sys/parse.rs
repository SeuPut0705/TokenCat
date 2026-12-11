//! Pure parsers for Unix socket tables (`/proc/net/tcp*`, `lsof -F`). Platform-independent so they are
//! tested on every host; only the Unix backend calls them in production.
#![cfg_attr(not(unix), allow(dead_code))]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// One `ESTABLISHED` row of `/proc/net/tcp` or `/proc/net/tcp6`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcTcpRow {
    pub local: SocketAddr,
    pub remote: SocketAddr,
    pub inode: u64,
}

/// `TCP_ESTABLISHED` in the kernel's `st` column.
const PROC_STATE_ESTABLISHED: &str = "01";

/// Parses `/proc/net/tcp` or `/proc/net/tcp6`, keeping established rows. Malformed lines are skipped.
pub(crate) fn parse_proc_net_tcp(text: &str) -> Vec<ProcTcpRow> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 10 || cols[3] != PROC_STATE_ESTABLISHED {
                return None;
            }
            Some(ProcTcpRow {
                local: parse_proc_addr(cols[1])?,
                remote: parse_proc_addr(cols[2])?,
                inode: cols[9].parse().ok()?,
            })
        })
        .collect()
}

/// `0100007F:2CAA` (IPv4) or 32 hex digits + port (IPv6). The kernel prints each 32-bit word of the address in
/// host byte order, so the words are converted back with native endianness.
fn parse_proc_addr(field: &str) -> Option<SocketAddr> {
    let (addr, port) = field.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let ip = match addr.len() {
        8 => IpAddr::V4(Ipv4Addr::from(
            u32::from_str_radix(addr, 16).ok()?.to_ne_bytes(),
        )),
        32 => {
            let mut bytes = [0u8; 16];
            for (i, chunk) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let word = u32::from_str_radix(addr.get(i * 8..i * 8 + 8)?, 16).ok()?;
                chunk.copy_from_slice(&word.to_ne_bytes());
            }
            IpAddr::V6(Ipv6Addr::from(bytes))
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

/// Extracts the inode from a `/proc/<pid>/fd/<n>` link target such as `socket:[12345]`.
pub(crate) fn socket_inode(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// One connection from `lsof -nP -iTCP -sTCP:ESTABLISHED -F pcn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LsofConnection {
    pub pid: u32,
    pub command: String,
    pub local: SocketAddr,
    pub remote: SocketAddr,
}

/// Parses `lsof -F pcn` field output (`p<pid>`, `c<command>`, `n<local>-><remote>` lines).
pub(crate) fn parse_lsof(text: &str) -> Vec<LsofConnection> {
    let mut out = Vec::new();
    let mut pid: Option<u32> = None;
    let mut command = String::new();
    for line in text.lines() {
        let Some(tag) = line.chars().next() else {
            continue;
        };
        let value = &line[tag.len_utf8()..];
        match tag {
            'p' => {
                pid = value.parse().ok();
                command.clear();
            }
            'c' => command = value.to_owned(),
            'n' => {
                let (Some(pid), Some((local, remote))) = (pid, value.split_once("->")) else {
                    continue;
                };
                if let (Some(local), Some(remote)) =
                    (parse_lsof_addr(local), parse_lsof_addr(remote))
                {
                    out.push(LsofConnection {
                        pid,
                        command: command.clone(),
                        local,
                        remote,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// `192.168.1.2:52345` or `[::1]:11434`.
fn parse_lsof_addr(s: &str) -> Option<SocketAddr> {
    let s = s.trim();
    s.parse().ok().or_else(|| {
        // lsof prints IPv6 without brackets on some versions: `::1:11434`.
        let (ip, port) = s.rsplit_once(':')?;
        Some(SocketAddr::new(ip.parse().ok()?, port.parse().ok()?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_net_tcp() {
        let lo = u32::from_ne_bytes([127, 0, 0, 1]);
        let remote = u32::from_ne_bytes([160, 79, 104, 10]);
        let text = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
             0: {lo:08X}:D431 {lo:08X}:2CAA 01 00000000:00000000 00:00000000 00000000  1000        0 4242 1\n\
             1: {lo:08X}:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 77 1\n\
             2: {lo:08X}:D432 {remote:08X}:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 4243 1\n\
             garbage\n"
        );
        let rows = parse_proc_net_tcp(&text);
        assert_eq!(rows.len(), 2, "LISTEN row and garbage skipped");
        assert_eq!(rows[0].remote, "127.0.0.1:11434".parse().unwrap());
        assert_eq!(rows[0].inode, 4242);
        assert_eq!(rows[1].remote, "160.79.104.10:443".parse().unwrap());
    }

    #[test]
    fn parses_proc_net_tcp6() {
        let words: String = Ipv6Addr::LOCALHOST
            .octets()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| format!("{:08X}", u32::from_ne_bytes(*c)))
            .collect();
        let text = format!("header\n 0: {words}:C000 {words}:04D2 01 0:0 0:0 0 1000 0 99 1\n");
        let rows = parse_proc_net_tcp(&text);
        assert_eq!(rows[0].remote, "[::1]:1234".parse().unwrap());
    }

    #[test]
    fn parses_socket_links() {
        assert_eq!(socket_inode("socket:[4242]"), Some(4242));
        assert_eq!(socket_inode("/dev/null"), None);
        assert_eq!(socket_inode("pipe:[1]"), None);
    }

    #[test]
    fn parses_lsof_fields() {
        let text = "p501\ncclaude\nf23\nn192.168.1.2:52345->160.79.104.10:443\nf24\nn[::1]:50000->[::1]:11434\n\
                    p77\ncPython\nf3\nnbogus\nf4\nn10.0.0.2:5555->1.2.3.4:443\n";
        let conns = parse_lsof(text);
        assert_eq!(conns.len(), 3);
        assert_eq!(conns[0].pid, 501);
        assert_eq!(conns[0].command, "claude");
        assert_eq!(conns[1].remote, "[::1]:11434".parse().unwrap());
        assert_eq!(conns[2].command, "Python");
        assert_eq!(conns[2].remote, "1.2.3.4:443".parse().unwrap());
    }
}
