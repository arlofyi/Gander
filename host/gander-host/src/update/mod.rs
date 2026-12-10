// SPDX-License-Identifier: Apache-2.0
//! Self-update from signed GitHub releases (ADR-0010; spec
//! `docs/specs/2026-12-10-self-update-and-search.md` Part 1). The OS-independent checks are in
//! [`gander_core::update`]; this module fetches, schedules, downloads and installs.
//!
//! - **Consent.** `[updates] check` in `config.toml` is absent until the owner answers the Home
//!   banner; only `true` turns checks on. Nothing is downloaded until the owner presses Install.
//! - **Cadence.** With checks on: 2 minutes after start, then every 24 hours, plus Check now.
//!   An automatic check that fails is only recorded ("last check"), never raised as an error.
//! - **Traffic.** Only [`fetch`]: GitHub, `User-Agent: Gander-Updater/<version>`, nothing else.
//! - **Install.** Linux per-user install ([`linux`]): stage, version check, renames, watchdog,
//!   restart. Windows MSI install ([`windows`]): `msiexec /passive`, exit. Anything else (a
//!   development build, `cargo run`) shows "Updates are managed by your build" and never checks
//!   or installs. A running Stream session or file transfer defers the install until it ends.
//!
//! State outside `config.toml` (highest version verified, the version dismissed with Later, the
//! last check) is kept in `<data>/update/state.json`; downloads go to `<data>/update/`.

pub mod fetch;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gander_core::update::{Component, DownloadCheck, Offer, Version};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

pub use fetch::{Client, FetchError, Source};

/// First automatic check after start.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(120);

/// Between automatic checks.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// How often a deferred install looks again whether the Stream session or transfer ended.
const IDLE_POLL: Duration = Duration::from_secs(5);

/// The version this host runs.
pub fn running_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: Vec::new(),
    })
}

// ---------------------------------------------------------------------------------------------
// Restart signal
// ---------------------------------------------------------------------------------------------

static RESTART: AtomicBool = AtomicBool::new(false);

fn restart_notify() -> &'static tokio::sync::Notify {
    static N: OnceLock<tokio::sync::Notify> = OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// Asks the host to exit so the update can take over (the tray app quits; a headless host stops
/// waiting for Ctrl+C).
pub fn request_restart() {
    RESTART.store(true, Ordering::SeqCst);
    restart_notify().notify_waiters();
    restart_notify().notify_one();
    #[cfg(feature = "ui")]
    crate::ui::app::wake();
}

/// Whether an update asked the host to exit.
pub fn restart_requested() -> bool {
    RESTART.load(Ordering::SeqCst)
}

/// Resolves when an update asks the host to exit.
pub async fn restart_wanted() {
    if restart_requested() {
        return;
    }
    restart_notify().notified().await;
}

// ---------------------------------------------------------------------------------------------
// Where the host runs from
// ---------------------------------------------------------------------------------------------

/// How this copy of the host was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// `install-linux`'s per-user install (`install.json` beside the binary).
    LinuxUser {
        /// `<prefix>/lib/gander`.
        dir: PathBuf,
    },
    /// The per-user MSI (`%LOCALAPPDATA%\Programs\Gander`).
    WindowsMsi {
        /// The install folder.
        dir: PathBuf,
    },
    /// A development build or an unknown layout: updates are managed by the build.
    Dev,
}

impl InstallKind {
    /// From the running executable.
    pub fn detect() -> Self {
        let Ok(exe) = std::env::current_exe() else {
            return Self::Dev;
        };
        Self::of_exe(&exe)
    }

    /// For the executable at `exe`.
    pub fn of_exe(exe: &Path) -> Self {
        #[cfg(target_os = "linux")]
        if let Some(dir) = linux::install_dir_of(exe) {
            return Self::LinuxUser { dir };
        }
        #[cfg(windows)]
        if let Some(dir) = windows::msi_install_dir_of(exe) {
            return Self::WindowsMsi { dir };
        }
        let _ = exe;
        Self::Dev
    }

    /// Whether this copy installs updates itself.
    pub fn installs(&self) -> bool {
        !matches!(self, Self::Dev)
    }
}

// ---------------------------------------------------------------------------------------------
// One check, one download (also what the end-to-end test drives)
// ---------------------------------------------------------------------------------------------

/// What one check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    /// The release version the manifest names (verified).
    pub release: Version,
    /// What it offers this host.
    pub offer: Offer,
    /// The release notes.
    pub notes: String,
    /// The download URL of the offered asset (`Offer::Update` only).
    pub asset_url: Option<String>,
}

/// Fetches the latest release, its manifest and signature; verifies the signature (before
/// parsing), the tag, and decides with [`gander_core::update::evaluate`].
pub fn check_once(
    client: &Client,
    component: &str,
    running: &Version,
    highest_seen: Option<&Version>,
) -> Result<CheckResult, FetchError> {
    use gander_core::update::{
        MANIFEST_ASSET, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, SIGNATURE_ASSET,
    };
    let release = client.latest_release()?;
    let manifest_url = &release
        .asset(MANIFEST_ASSET)
        .ok_or_else(|| FetchError::Release(format!("the release has no {MANIFEST_ASSET}")))?
        .browser_download_url;
    let sig_url = &release
        .asset(SIGNATURE_ASSET)
        .ok_or_else(|| FetchError::Release(format!("the release has no {SIGNATURE_ASSET}")))?
        .browser_download_url;
    let manifest = client.fetch_small(manifest_url, MAX_MANIFEST_BYTES as u64, "the manifest")?;
    let signature = client.fetch_small(sig_url, MAX_SIGNATURE_BYTES as u64, "the signature")?;
    let m = gander_core::update::verify_manifest(&manifest, &signature)?;
    if m.tag != release.tag_name {
        return Err(FetchError::Release(format!(
            "the manifest is for {} but the release is {}",
            m.tag, release.tag_name
        )));
    }
    let release_version = m.release_version()?;
    let offer = gander_core::update::evaluate(&m, component, running, highest_seen)?;
    let asset_url = match &offer {
        Offer::Update { component: c, .. } => Some(
            release
                .asset(&c.asset)
                .ok_or_else(|| FetchError::Release(format!("the release has no {}", c.asset)))?
                .browser_download_url
                .clone(),
        ),
        _ => None,
    };
    Ok(CheckResult {
        release: release_version,
        offer,
        notes: m.notes,
        asset_url,
    })
}

/// Creates `dir` for the owner only (0700 on Unix).
pub fn private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Downloads the asset of `component` from `url` into `dir` (a private folder), checking size
/// and SHA-256 as it streams. Returns the verified file; on any failure nothing is left behind.
pub fn download_verified(
    client: &Client,
    name: &str,
    component: &Component,
    url: &str,
    dir: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<PathBuf, FetchError> {
    private_dir(dir)?;
    let mut check = DownloadCheck::new(name, component)?;
    let path = dir.join(&component.asset);
    let part = dir.join(format!("{}.part", component.asset));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts.open(&part)?;
    let result = client
        .download(url, &mut file, &mut check, component.size, progress)
        .and_then(|()| check.finish().map_err(FetchError::from));
    drop(file);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &path)?;
    Ok(path)
}

// ---------------------------------------------------------------------------------------------
// State kept between starts
// ---------------------------------------------------------------------------------------------

/// The result of the last check, as the Settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum CheckOutcome {
    /// Nothing newer.
    UpToDate,
    /// A newer version was found.
    Available {
        /// Its version.
        version: String,
    },
    /// The check failed (network, signature, ...).
    Failed {
        /// Why, fit to show.
        message: String,
    },
}

/// `<data>/update/state.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Persisted {
    /// Highest release version ever verified (anti-rollback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    highest_seen: Option<String>,
    /// The version the owner pressed Later on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dismissed: Option<String>,
    /// The last version a notification was shown for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notified: Option<String>,
    /// When the last check ran.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    last_check_at: Option<OffsetDateTime>,
    /// Its result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_outcome: Option<CheckOutcome>,
}

impl Persisted {
    fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) {
        let Some(dir) = path.parent() else { return };
        if private_dir(dir).is_err() {
            return;
        }
        let tmp = path.with_extension("json.tmp");
        if let Ok(text) = serde_json::to_vec_pretty(self)
            && std::fs::write(&tmp, text).is_ok()
        {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The view the UI reads
// ---------------------------------------------------------------------------------------------

/// Where an accepted update is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallPhase {
    /// Nothing is being installed.
    Idle,
    /// Downloading: bytes so far of the total.
    Downloading {
        /// Bytes received.
        done: u64,
        /// Bytes expected.
        total: u64,
    },
    /// Downloaded and verified; waiting for the Stream session or transfer to end.
    Waiting,
    /// Replacing the files.
    Installing,
    /// Gander is restarting into the new version.
    Restarting,
    /// The install failed (nothing was changed, or it was rolled back).
    Failed(String),
}

/// A found update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableView {
    /// `0.2.0`.
    pub version: String,
    /// The release notes.
    pub notes: String,
}

/// What the Home banner, the tray item and the Settings "Updates" section show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateView {
    /// Whether this host has an updater at all (`false` in tests and headless harnesses).
    pub supported: bool,
    /// `[updates] check`: `None` until the owner answered.
    pub consent: Option<bool>,
    /// A development build: "Updates are managed by your build".
    pub managed_by_build: bool,
    /// A check is running.
    pub checking: bool,
    /// The last check and its result.
    pub last_check: Option<(OffsetDateTime, CheckOutcome)>,
    /// The error of the last Check now (shown as an error; automatic checks never are).
    pub manual_error: Option<String>,
    /// A newer version, if one was found.
    pub available: Option<AvailableView>,
    /// The owner pressed Later on the available version.
    pub dismissed: bool,
    /// The install in progress.
    pub phase: InstallPhase,
    /// The version that runs now.
    pub running: String,
}

impl UpdateView {
    /// A host without an updater.
    pub fn unsupported() -> Self {
        Self {
            supported: false,
            consent: None,
            managed_by_build: false,
            checking: false,
            last_check: None,
            manual_error: None,
            available: None,
            dismissed: false,
            phase: InstallPhase::Idle,
            running: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    /// Whether the one-time consent prompt should show.
    pub fn wants_consent(&self) -> bool {
        self.supported && !self.managed_by_build && self.consent.is_none()
    }

    /// The available version the banner and the tray item announce (not after Later).
    pub fn announced(&self) -> Option<&AvailableView> {
        if self.dismissed {
            None
        } else {
            self.available.as_ref()
        }
    }
}

/// A notification for the tray ("Gander 0.2.0 is available").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    /// Bold first line.
    pub title: String,
    /// Detail line.
    pub body: String,
}

// ---------------------------------------------------------------------------------------------
// The service
// ---------------------------------------------------------------------------------------------

/// What the updater is built from.
pub struct UpdaterOptions {
    /// The host's data folder (`<data>/update/` is used).
    pub data_dir: PathBuf,
    /// `[updates] check` at start.
    pub consent: Option<bool>,
    /// How this copy was installed.
    pub install: InstallKind,
    /// Where releases come from.
    pub source: Source,
    /// Whether a Stream session or a file transfer is active (the install waits).
    pub busy: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The host's arguments, for the restart.
    pub args: Vec<String>,
    /// First automatic check after start (default [`FIRST_CHECK_AFTER`]).
    pub first_check_after: Duration,
}

impl std::fmt::Debug for UpdaterOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdaterOptions")
            .field("data_dir", &self.data_dir)
            .field("install", &self.install)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
struct Found {
    version: Version,
    notes: String,
    component: Component,
    url: String,
}

struct Shared {
    consent: Option<bool>,
    persisted: Persisted,
    checking: bool,
    manual_error: Option<String>,
    found: Option<Found>,
    phase: InstallPhase,
    want_check: Option<bool>,
    want_install: bool,
    next_check: Option<Instant>,
    notices: Vec<UpdateNotice>,
    stop: bool,
}

struct Inner {
    opts: UpdaterOptions,
    component: Option<&'static str>,
    shared: Mutex<Shared>,
    cv: Condvar,
}

/// The update service: one background thread. Cheap to clone.
#[derive(Clone)]
pub struct Updater {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Updater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updater")
            .field("install", &self.inner.opts.install)
            .finish_non_exhaustive()
    }
}

impl Updater {
    /// Starts the service thread.
    pub fn start(opts: UpdaterOptions) -> Self {
        let persisted = Persisted::load(&state_path(&opts.data_dir));
        let checks = opts.consent == Some(true) && opts.install.installs();
        let next_check = checks.then(|| Instant::now() + opts.first_check_after);
        let me = Self {
            inner: Arc::new(Inner {
                component: gander_core::update::host_component(),
                shared: Mutex::new(Shared {
                    consent: opts.consent,
                    persisted,
                    checking: false,
                    manual_error: None,
                    found: None,
                    phase: InstallPhase::Idle,
                    want_check: None,
                    want_install: false,
                    next_check,
                    notices: Vec::new(),
                    stop: false,
                }),
                cv: Condvar::new(),
                opts,
            }),
        };
        let worker = me.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("gander-update".to_owned())
            .spawn(move || worker.run())
        {
            eprintln!("the update checker could not start: {e}");
        }
        me
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.inner.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn state_path(&self) -> PathBuf {
        state_path(&self.inner.opts.data_dir)
    }

    /// The UI's view.
    pub fn view(&self) -> UpdateView {
        let s = self.lock();
        let dev = !self.inner.opts.install.installs() || self.inner.component.is_none();
        let available = s.found.as_ref().map(|f| AvailableView {
            version: f.version.to_string(),
            notes: f.notes.clone(),
        });
        let dismissed = match (&available, &s.persisted.dismissed) {
            (Some(a), Some(d)) => a.version == *d,
            _ => false,
        };
        UpdateView {
            supported: true,
            consent: s.consent,
            managed_by_build: dev,
            checking: s.checking,
            last_check: s
                .persisted
                .last_check_at
                .zip(s.persisted.last_outcome.clone()),
            manual_error: s.manual_error.clone(),
            available,
            dismissed,
            phase: s.phase.clone(),
            running: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    /// The owner answered the prompt or flipped the switch (the caller saved `config.toml`).
    pub fn set_consent(&self, on: bool) {
        let mut s = self.lock();
        s.consent = Some(on);
        if on && self.inner.opts.install.installs() {
            // Turned on by hand: look now rather than in 2 minutes.
            s.next_check = Some(Instant::now() + Duration::from_secs(3));
        } else {
            s.next_check = None;
            s.found = None;
        }
        self.inner.cv.notify_all();
    }

    /// Check now (the Settings button). Works whatever the switch says; the owner asked.
    pub fn check_now(&self) {
        if !self.inner.opts.install.installs() {
            return;
        }
        let mut s = self.lock();
        s.want_check = Some(true);
        s.manual_error = None;
        self.inner.cv.notify_all();
    }

    /// Install (the banner or Settings button): download, verify, wait for idle, install.
    pub fn install(&self) {
        if !self.inner.opts.install.installs() {
            return;
        }
        let mut s = self.lock();
        if s.found.is_some() && matches!(s.phase, InstallPhase::Idle | InstallPhase::Failed(_)) {
            s.want_install = true;
            self.inner.cv.notify_all();
        }
    }

    /// Later: hides the banner and the tray item until a newer version appears.
    pub fn dismiss(&self) {
        let mut s = self.lock();
        if let Some(f) = &s.found {
            s.persisted.dismissed = Some(f.version.to_string());
            let p = s.persisted.clone();
            drop(s);
            p.save(&self.state_path());
        }
    }

    /// Notifications queued since the last call.
    pub fn take_notices(&self) -> Vec<UpdateNotice> {
        std::mem::take(&mut self.lock().notices)
    }

    /// Stops the thread (at exit).
    pub fn stop(&self) {
        self.lock().stop = true;
        self.inner.cv.notify_all();
    }

    fn run(&self) {
        loop {
            let job = {
                let mut s = self.lock();
                loop {
                    if s.stop {
                        return;
                    }
                    if s.want_install {
                        s.want_install = false;
                        break Job::Install;
                    }
                    if let Some(manual) = s.want_check.take() {
                        break Job::Check { manual };
                    }
                    let enabled = s.consent == Some(true) && self.inner.opts.install.installs();
                    match (enabled, s.next_check) {
                        (true, Some(at)) if Instant::now() >= at => {
                            break Job::Check { manual: false };
                        }
                        (true, Some(at)) => {
                            let wait = at.saturating_duration_since(Instant::now());
                            s = self
                                .inner
                                .cv
                                .wait_timeout(s, wait)
                                .unwrap_or_else(|e| e.into_inner())
                                .0;
                        }
                        _ => {
                            s = self.inner.cv.wait(s).unwrap_or_else(|e| e.into_inner());
                        }
                    }
                }
            };
            match job {
                Job::Check { manual } => self.do_check(manual),
                Job::Install => self.do_install(),
            }
        }
    }

    fn do_check(&self, manual: bool) {
        let Some(component) = self.inner.component else {
            return;
        };
        let highest = {
            let mut s = self.lock();
            s.checking = true;
            s.persisted
                .highest_seen
                .as_deref()
                .and_then(|v| Version::parse(v).ok())
        };
        let client = Client::new(self.inner.opts.source.clone());
        let result = check_once(&client, component, &running_version(), highest.as_ref());
        let mut s = self.lock();
        s.checking = false;
        s.next_check = Some(Instant::now() + CHECK_INTERVAL);
        let outcome = match result {
            Ok(r) => {
                if highest.as_ref().is_none_or(|h| r.release > *h) {
                    s.persisted.highest_seen = Some(r.release.to_string());
                }
                match r.offer {
                    Offer::Update { version, component } => {
                        let v = version.to_string();
                        if s.persisted.notified.as_deref() != Some(v.as_str())
                            && s.persisted.dismissed.as_deref() != Some(v.as_str())
                        {
                            s.persisted.notified = Some(v.clone());
                            s.notices.push(UpdateNotice {
                                title: format!("Gander {v} is available"),
                                body: "Open Gander to see what changed and install it.".to_owned(),
                            });
                        }
                        s.found = Some(Found {
                            version,
                            notes: r.notes,
                            component,
                            url: r.asset_url.unwrap_or_default(),
                        });
                        CheckOutcome::Available { version: v }
                    }
                    _ => {
                        s.found = None;
                        CheckOutcome::UpToDate
                    }
                }
            }
            Err(e) => {
                let message = e.to_string();
                tracing::info!(error = %message, manual, "update check failed");
                if manual {
                    s.manual_error = Some(message.clone());
                }
                CheckOutcome::Failed { message }
            }
        };
        s.persisted.last_check_at = Some(OffsetDateTime::now_utc());
        s.persisted.last_outcome = Some(outcome);
        let p = s.persisted.clone();
        drop(s);
        p.save(&self.state_path());
    }

    fn set_phase(&self, phase: InstallPhase) {
        self.lock().phase = phase;
    }

    fn do_install(&self) {
        let Some(found) = self.lock().found.clone() else {
            return;
        };
        let name = self.inner.component.unwrap_or("host");
        let total = found.component.size;
        self.set_phase(InstallPhase::Downloading { done: 0, total });
        let client = Client::new(self.inner.opts.source.clone());
        let dir = self.inner.opts.data_dir.join("update");
        let me = self.clone();
        let mut last = Instant::now();
        let mut progress = move |done: u64| {
            if last.elapsed() >= Duration::from_millis(250) {
                last = Instant::now();
                me.set_phase(InstallPhase::Downloading { done, total });
            }
        };
        let file = match download_verified(
            &client,
            name,
            &found.component,
            &found.url,
            &dir,
            &mut progress,
        ) {
            Ok(f) => f,
            Err(e) => {
                self.set_phase(InstallPhase::Failed(e.to_string()));
                return;
            }
        };
        // A Stream session or a transfer defers the restart until it ends.
        while (self.inner.opts.busy)() {
            let mut s = self.lock();
            if s.stop {
                return;
            }
            s.phase = InstallPhase::Waiting;
            drop(
                self.inner
                    .cv
                    .wait_timeout(s, IDLE_POLL)
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
        self.set_phase(InstallPhase::Installing);
        match self.install_file(&file, &found.version.to_string()) {
            Ok(()) => {
                self.set_phase(InstallPhase::Restarting);
                tracing::info!(version = %found.version, "update installed; restarting");
                request_restart();
            }
            Err(e) => {
                let _ = std::fs::remove_file(&file);
                self.set_phase(InstallPhase::Failed(e));
            }
        }
    }

    #[allow(clippy::unused_self)]
    fn install_file(&self, file: &Path, version: &str) -> Result<(), String> {
        match &self.inner.opts.install {
            #[cfg(target_os = "linux")]
            InstallKind::LinuxUser { dir } => {
                let r = linux::install(dir, version, file, &self.inner.opts.args)
                    .map_err(|e| e.to_string());
                let _ = std::fs::remove_file(file);
                r
            }
            #[cfg(windows)]
            InstallKind::WindowsMsi { .. } => {
                windows::launch_msi(file).map_err(|e| format!("msiexec could not start: {e}"))
            }
            _ => {
                let _ = (file, version);
                Err("Updates are managed by your build.".to_owned())
            }
        }
    }
}

enum Job {
    Check { manual: bool },
    Install,
}

fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("update").join("state.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gander-update-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_dev_build_never_checks_and_says_so() {
        let dir = tmp("dev");
        let u = Updater::start(UpdaterOptions {
            data_dir: dir.clone(),
            consent: Some(true),
            install: InstallKind::Dev,
            source: Source::github(),
            busy: Arc::new(|| false),
            args: Vec::new(),
            first_check_after: Duration::ZERO,
        });
        u.check_now();
        u.install();
        std::thread::sleep(Duration::from_millis(100));
        let v = u.view();
        assert!(v.managed_by_build);
        assert!(!v.wants_consent());
        assert!(v.last_check.is_none(), "a dev build made a request");
        assert_eq!(v.phase, InstallPhase::Idle);
        u.stop();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn consent_is_asked_once_and_off_means_no_checks() {
        let dir = tmp("consent");
        let u = Updater::start(UpdaterOptions {
            data_dir: dir.clone(),
            consent: None,
            install: InstallKind::LinuxUser { dir: dir.clone() },
            source: Source::github(),
            busy: Arc::new(|| false),
            args: Vec::new(),
            first_check_after: Duration::ZERO,
        });
        std::thread::sleep(Duration::from_millis(50));
        let v = u.view();
        assert!(v.wants_consent() || v.managed_by_build);
        assert!(v.last_check.is_none());
        u.set_consent(false);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!u.view().wants_consent());
        assert!(u.view().last_check.is_none());
        u.stop();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_state_file_round_trips() {
        let dir = tmp("state");
        let p = Persisted {
            highest_seen: Some("0.3.0".into()),
            dismissed: Some("0.3.0".into()),
            notified: None,
            last_check_at: Some(OffsetDateTime::UNIX_EPOCH),
            last_outcome: Some(CheckOutcome::Failed {
                message: "offline".into(),
            }),
        };
        let path = state_path(&dir);
        p.save(&path);
        assert_eq!(Persisted::load(&path), p);
        assert_eq!(
            Persisted::load(&dir.join("missing.json")),
            Persisted::default()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn later_hides_only_that_version() {
        let mut v = UpdateView::unsupported();
        v.available = Some(AvailableView {
            version: "0.3.0".into(),
            notes: String::new(),
        });
        assert!(v.announced().is_some());
        v.dismissed = true;
        assert!(v.announced().is_none());
    }
}
