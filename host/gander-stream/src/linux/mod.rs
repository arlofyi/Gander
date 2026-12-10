// SPDX-License-Identifier: Apache-2.0
//! Linux production pieces (ADR-0009 #6-#9): the capture + encode source ([`GstSource`]), the
//! application sound ([`PipeWireAudio`]), the session-lock and power adapters, and
//! [`engine_deps`], the Linux counterpart of the host's `windows_engine` dependencies.
//!
//! The window handle the engine carries (`WindowTarget::hwnd`) is a key of
//! `gander_win::portal::registry`: the launch (`gander_win::launch::launch_and_discover`) opens
//! the portal session, the owner picks the window in the GNOME dialog, and the session is
//! registered with the started process id. The video source, the audio source, the input
//! controller and the clipboard all reach the same portal session through that key.
//!
//! - [`child`]: `gst-launch-1.0` children (fixed program path, argument vector, fd 3/4).
//! - [`rtp`]: access units back out of the child's RTP-over-pipe stream.
//! - [`gst`]: the video source, [`GstSource`].
//! - [`audio`]: the sound source, [`PipeWireAudio`].

pub mod audio;
pub mod child;
pub mod gst;
pub mod rtp;

use std::sync::Arc;

use tokio::sync::watch;

use crate::deps::{BindAddrs, LockSource, LockStatus, PowerSource, SignalSink};
use crate::engine::EngineDeps;

pub use audio::PipeWireAudio;
pub use gst::{CaptureInput, Encoder, EncoderChoice, GstSource};

/// [`LockSource`] over `gander_win::session::watch`; an unknown state counts as locked.
pub struct SessionLock {
    tx: Arc<watch::Sender<LockStatus>>,
    watcher: gander_win::session::SessionWatcher,
}

impl std::fmt::Debug for SessionLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionLock")
            .field("lock", &*self.tx.borrow())
            .finish_non_exhaustive()
    }
}

impl SessionLock {
    /// Starts watching (locked until the watcher says otherwise: fail closed).
    pub fn start() -> std::io::Result<Self> {
        let tx = Arc::new(watch::Sender::new(LockStatus {
            locked: true,
            locks: 0,
        }));
        let cb_tx = Arc::clone(&tx);
        let watcher = gander_win::session::watch(move |state| {
            cb_tx.send_modify(|s| s.observe(state.is_locked()));
        })?;
        tx.send_modify(|s| s.locked = watcher.state().is_locked());
        Ok(Self { tx, watcher })
    }

    /// Re-queries now.
    pub fn refresh(&self) {
        self.watcher.refresh();
        let locked = self.watcher.state().is_locked();
        self.tx.send_modify(|s| s.observe(locked));
    }
}

impl LockSource for SessionLock {
    fn subscribe(&self) -> watch::Receiver<LockStatus> {
        self.tx.subscribe()
    }
}

/// [`PowerSource`] over `gander_win::session::power::power_status` (unknown: not on battery).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemPower;

impl PowerSource for SystemPower {
    fn on_battery(&self) -> bool {
        gander_win::session::power::power_status().is_ok_and(|s| s.on_battery())
    }
}

/// The production engine dependencies on Linux, the counterpart of what the host's
/// `windows_engine` builds: `lock` (a [`SessionLock`], or the host's override wrapper around
/// one), [`SystemPower`], the portal-backed [`GstSource`], [`PipeWireAudio`] unless `audio` is
/// off, and the host's address list and signalling.
pub fn engine_deps(
    lock: Arc<dyn LockSource>,
    addrs: Arc<dyn BindAddrs>,
    signal: Arc<dyn SignalSink>,
    audio: bool,
) -> EngineDeps {
    EngineDeps {
        lock,
        power: Arc::new(SystemPower),
        addrs,
        signal,
        source: Arc::new(GstSource::default()),
        audio: audio.then(|| Arc::new(PipeWireAudio) as Arc<dyn crate::audio::AudioSource>),
    }
}
