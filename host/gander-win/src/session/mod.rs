// SPDX-License-Identifier: Apache-2.0
//! Session state of the interactive user: locked or not, plus idle time and power source.
//!
//! # Why the host must know the lock state itself
//!
//! The capture spike (`docs/specs/2026-11-01-stream-spike-findings.md`, C6) measured that Windows
//! Graphics Capture keeps delivering a window's real content, at full rate, while the session is
//! LOCKED. The OS therefore does not enforce "Stream only works on an unlocked session"
//! (`docs/security.md`); the host has to. This module is the one place that knows:
//!
//! - [`query_session_state`]: one authoritative read (`WTSQuerySessionInformationW` with
//!   `WTSSessionInfoEx`, `SessionFlags` and `SessionState` of the calling process's session).
//! - [`watch`]: an always-current view that also pushes changes. A message-only window on a
//!   dedicated thread registers with `WTSRegisterSessionNotification` and receives
//!   `WM_WTSSESSION_CHANGE`. The initial state is queried AFTER registering, so no transition can
//!   fall into the gap. A 15 s timer re-queries as a safety net against missed notifications.
//! - [`idle`] (`GetLastInputInfo`) and [`power`] (`GetSystemPowerStatus`): the other two inputs of
//!   the `host.state` event.
//!
//! # Linux (ADR-0009 #5)
//!
//! - [`query_session_state`]: GNOME `org.gnome.ScreenSaver.GetActive` (session bus) and logind
//!   `LockedHint` / `Active` of the caller's session (system bus; `$XDG_SESSION_ID`, else
//!   `/org/freedesktop/login1/session/auto`). Locked if any source says locked; unlocked only
//!   when at least one lock source answered and none said locked; unknown (so locked) otherwise.
//! - [`watch`]: a thread with its own D-Bus connections that listens to `ActiveChanged` and to
//!   logind `PropertiesChanged` on the session object, queries AFTER subscribing, and re-queries
//!   every 15 s, with the same callback rules as on Windows.
//! - [`idle`]: `org.gnome.Mutter.IdleMonitor.GetIdletime`; [`power`]: UPower, and logind plus
//!   GNOME session-manager inhibitors for `KeepAwake`.
//!
//! D-Bus calls never run on the caller's thread: each one-shot query runs on a short-lived thread
//! with its own current-thread runtime and a timeout, so callers inside a tokio runtime (the host
//! state probe) can call these synchronous functions.
//!
//! # Fail closed
//!
//! [`SessionState::is_locked`] is true unless the session is positively known to be unlocked AND
//! connected to a display (an RDP-disconnected or fast-user-switched session is not interactive).
//! A failed query yields [`LockState::Unknown`], which counts as locked.
//!
//! # For the stream engine (Phase 2)
//!
//! ```no_run
//! # fn demo() -> std::io::Result<()> {
//! use gander_win::session;
//!
//! // Refuse a new Stream session (412 host_locked) and end running ones when this turns true.
//! let watcher = session::watch(|state| {
//!     if state.is_locked() {
//!         // stop the capture session now
//!     }
//! })?;
//! if watcher.state().is_locked() { /* refuse POST /stream */ }
//! # Ok(()) }
//! ```
//!
//! The callback runs on the watcher thread and must return quickly (send a signal, do not do the
//! teardown inline).

#[cfg_attr(target_os = "linux", path = "linux/idle.rs")]
pub mod idle;
pub mod power;
mod state;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{SessionWatcher, query_session_state, watch};
pub use state::{Connection, LockState, SessionState};
#[cfg(windows)]
pub use windows::{
    SessionWatcher, apply_event, connection_from_state, lock_from_flags, query_session_state, watch,
};
