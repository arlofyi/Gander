// SPDX-License-Identifier: Apache-2.0
//! Windows integration for the Gander host.
//!
//! On Linux (ADR-0009) the same module names carry the Linux implementations; Stream's capture,
//! input and clipboard go through the xdg-desktop-portal session in the `portal` module.
//!
//! Window capture (WGC), Media Foundation encoding, `SendInput`, WinRT PDF rendering, shell
//! thumbnails, handle-relative path opens and the Tailscale LocalAPI pipe live here. Platform
//! specific code is gated with `#[cfg(windows)]` and must be built and tested on Windows in CI.

#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "assoc/linux.rs")]
pub mod assoc;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "clipboard_linux.rs")]
pub mod clipboard;
#[cfg(windows)]
mod com;
#[cfg(windows)]
pub mod config_store;
#[cfg(windows)]
pub mod dpapi;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "input/linux.rs")]
pub mod input;
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(target_os = "linux", path = "launch/linux.rs")]
pub mod launch;
#[cfg(windows)]
pub mod net;
#[cfg(windows)]
pub mod path;
#[cfg(target_os = "linux")]
pub mod portal;
pub mod preview;
pub mod render;
#[cfg(windows)]
pub mod search;
#[cfg(windows)]
pub mod session;
// TEMPORARY (worker "stream"): a minimal Linux `session` so the Stream port compiles before the
// "net" worker's `session` lands. The conductor deletes this item and `session_fallback.rs` when
// merging and widens the line above to `any(windows, target_os = "linux")`.
#[cfg(target_os = "linux")]
#[path = "session_fallback.rs"]
pub mod session;
#[cfg(windows)]
pub mod sysinfo;
pub mod thumbs;
#[cfg(windows)]
pub mod watch;
