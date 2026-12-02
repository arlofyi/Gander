// SPDX-License-Identifier: Apache-2.0
//! Interface enumeration (`getifaddrs`) and address/link change notifications (a netlink route
//! socket), feeding `gander_core::net::plan` (Linux, ADR-0009 #4).
//!
//! # The Tailscale interface
//!
//! `gander_core::net::plan::InterfaceInfo::is_tailscale` recognises the Windows adapter by GUID
//! or by the description prefix `Tailscale Tunnel`. Linux interfaces have neither, so this module
//! reports a `tailscale*` TUN device (tailscaled's `--tun` default is `tailscale0`; a TUN device
//! has `/sys/class/net/<name>/tun_flags`) with the description `Tailscale Tunnel`. The planner
//! then applies the same rule as on Windows: only addresses inside `100.64.0.0/10` and
//! `fd7a:115c:a1e0::/48` on that interface are served. A non-TUN interface named `tailscale*`, or
//! a TUN device with another name holding a CGNAT address, is NOT treated as Tailscale (a CGNAT
//! address alone proves nothing: carriers use the same range).
//!
//! # Change notifications
//!
//! [`AddressChangeWatcher`] binds a `NETLINK_ROUTE` socket to `RTMGRP_LINK`,
//! `RTMGRP_IPV4_IFADDR` and `RTMGRP_IPV6_IFADDR` and calls back once per batch of messages that
//! adds or removes an address, or changes a link's `IFF_UP`/`IFF_RUNNING` flags (Wi-Fi drivers
//! send `RTM_NEWLINK` for wireless events without flag changes; those are ignored). The host's
//! periodic re-plan (30 s) stays the safety net, as on Windows.

use std::collections::HashMap;
use std::ffi::CStr;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::thread::JoinHandle;

use gander_core::net::plan::{InterfaceInfo, TAILSCALE_ADAPTER_DESCRIPTION};

/// Interface name prefix of tailscaled's TUN device.
pub const TAILSCALE_INTERFACE_PREFIX: &str = "tailscale";

/// Whether an interface is the Tailscale TUN device (see the module docs).
pub fn is_tailscale_interface(name: &str, is_tun: bool) -> bool {
    is_tun && name.starts_with(TAILSCALE_INTERFACE_PREFIX)
}

fn is_tun_device(name: &str) -> bool {
    // Interface names never contain '/', but refuse anything that could leave the directory.
    !name.is_empty()
        && !name.contains('/')
        && name != "."
        && name != ".."
        && std::path::Path::new("/sys/class/net")
            .join(name)
            .join("tun_flags")
            .exists()
}

/// One interface being collected.
struct Collected {
    up: bool,
    addresses: Vec<IpAddr>,
}

/// Enumerates the machine's interfaces with their unicast addresses.
///
/// `alias` is the kernel name (`enp8s0`, `tailscale0`); `guid` is `None`; `description` is
/// `Tailscale Tunnel` for the Tailscale device and empty otherwise; `up` is `IFF_UP` and
/// `IFF_RUNNING` (operationally up, like `IfOperStatusUp`).
pub fn list_interfaces() -> io::Result<Vec<InterfaceInfo>> {
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `head` is a valid out-pointer; the list is freed below with freeifaddrs.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut order: Vec<String> = Vec::new();
    let mut by_name: HashMap<String, Collected> = HashMap::new();
    let mut cur = head;
    while !cur.is_null() {
        // SAFETY: every node of the list returned by getifaddrs is valid until freeifaddrs.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        if ifa.ifa_name.is_null() {
            continue;
        }
        // SAFETY: ifa_name is a NUL-terminated string owned by the list.
        let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
            .to_string_lossy()
            .into_owned();
        let flags = ifa.ifa_flags;
        let up = flags & libc::IFF_UP as u32 != 0 && flags & libc::IFF_RUNNING as u32 != 0;
        let entry = by_name.entry(name.clone()).or_insert_with(|| {
            order.push(name.clone());
            Collected {
                up,
                addresses: Vec::new(),
            }
        });
        entry.up = up;
        // SAFETY: ifa_addr is null or points to a sockaddr of the family it names.
        if let Some(ip) = unsafe { sockaddr_ip(ifa.ifa_addr) }
            && !entry.addresses.contains(&ip)
        {
            entry.addresses.push(ip);
        }
    }
    // SAFETY: `head` came from getifaddrs and is freed exactly once.
    unsafe { libc::freeifaddrs(head) };

    Ok(order
        .into_iter()
        .filter_map(|name| {
            let c = by_name.remove(&name)?;
            let tailscale = is_tailscale_interface(&name, is_tun_device(&name));
            Some(InterfaceInfo {
                guid: None,
                description: if tailscale {
                    TAILSCALE_ADAPTER_DESCRIPTION.to_owned()
                } else {
                    String::new()
                },
                alias: name,
                up: c.up,
                addresses: c.addresses,
            })
        })
        .collect())
}

/// Converts a `sockaddr` (IPv4 or IPv6) to an IP address.
///
/// # Safety
/// `sa` is null or points to a valid `sockaddr` whose size matches its family.
unsafe fn sockaddr_ip(sa: *const libc::sockaddr) -> Option<IpAddr> {
    if sa.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees a valid sockaddr; the family selects the real type.
    unsafe {
        match i32::from((*sa).sa_family) {
            libc::AF_INET => {
                let sin = &*sa.cast::<libc::sockaddr_in>();
                Some(IpAddr::V4(Ipv4Addr::from(
                    sin.sin_addr.s_addr.to_ne_bytes(),
                )))
            }
            libc::AF_INET6 => {
                let sin6 = &*sa.cast::<libc::sockaddr_in6>();
                Some(IpAddr::V6(Ipv6Addr::from(sin6.sin6_addr.s6_addr)))
            }
            _ => None,
        }
    }
}

// --- netlink -------------------------------------------------------------------------------

const RTMGRP_LINK: u32 = 0x1;
const RTMGRP_IPV4_IFADDR: u32 = 0x10;
const RTMGRP_IPV6_IFADDR: u32 = 0x100;
const NLMSG_HDRLEN: usize = 16;
const IFINFOMSG_LEN: usize = 16;
const NLMSG_DONE: u16 = 3;
const NLMSG_ERROR: u16 = 2;
const RTM_NEWLINK: u16 = 16;
const RTM_DELLINK: u16 = 17;
const RTM_NEWADDR: u16 = 20;
const RTM_DELADDR: u16 = 21;
/// The link flags whose change matters to the planner.
const LINK_FLAGS_OF_INTEREST: u32 = (libc::IFF_UP | libc::IFF_RUNNING) as u32;

/// What one netlink message means for the planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteEvent {
    /// An address was added, removed or changed.
    Address,
    /// A link appeared or changed, with its index and flags.
    Link { index: i32, flags: u32 },
    /// A link was removed.
    LinkGone { index: i32 },
}

/// Parses a datagram of netlink route messages (several may be packed in one read).
pub(crate) fn parse_route_messages(buf: &[u8]) -> Vec<RouteEvent> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + NLMSG_HDRLEN <= buf.len() {
        let len = u32::from_ne_bytes(buf[off..off + 4].try_into().expect("4 bytes")) as usize;
        let kind = u16::from_ne_bytes(buf[off + 4..off + 6].try_into().expect("2 bytes"));
        if len < NLMSG_HDRLEN || off + len > buf.len() {
            break;
        }
        let payload = &buf[off + NLMSG_HDRLEN..off + len];
        match kind {
            RTM_NEWADDR | RTM_DELADDR => out.push(RouteEvent::Address),
            RTM_NEWLINK | RTM_DELLINK if payload.len() >= IFINFOMSG_LEN => {
                // struct ifinfomsg: family(1) pad(1) type(2) index(4) flags(4) change(4)
                let index = i32::from_ne_bytes(payload[4..8].try_into().expect("4 bytes"));
                let flags = u32::from_ne_bytes(payload[8..12].try_into().expect("4 bytes"));
                out.push(if kind == RTM_DELLINK {
                    RouteEvent::LinkGone { index }
                } else {
                    RouteEvent::Link { index, flags }
                });
            }
            NLMSG_DONE | NLMSG_ERROR => {}
            _ => {}
        }
        // NLMSG_ALIGN(len)
        off += (len + 3) & !3;
    }
    out
}

/// Remembers link flags and decides whether a batch of events should trigger a re-plan.
#[derive(Debug, Default)]
pub(crate) struct LinkTracker {
    flags: HashMap<i32, u32>,
}

impl LinkTracker {
    /// Whether any event of the batch matters. Address events always do; a link event only when
    /// its `IFF_UP`/`IFF_RUNNING` bits differ from the last ones seen (a new link counts).
    pub(crate) fn matters(&mut self, events: &[RouteEvent]) -> bool {
        let mut any = false;
        for e in events {
            match *e {
                RouteEvent::Address => any = true,
                RouteEvent::Link { index, flags } => {
                    let bits = flags & LINK_FLAGS_OF_INTEREST;
                    if self.flags.insert(index, bits) != Some(bits) {
                        any = true;
                    }
                }
                RouteEvent::LinkGone { index } => {
                    self.flags.remove(&index);
                    any = true;
                }
            }
        }
        any
    }

    fn seed(&mut self) {
        // Current flags, so the first wireless RTM_NEWLINK of an unchanged link is not a change.
        let Ok(names) = std::fs::read_dir("/sys/class/net") else {
            return;
        };
        for entry in names.flatten() {
            let dir = entry.path();
            let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
            let index = read("ifindex").and_then(|s| s.trim().parse::<i32>().ok());
            let flags = read("flags")
                .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok());
            // sysfs `flags` lacks IFF_RUNNING; derive it from operstate like the kernel does.
            let running = read("operstate").is_some_and(|s| {
                let s = s.trim();
                s == "up" || s == "unknown"
            });
            if let (Some(index), Some(flags)) = (index, flags) {
                let mut bits = flags & libc::IFF_UP as u32;
                if running && bits != 0 {
                    bits |= libc::IFF_RUNNING as u32;
                }
                self.flags.insert(index, bits);
            }
        }
    }
}

type Callback = Arc<dyn Fn() + Send + Sync>;

/// Calls a closure whenever an address is added or removed or a link goes up or down. Dropping
/// the watcher stops its thread and waits for a running callback to finish.
pub struct AddressChangeWatcher {
    stop_tx: Option<OwnedFd>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for AddressChangeWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddressChangeWatcher")
            .finish_non_exhaustive()
    }
}

fn open_route_socket() -> io::Result<OwnedFd> {
    // SAFETY: plain socket(2) call; the result is checked and owned below.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` is a fresh descriptor owned by nobody else.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: sockaddr_nl is plain data; zeroed is a valid starting value.
    let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    addr.nl_pid = 0; // let the kernel pick a unique port id
    addr.nl_groups = RTMGRP_LINK | RTMGRP_IPV4_IFADDR | RTMGRP_IPV6_IFADDR;
    // SAFETY: `addr` is a valid sockaddr_nl of the given size.
    let rc = unsafe {
        libc::bind(
            fd.as_raw_fd(),
            (&raw const addr).cast(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

fn watch_loop(sock: OwnedFd, stop_rx: OwnedFd, callback: Callback) {
    let mut tracker = LinkTracker::default();
    tracker.seed();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let mut fds = [
            libc::pollfd {
                fd: sock.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: stop_rx.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: `fds` is a valid array of two pollfd.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if n < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        if fds[1].revents != 0 {
            return; // stop requested (or the write end was closed)
        }
        if fds[0].revents & (libc::POLLERR | libc::POLLNVAL) != 0
            && fds[0].revents & libc::POLLIN == 0
        {
            return;
        }
        // Drain everything queued, then call back once for the batch.
        let mut events = Vec::new();
        let mut overflowed = false;
        loop {
            // SAFETY: `buf` is writable for its length.
            let r = unsafe {
                libc::recv(
                    sock.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    libc::MSG_DONTWAIT,
                )
            };
            if r < 0 {
                let e = io::Error::last_os_error();
                match e.raw_os_error() {
                    Some(libc::EAGAIN) => break,
                    Some(libc::EINTR) => continue,
                    // The kernel dropped messages: something changed, re-plan.
                    Some(libc::ENOBUFS) => {
                        overflowed = true;
                        continue;
                    }
                    _ => return,
                }
            }
            if r == 0 {
                break;
            }
            events.extend(parse_route_messages(&buf[..r as usize]));
        }
        if tracker.matters(&events) || overflowed {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback()));
        }
    }
}

impl AddressChangeWatcher {
    /// Registers `callback` for IPv4 and IPv6 address changes and link up/down. The callback runs
    /// on the watcher's thread and must be quick (send a signal, do not re-plan inline).
    pub fn new(callback: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let sock = open_route_socket()?;
        let (stop_rx, stop_tx) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
        let callback: Callback = Arc::new(callback);
        let thread = std::thread::Builder::new()
            .name("gander-netlink".to_owned())
            .spawn(move || watch_loop(sock, stop_rx, callback))?;
        Ok(Self {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
        })
    }
}

impl Drop for AddressChangeWatcher {
    fn drop(&mut self) {
        // Closing the write end makes the read end readable (EOF): the thread exits.
        drop(self.stop_tx.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nlmsg(kind: u16, payload: &[u8]) -> Vec<u8> {
        let len = (NLMSG_HDRLEN + payload.len()) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(&len.to_ne_bytes());
        v.extend_from_slice(&kind.to_ne_bytes());
        v.extend_from_slice(&[0u8; 10]); // flags, seq, pid
        v.extend_from_slice(payload);
        while v.len() % 4 != 0 {
            v.push(0);
        }
        v
    }

    fn ifinfo(index: i32, flags: u32) -> Vec<u8> {
        let mut p = vec![0u8; 4];
        p.extend_from_slice(&index.to_ne_bytes());
        p.extend_from_slice(&flags.to_ne_bytes());
        p.extend_from_slice(&0u32.to_ne_bytes());
        p
    }

    #[test]
    fn parses_packed_route_messages() {
        let up = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
        let mut buf = nlmsg(RTM_NEWADDR, &[0u8; 8]);
        buf.extend(nlmsg(RTM_NEWLINK, &ifinfo(4, up)));
        buf.extend(nlmsg(RTM_DELLINK, &ifinfo(5, 0)));
        buf.extend(nlmsg(RTM_DELADDR, &[0u8; 9])); // unaligned payload, padded
        buf.extend(nlmsg(NLMSG_DONE, &[]));
        assert_eq!(
            parse_route_messages(&buf),
            vec![
                RouteEvent::Address,
                RouteEvent::Link {
                    index: 4,
                    flags: up
                },
                RouteEvent::LinkGone { index: 5 },
                RouteEvent::Address,
            ]
        );
        // Truncated or garbage input never panics.
        assert!(parse_route_messages(&buf[..7]).is_empty());
        let mut bad = nlmsg(RTM_NEWADDR, &[]);
        bad[0] = 0xff;
        assert!(parse_route_messages(&bad).is_empty());
        assert!(parse_route_messages(&nlmsg(RTM_NEWLINK, &[0u8; 4])).is_empty());
    }

    #[test]
    fn only_flag_changes_of_links_matter() {
        let up = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
        let mut t = LinkTracker::default();
        assert!(t.matters(&[RouteEvent::Link {
            index: 3,
            flags: up
        }]));
        // A wireless event: same up/running bits (other bits differ).
        assert!(!t.matters(&[RouteEvent::Link {
            index: 3,
            flags: up | libc::IFF_MULTICAST as u32
        }]));
        assert!(t.matters(&[RouteEvent::Link {
            index: 3,
            flags: libc::IFF_UP as u32
        }]));
        assert!(t.matters(&[RouteEvent::LinkGone { index: 3 }]));
        assert!(t.matters(&[RouteEvent::Address]));
        assert!(!t.matters(&[]));
    }

    #[test]
    fn tailscale_needs_tun_and_name() {
        assert!(is_tailscale_interface("tailscale0", true));
        assert!(is_tailscale_interface("tailscale1", true));
        assert!(!is_tailscale_interface("tailscale0", false));
        assert!(!is_tailscale_interface("tun0", true));
        assert!(!is_tun_device("../../etc"));
    }

    #[test]
    fn lists_loopback_capable_machine() {
        let ifaces = list_interfaces().expect("getifaddrs");
        assert!(!ifaces.is_empty());
        let lo = ifaces.iter().find(|i| i.alias == "lo").expect("lo");
        assert!(lo.up);
        assert!(lo.addresses.iter().any(IpAddr::is_loopback), "{lo:?}");
        assert!(!lo.is_tailscale());
        let names: Vec<&str> = ifaces.iter().map(|i| i.alias.as_str()).collect();
        let mut dedup = names.clone();
        dedup.dedup();
        assert_eq!(names.len(), dedup.len(), "one entry per interface");
    }

    /// The Tailscale TUN device is recognised and its tailnet addresses are planned.
    #[test]
    #[ignore = "needs tailscaled with its TUN device (tailscale0) up"]
    fn live_tailscale_interface_is_recognised() {
        let ifaces = list_interfaces().unwrap();
        let ts = ifaces
            .iter()
            .find(|i| i.is_tailscale())
            .expect("a Tailscale interface");
        eprintln!(
            "Tailscale interface: {} up={} addresses={}",
            ts.alias,
            ts.up,
            ts.addresses.len()
        );
        assert!(ts.up);
        assert!(!gander_core::net::plan::tailscale_addresses(&ifaces).is_empty());
    }

    #[test]
    fn watcher_registers_and_unregisters() {
        let w = AddressChangeWatcher::new(|| {}).expect("netlink route socket");
        drop(w);
        drop(AddressChangeWatcher::new(|| {}).expect("again"));
    }
}
