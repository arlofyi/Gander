// SPDX-License-Identifier: Apache-2.0
//! Time since the last keyboard or pointer input in this session, from GNOME Mutter
//! (`org.gnome.Mutter.IdleMonitor.GetIdletime` on `/org/gnome/Mutter/IdleMonitor/Core`).
//!
//! Wayland gives ordinary clients no global input timestamp; the compositor's idle monitor is
//! the per-session equivalent of `GetLastInputInfo`. Input injected through the RemoteDesktop
//! portal also resets it, as `SendInput` does on Windows. On a desktop without Mutter the call
//! fails and callers treat the idle time as unknown.

use std::io;
use std::time::Duration;

use super::linux::bus::{self, Bus};

/// How long since the last input in this session.
pub fn idle_duration() -> io::Result<Duration> {
    let ms = bus::run("idle", || async {
        let conn = bus::connect(Bus::Session).await?;
        let reply = conn
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "GetIdletime",
                &(),
            )
            .await?;
        reply.body().deserialize::<u64>()
    })?;
    Ok(Duration::from_millis(ms))
}

#[cfg(test)]
mod tests {
    /// `cargo test -p gander-win idle -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a GNOME (Mutter) desktop session"]
    fn live_idle_time_is_readable() {
        let d = super::idle_duration().expect("Mutter IdleMonitor");
        eprintln!("Linux idle time on this machine: {d:?}");
        assert!(d < Duration::from_secs(49 * 24 * 3600));
    }

    use std::time::Duration;
}
