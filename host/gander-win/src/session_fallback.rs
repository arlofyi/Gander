// SPDX-License-Identifier: Apache-2.0
//! TEMPORARY stand-in for the Linux `session` module (worker "net" owns the real one, ADR-0009
//! #5). Same signatures as the Windows module, only what Stream calls: lock state (GNOME
//! ScreenSaver `GetActive`, fail closed), a polling watcher, power from sysfs, idle from Mutter's
//! IdleMonitor. Delete this file when the real module is merged.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The lock flag of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockState {
    /// The lock screen is showing.
    Locked,
    /// Unlocked.
    Unlocked,
    /// The query failed. Counts as locked.
    Unknown,
}

/// What the desktop says about this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionState {
    /// Lock flag.
    pub lock: LockState,
}

impl SessionState {
    /// Fail closed: `true` unless unlocked.
    pub fn is_locked(&self) -> bool {
        self.lock != LockState::Unlocked
    }
}

fn screensaver_active() -> Result<bool, crate::portal::PortalError> {
    crate::portal::run(async {
        let conn = zbus::Connection::session().await?;
        let p = zbus::Proxy::new(
            &conn,
            "org.gnome.ScreenSaver",
            "/org/gnome/ScreenSaver",
            "org.gnome.ScreenSaver",
        )
        .await?;
        let active: bool = p.call("GetActive", &()).await?;
        Ok(active)
    })
}

/// Queries the lock state now.
pub fn query_session_state() -> io::Result<SessionState> {
    let active = screensaver_active().map_err(io::Error::other)?;
    Ok(SessionState {
        lock: if active {
            LockState::Locked
        } else {
            LockState::Unlocked
        },
    })
}

fn query_or_unknown() -> SessionState {
    query_session_state().unwrap_or(SessionState {
        lock: LockState::Unknown,
    })
}

/// A polling watcher (2 s).
pub struct SessionWatcher {
    current: Arc<Mutex<SessionState>>,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for SessionWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionWatcher")
            .field("state", &self.state())
            .finish()
    }
}

impl SessionWatcher {
    /// The last known state.
    pub fn state(&self) -> SessionState {
        *self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Re-queries now.
    pub fn refresh(&self) {
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = query_or_unknown();
    }
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Calls `on_change` on every change of the state.
pub fn watch(
    on_change: impl Fn(SessionState) + Send + Sync + 'static,
) -> io::Result<SessionWatcher> {
    let current = Arc::new(Mutex::new(query_or_unknown()));
    let stop = Arc::new(AtomicBool::new(false));
    let (c, s) = (Arc::clone(&current), Arc::clone(&stop));
    std::thread::Builder::new()
        .name("gander-session-poll".into())
        .spawn(move || {
            while !s.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_secs(2));
                let now = query_or_unknown();
                let changed = {
                    let mut g = c.lock().unwrap_or_else(|e| e.into_inner());
                    let changed = *g != now;
                    *g = now;
                    changed
                };
                if changed {
                    on_change(now);
                }
            }
        })?;
    Ok(SessionWatcher { current, stop })
}

/// Power.
pub mod power {
    use std::io;

    /// The power state.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PowerStatus {
        on_battery: bool,
    }

    impl PowerStatus {
        /// Running on battery.
        pub fn on_battery(&self) -> bool {
            self.on_battery
        }
    }

    /// Reads `/sys/class/power_supply`: on battery when a mains supply exists and none is online.
    pub fn power_status() -> io::Result<PowerStatus> {
        let mut mains = false;
        let mut online = false;
        for e in std::fs::read_dir("/sys/class/power_supply")?.flatten() {
            let p = e.path();
            let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            if kind.trim() == "Mains" {
                mains = true;
                online |= std::fs::read_to_string(p.join("online")).is_ok_and(|s| s.trim() == "1");
            }
        }
        Ok(PowerStatus {
            on_battery: mains && !online,
        })
    }
}

/// Idle time.
pub mod idle {
    use std::io;
    use std::time::Duration;

    /// Time since the last input in this session (Mutter's IdleMonitor).
    pub fn idle_duration() -> io::Result<Duration> {
        let ms = crate::portal::run(async {
            let conn = zbus::Connection::session().await?;
            let p = zbus::Proxy::new(
                &conn,
                "org.gnome.Mutter.IdleMonitor",
                "/org/gnome/Mutter/IdleMonitor/Core",
                "org.gnome.Mutter.IdleMonitor",
            )
            .await?;
            let ms: u64 = p.call("GetIdletime", &()).await?;
            Ok::<u64, crate::portal::PortalError>(ms)
        })
        .map_err(io::Error::other)?;
        Ok(Duration::from_millis(ms))
    }
}
