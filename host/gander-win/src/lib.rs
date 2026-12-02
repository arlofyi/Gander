// SPDX-License-Identifier: Apache-2.0
//! Windows integration for the Gander host.
//!
//! Window capture (WGC), Media Foundation encoding, `SendInput`, WinRT PDF rendering, shell
//! thumbnails, handle-relative path opens and the Tailscale LocalAPI pipe live here. Platform
//! specific code is gated with `#[cfg(windows)]` and must be built and tested on Windows in CI.

#[cfg(windows)]
pub mod assoc;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
mod com;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "config_store_linux.rs")]
pub mod config_store;
#[cfg(windows)]
pub mod dpapi;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod launch;
#[cfg(any(windows, target_os = "linux"))]
pub mod net;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "path/linux/mod.rs")]
pub mod path;
pub mod preview;
pub mod render;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "search_linux.rs")]
pub mod search;
#[cfg(any(windows, target_os = "linux"))]
pub mod session;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "sysinfo_linux.rs")]
pub mod sysinfo;
pub mod thumbs;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "watch/linux.rs")]
pub mod watch;
