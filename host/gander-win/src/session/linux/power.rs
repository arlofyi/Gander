// SPDX-License-Identifier: Apache-2.0
//! Linux power source (UPower) and keep-awake (logind and GNOME session-manager inhibitors).

use std::io;
use std::sync::mpsc;
use std::thread::JoinHandle;

use zbus::zvariant::OwnedFd;

use super::PowerStatus;
use crate::session::linux::bus::{self, Bus};

const UPOWER_DEST: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DISPLAY_DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const UPOWER_DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";
/// `org.freedesktop.UPower.Device.Type` of a battery.
const UPOWER_TYPE_BATTERY: u32 = 2;

/// GNOME session-manager inhibit flags: 4 suspend, 8 idle (screen blank and lock on idle).
const GSM_INHIBIT_SUSPEND_AND_IDLE: u32 = 4 | 8;
const INHIBIT_WHO: &str = "Gander";
const INHIBIT_WHY: &str = "A Gander Stream session is running";

impl PowerStatus {
    /// Builds the status from UPower: `OnBattery` of the daemon and `IsPresent`, `Type` and
    /// `Percentage` of the display device (the composite battery). `None` where a property could
    /// not be read.
    pub fn from_upower(
        on_battery: Option<bool>,
        present: Option<bool>,
        kind: Option<u32>,
        percentage: Option<f64>,
    ) -> Self {
        let has_battery = present == Some(true) && kind == Some(UPOWER_TYPE_BATTERY);
        Self {
            ac_online: on_battery.map(|b| !b),
            has_battery,
            battery_percent: percentage
                .filter(|p| has_battery && p.is_finite() && (0.0..=100.0).contains(p))
                .map(|p| p.round() as u8),
        }
    }
}

/// Reads the power status from UPower. Fails when UPower is not on the system bus.
pub fn power_status() -> io::Result<PowerStatus> {
    bus::run("power", || async {
        let c = bus::connect(Bus::System).await?;
        let on_battery =
            bus::get_bool(&c, UPOWER_DEST, UPOWER_PATH, UPOWER_DEST, "OnBattery").await?;
        let dev = |p: &'static str| {
            let c = c.clone();
            async move {
                bus::get_property(
                    &c,
                    UPOWER_DEST,
                    UPOWER_DISPLAY_DEVICE,
                    UPOWER_DEVICE_IFACE,
                    p,
                )
                .await
                .ok()
            }
        };
        let present = dev("IsPresent").await.and_then(|v| bool::try_from(v).ok());
        let kind = dev("Type").await.and_then(|v| u32::try_from(v).ok());
        let percentage = dev("Percentage").await.and_then(|v| f64::try_from(v).ok());
        Ok(PowerStatus::from_upower(
            Some(on_battery),
            present,
            kind,
            percentage,
        ))
    })
}

/// What [`KeepAwake`] obtained.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Inhibitors {
    /// logind `Inhibit("idle:sleep", ..., "block")` holds a file descriptor.
    pub logind: bool,
    /// GNOME `org.gnome.SessionManager.Inhibit` (suspend and idle) holds a cookie.
    pub gnome: bool,
}

/// Keeps the computer and the display awake while alive (Stream sessions, WP-53).
///
/// Takes a logind inhibitor (`idle:sleep`, mode `block`; released when its file descriptor is
/// closed) and, where GNOME runs, a session-manager inhibitor for suspend and idle (released
/// with `Uninhibit`, or by GNOME when our bus connection closes). GNOME blanks and locks the
/// screen from its own idle tracking and consults its session manager, not logind's idle
/// inhibitors, so both are taken. Both are held on a thread of its own and released when the
/// guard is dropped. Power settings are never changed. Starting fails only when neither could
/// be taken.
#[derive(Debug)]
pub struct KeepAwake {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    held: Inhibitors,
}

async fn logind_inhibit() -> zbus::Result<OwnedFd> {
    let c = bus::connect(Bus::System).await?;
    let reply = c
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &("idle:sleep", INHIBIT_WHO, INHIBIT_WHY, "block"),
        )
        .await?;
    reply.body().deserialize::<OwnedFd>()
}

async fn gnome_inhibit() -> zbus::Result<(zbus::Connection, u32)> {
    let c = bus::connect(Bus::Session).await?;
    let reply = c
        .call_method(
            Some("org.gnome.SessionManager"),
            "/org/gnome/SessionManager",
            Some("org.gnome.SessionManager"),
            "Inhibit",
            &("gander", 0u32, INHIBIT_WHY, GSM_INHIBIT_SUSPEND_AND_IDLE),
        )
        .await?;
    let cookie = reply.body().deserialize::<u32>()?;
    Ok((c, cookie))
}

impl KeepAwake {
    /// Starts holding the system and display awake.
    pub fn start() -> io::Result<Self> {
        let (stop, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready) = mpsc::channel::<io::Result<Inhibitors>>();
        let thread = std::thread::Builder::new()
            .name("gander-keep-awake".to_owned())
            .spawn(move || {
                let rt = match bus::runtime() {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                rt.block_on(async move {
                    let timeout = bus::CALL_TIMEOUT;
                    let fd = tokio::time::timeout(timeout, logind_inhibit())
                        .await
                        .ok()
                        .and_then(Result::ok);
                    let gnome = tokio::time::timeout(timeout, gnome_inhibit())
                        .await
                        .ok()
                        .and_then(Result::ok);
                    let held = Inhibitors {
                        logind: fd.is_some(),
                        gnome: gnome.is_some(),
                    };
                    if !held.logind && !held.gnome {
                        let _ = ready_tx.send(Err(io::Error::other(
                            "neither logind nor the GNOME session manager granted an inhibitor",
                        )));
                        return;
                    }
                    let _ = ready_tx.send(Ok(held));
                    // Until the guard is dropped (or its sender is gone).
                    let _ = stop_rx.await;
                    if let Some((c, cookie)) = gnome {
                        let _ = tokio::time::timeout(
                            timeout,
                            c.call_method(
                                Some("org.gnome.SessionManager"),
                                "/org/gnome/SessionManager",
                                Some("org.gnome.SessionManager"),
                                "Uninhibit",
                                &(cookie,),
                            ),
                        )
                        .await;
                    }
                    drop(fd); // closing the descriptor releases the logind inhibitor
                });
            })?;
        match ready.recv() {
            Ok(Ok(held)) => Ok(Self {
                stop: Some(stop),
                thread: Some(thread),
                held,
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(io::Error::other("keep-awake thread ended during setup"))
            }
        }
    }

    /// Which inhibitors are held.
    pub fn inhibitors(&self) -> Inhibitors {
        self.held
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upower_values_map() {
        let laptop = PowerStatus::from_upower(Some(false), Some(true), Some(2), Some(99.6));
        assert_eq!(laptop.ac_online, Some(true));
        assert!(!laptop.on_battery());
        assert!(laptop.has_battery);
        assert_eq!(laptop.battery_percent, Some(100));

        let unplugged = PowerStatus::from_upower(Some(true), Some(true), Some(2), Some(41.2));
        assert!(unplugged.on_battery());
        assert_eq!(unplugged.battery_percent, Some(41));

        // A desktop: the display device is not present (or not a battery).
        let desktop = PowerStatus::from_upower(Some(false), Some(false), Some(0), Some(0.0));
        assert!(!desktop.has_battery);
        assert_eq!(desktop.battery_percent, None);
        let ups = PowerStatus::from_upower(Some(false), Some(true), Some(3), Some(80.0));
        assert!(!ups.has_battery);

        let unknown = PowerStatus::from_upower(None, None, None, None);
        assert_eq!(unknown.ac_online, None);
        assert!(!unknown.on_battery());
        let nan = PowerStatus::from_upower(Some(false), Some(true), Some(2), Some(f64::NAN));
        assert_eq!(nan.battery_percent, None);
    }

    /// `cargo test -p gander-win power -- --ignored --nocapture`
    #[test]
    #[ignore = "needs UPower on the system bus"]
    fn live_status_is_readable() {
        let s = power_status().expect("UPower");
        eprintln!("Linux power status: {s:?} on_battery={}", s.on_battery());
    }

    /// Takes and releases the inhibitors (visible in `systemd-inhibit --list` while held).
    #[test]
    #[ignore = "needs logind and a desktop session"]
    fn live_keep_awake_starts_and_clears() {
        let guard = KeepAwake::start().expect("keep awake");
        eprintln!("Linux keep-awake inhibitors: {:?}", guard.inhibitors());
        std::thread::sleep(std::time::Duration::from_secs(5)); // time to look: systemd-inhibit --list
        drop(guard);
        drop(KeepAwake::start().expect("again"));
    }
}
