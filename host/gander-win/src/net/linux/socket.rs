// SPDX-License-Identifier: Apache-2.0
//! Socket helpers (Linux): exclusive binding and the kernel's view of this process's listening
//! sockets.
//!
//! # Exclusive binding on Linux
//!
//! Windows needs `SO_EXCLUSIVEADDRUSE` because there a later `SO_REUSEADDR` socket can steal a
//! bound port. Linux has no such option and needs none: a TCP address in use, or in LISTEN, can
//! only be shared when EVERY socket on it (including the first) set `SO_REUSEPORT` (and, for
//! `SO_REUSEPORT`, belongs to the same effective user), and a listening port is never shared
//! through `SO_REUSEADDR`. A wildcard bind (`0.0.0.0:p`) by another process also fails with
//! `EADDRINUSE` while we hold `a.b.c.d:p` without those options. So
//! [`set_exclusive_address_use`] makes sure both options are OFF (the defaults) on our socket;
//! the test below shows another socket with both options set cannot bind our port.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::fd::{BorrowedFd, RawFd};

/// Turns `SO_REUSEADDR` and `SO_REUSEPORT` off (the Linux defaults), so no other socket can
/// bind the same address and port. Call before `bind`. The Windows counterpart takes a
/// `RawSocket`; this one a `RawFd`.
pub fn set_exclusive_address_use(socket: RawFd) -> io::Result<()> {
    // SAFETY: the caller owns `socket` and keeps it open for the duration of the call.
    let fd = unsafe { BorrowedFd::borrow_raw(socket) };
    rustix::net::sockopt::set_socket_reuseaddr(fd, false)?;
    rustix::net::sockopt::set_socket_reuseport(fd, false)?;
    Ok(())
}

/// `st` value of a socket in the LISTEN state in `/proc/net/tcp`.
const TCP_LISTEN: &str = "0A";

/// Parses `/proc/net/tcp` or `/proc/net/tcp6` text and returns `(local address, inode)` for every
/// socket in the LISTEN state. Addresses are hex words in host byte order, ports in hex.
pub fn parse_proc_net_tcp(text: &str, v6: bool) -> Vec<(SocketAddr, u64)> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // sl local_address rem_address st tx:rx tr:when retrnsmt uid timeout inode ...
        if cols.len() < 10 || cols[3] != TCP_LISTEN {
            continue;
        }
        let Some((ip_hex, port_hex)) = cols[1].split_once(':') else {
            continue;
        };
        let (Ok(port), Ok(inode)) = (u16::from_str_radix(port_hex, 16), cols[9].parse::<u64>())
        else {
            continue;
        };
        let ip = if v6 {
            parse_v6(ip_hex).map(IpAddr::V6)
        } else {
            parse_v4(ip_hex).map(IpAddr::V4)
        };
        if let Some(ip) = ip {
            out.push((SocketAddr::new(ip, port), inode));
        }
    }
    out
}

fn parse_v4(hex: &str) -> Option<Ipv4Addr> {
    if hex.len() != 8 {
        return None;
    }
    let word = u32::from_str_radix(hex, 16).ok()?;
    Some(Ipv4Addr::from(word.to_ne_bytes()))
}

fn parse_v6(hex: &str) -> Option<Ipv6Addr> {
    if hex.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for i in 0..4 {
        let word = u32::from_str_radix(hex.get(i * 8..i * 8 + 8)?, 16).ok()?;
        bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_ne_bytes());
    }
    Some(Ipv6Addr::from(bytes))
}

/// The socket inodes this process holds open (`/proc/self/fd/*` -> `socket:[inode]`).
fn own_socket_inodes() -> io::Result<Vec<u64>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir("/proc/self/fd")? {
        let Ok(entry) = entry else { continue };
        let Ok(target) = std::fs::read_link(entry.path()) else {
            continue; // closed meanwhile
        };
        let t = target.to_string_lossy();
        if let Some(inode) = t
            .strip_prefix("socket:[")
            .and_then(|r| r.strip_suffix(']'))
            .and_then(|n| n.parse().ok())
        {
            out.push(inode);
        }
    }
    Ok(out)
}

/// Every TCP socket in the LISTEN state owned by the current process, as the kernel reports it:
/// `/proc/self/net/tcp{,6}` (this network namespace) matched against the inodes of
/// `/proc/self/fd`. Only the current process can be inspected without privileges.
pub fn listening_sockets_of_current_process() -> io::Result<Vec<SocketAddr>> {
    let inodes = own_socket_inodes()?;
    let mut out = Vec::new();
    for (path, v6) in [("/proc/self/net/tcp", false), ("/proc/self/net/tcp6", true)] {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            // No IPv6 in this kernel/namespace.
            Err(e) if v6 && e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        out.extend(
            parse_proc_net_tcp(&text, v6)
                .into_iter()
                .filter(|(_, inode)| inodes.contains(inode))
                .map(|(addr, _)| addr),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsRawFd as _;

    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0000000000000000 100 0 0 10 0
   1: 01004064:A1B2 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 222 1 0000000000000000 100 0 0 10 0
   2: 0100007F:1F90 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1000        0 999 1 0000000000000000 20 4 30 10 -1
   3: garbage
";

    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 333 1 0000000000000000 100 0 0 10 0
   1: 5C117AFD0000E0A10000000001000000:1F91 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 444 1 0000000000000000 100 0 0 10 0
";

    #[cfg(target_endian = "little")]
    #[test]
    fn parses_proc_net_tcp() {
        let v4 = parse_proc_net_tcp(TCP, false);
        assert_eq!(
            v4,
            vec![
                ("127.0.0.1:8080".parse().unwrap(), 12345),
                ("100.64.0.1:41394".parse().unwrap(), 222),
            ],
            "established sockets and garbage are skipped"
        );
        let v6 = parse_proc_net_tcp(TCP6, true);
        assert_eq!(
            v6,
            vec![
                ("[::1]:22".parse().unwrap(), 333),
                ("[fd7a:115c:a1e0::1]:8081".parse().unwrap(), 444),
            ]
        );
        assert!(parse_proc_net_tcp("", false).is_empty());
        assert_eq!(parse_v4("123"), None);
        assert_eq!(parse_v6("zz"), None);
    }

    #[test]
    fn sees_own_listener() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let mine = listening_sockets_of_current_process().unwrap();
        assert!(mine.contains(&addr), "{mine:?} lacks {addr}");
        assert!(mine.iter().all(|a| !a.ip().is_unspecified()));
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let other_addr = other.local_addr().unwrap();
        drop(other);
        let mine = listening_sockets_of_current_process().unwrap();
        assert!(!mine.contains(&other_addr), "closed listener still listed");
    }

    /// Our socket holds the port against another socket that sets both reuse options, for the
    /// same address and for the wildcard.
    #[test]
    fn exclusive_bind_cannot_be_shared() {
        use rustix::net::{AddressFamily, SocketType, bind, getsockname, listen, socket, sockopt};
        let ours = socket(AddressFamily::INET, SocketType::STREAM, None).unwrap();
        set_exclusive_address_use(ours.as_raw_fd()).unwrap();
        bind(&ours, &"127.0.0.1:0".parse::<SocketAddr>().unwrap()).unwrap();
        listen(&ours, 8).unwrap();
        let local = getsockname(&ours).unwrap();
        let port = SocketAddr::try_from(local).unwrap().port();
        assert!(!sockopt::socket_reuseaddr(&ours).unwrap());
        assert!(!sockopt::socket_reuseport(&ours).unwrap());
        for ip in ["127.0.0.1", "0.0.0.0"] {
            let thief = socket(AddressFamily::INET, SocketType::STREAM, None).unwrap();
            sockopt::set_socket_reuseaddr(&thief, true).unwrap();
            sockopt::set_socket_reuseport(&thief, true).unwrap();
            let addr: SocketAddr = format!("{ip}:{port}").parse().unwrap();
            let err = bind(&thief, &addr).unwrap_err();
            assert_eq!(err, rustix::io::Errno::ADDRINUSE, "{ip}");
        }
    }
}
