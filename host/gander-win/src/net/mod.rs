// SPDX-License-Identifier: Apache-2.0
//! Platform networking for the listener and the trust adapters (WP-12).
//!
//! Windows:
//!
//! - [`interfaces`]: `GetAdaptersAddresses` snapshot and `NotifyUnicastIpAddressChange` watcher.
//! - [`socket`]: `SO_EXCLUSIVEADDRUSE` and the OS table of this process's listening sockets.
//! - [`tailscale`]: LocalAPI pipe and CLI backends for `gander_core::net::tailscale`.
//! - [`firewall`]: read-only firewall rule store access for the connectivity self-check.
//!
//! Linux (ADR-0009 #4), same public API: `getifaddrs` and a netlink route socket; no address
//! reuse options and `/proc/self/net/tcp{,6}`; the LocalAPI unix socket and CLI; a read-only
//! `ufw` summary (reading the live ruleset needs root, so it is never claimed).

#[cfg_attr(target_os = "linux", path = "linux/firewall.rs")]
pub mod firewall;
#[cfg_attr(target_os = "linux", path = "linux/interfaces.rs")]
pub mod interfaces;
#[cfg_attr(target_os = "linux", path = "linux/socket.rs")]
pub mod socket;
pub mod tailscale;
