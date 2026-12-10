// SPDX-License-Identifier: Apache-2.0
//! The Linux install step (spec Part 1, "Host install step"): only for the per-user install that
//! `cargo xtask install-linux` writes (`<prefix>/lib/gander` with `install.json`).
//!
//! 1. [`stage`]: unpack the verified tarball into `<lib>/.staging-<version>/`, refusing any entry
//!    that is not a plain file directly in the top folder `gander-<version>/` (no links, devices,
//!    sub-folders, absolute or `..` paths); both binaries must be there.
//! 2. [`check_version`]: the staged `gander-host --version` must print `gander-host <version>`.
//! 3. [`swap`]: rename the running binaries to `*.old`, rename the staged ones in (same folder, so
//!    renames only), record the new version in `install.json`. A failure half-way is undone.
//! 4. [`spawn_watchdog`]: the OLD binary (now `gander-host.old`) is started detached as
//!    `--post-update-check`; then the host exits.
//! 5. [`run_watchdog`] (in that process): waits for the old host to end, starts the new one with
//!    the same arguments and [`MARKER_ENV`] set, and waits up to 30 s for it to write the marker
//!    (it does once it listens: [`after_start`]). No marker, or the new host exits first: the
//!    new host is stopped, the `*.old` files are renamed back, `install.json` is restored and the
//!    old host is started again.
//! 6. [`after_start`]: a host that runs from the install removes `*.old` and stale staging folders.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The marker `install-linux` writes into `<prefix>/lib/gander`.
pub const INSTALL_JSON: &str = "install.json";

/// `install.json` `kind` of the per-user install.
pub const KIND_LINUX_USER: &str = "linux-user";

/// The binaries an update replaces.
pub const BINARIES: [&str; 2] = ["gander-host", "gander-render"];

/// Set by the watchdog for the new host: where to write the "I am listening" marker.
pub const MARKER_ENV: &str = "GANDER_UPDATE_MARKER";

/// The marker file name (in the install folder).
pub const MARKER_FILE: &str = ".update-ok";

/// How long the new host has to write the marker.
pub const START_TIMEOUT: Duration = Duration::from_secs(30);

/// How long the watchdog waits for the old host to exit.
const EXIT_TIMEOUT: Duration = Duration::from_secs(60);

/// Largest tarball member taken (bytes).
const MAX_MEMBER: u64 = 512 * 1024 * 1024;

/// Most members read from a tarball.
const MAX_MEMBERS: usize = 64;

/// `install.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallMarker {
    /// Always [`KIND_LINUX_USER`].
    pub kind: String,
    /// The installed version.
    pub version: String,
    /// The version before the last self-update (for the rollback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
}

/// Reads `<dir>/install.json`; `None` when absent or not a per-user install.
pub fn read_marker(dir: &Path) -> Option<InstallMarker> {
    let bytes = std::fs::read(dir.join(INSTALL_JSON)).ok()?;
    let m: InstallMarker = serde_json::from_slice(&bytes).ok()?;
    (m.kind == KIND_LINUX_USER).then_some(m)
}

fn write_marker(dir: &Path, m: &InstallMarker) -> std::io::Result<()> {
    let tmp = dir.join(format!(".{INSTALL_JSON}.tmp"));
    let mut text = serde_json::to_string_pretty(m).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(INSTALL_JSON))
}

/// The install folder `exe` runs from, if it is a per-user install (`install.json` beside it).
pub fn install_dir_of(exe: &Path) -> Option<PathBuf> {
    let exe = std::fs::canonicalize(exe).ok()?;
    let dir = exe.parent()?.to_path_buf();
    read_marker(&dir)?;
    Some(dir)
}

/// What went wrong installing.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// The tarball has something it must not.
    #[error("the update package is not valid: {0}")]
    Package(String),
    /// The new binary does not report the expected version.
    #[error("the new version did not start: {0}")]
    Version(String),
    /// File system.
    #[error("{what}: {source}")]
    Io {
        /// What was being done.
        what: String,
        /// The error.
        source: std::io::Error,
    },
}

fn io(what: impl Into<String>) -> impl FnOnce(std::io::Error) -> InstallError {
    let what = what.into();
    move |source| InstallError::Io { what, source }
}

/// The staging folder for `version`.
pub fn staging_dir(lib: &Path, version: &str) -> PathBuf {
    lib.join(format!(".staging-{version}"))
}

/// Step 1: unpacks `tarball` (gzip tar) into a fresh staging folder; see the module docs.
pub fn stage(lib: &Path, version: &str, tarball: &Path) -> Result<PathBuf, InstallError> {
    let dir = staging_dir(lib, version);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(io(format!("remove {}", dir.display())))?;
    }
    std::fs::create_dir(&dir).map_err(io(format!("create {}", dir.display())))?;
    let result = unpack(&dir, version, tarball);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result.map(|()| dir)
}

fn unpack(dir: &Path, version: &str, tarball: &Path) -> Result<(), InstallError> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let top = format!("gander-{version}");
    let file = std::fs::File::open(tarball).map_err(io("open the download"))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let bad = |why: String| InstallError::Package(why);
    let mut seen = std::collections::BTreeSet::new();
    let entries = archive
        .entries()
        .map_err(|e| bad(format!("not a tar.gz: {e}")))?;
    for (i, entry) in entries.enumerate() {
        if i >= MAX_MEMBERS {
            return Err(bad("too many entries".into()));
        }
        let mut entry = entry.map_err(|e| bad(format!("broken entry: {e}")))?;
        let raw = entry.path_bytes().into_owned();
        let path = std::str::from_utf8(&raw)
            .map_err(|_| bad("an entry name is not UTF-8".into()))?
            .trim_end_matches('/')
            .to_owned();
        let kind = entry.header().entry_type();
        // The top folder itself.
        if path == top && kind.is_dir() {
            continue;
        }
        let name = path
            .strip_prefix(&top)
            .and_then(|r| r.strip_prefix('/'))
            .ok_or_else(|| bad(format!("{path:?} is outside {top}/")))?;
        if !gander_core::update::is_plain_asset_name(name) {
            return Err(bad(format!("{path:?} is not a plain file in {top}/")));
        }
        if !kind.is_file() {
            return Err(bad(format!("{path:?} is not a plain file")));
        }
        let size = entry.size();
        if size > MAX_MEMBER {
            return Err(bad(format!("{path:?} is too large")));
        }
        if !seen.insert(name.to_owned()) {
            return Err(bad(format!("{path:?} appears twice")));
        }
        let exec = BINARIES.contains(&name);
        let target = dir.join(name);
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(if exec { 0o755 } else { 0o644 })
            .open(&target)
            .map_err(io(format!("create {}", target.display())))?;
        let copied = std::io::copy(&mut (&mut entry).take(MAX_MEMBER), &mut out)
            .map_err(|e| bad(format!("{path:?}: {e}")))?;
        if copied != size {
            return Err(bad(format!("{path:?} is truncated")));
        }
        out.flush().map_err(io("write"))?;
    }
    for b in BINARIES {
        if !seen.contains(b) {
            return Err(bad(format!("{top}/{b} is missing")));
        }
    }
    Ok(())
}

/// Step 2: `<staging>/gander-host --version` must print `gander-host <version>` within 10 s.
pub fn check_version(staging: &Path, version: &str) -> Result<(), InstallError> {
    let exe = staging.join("gander-host");
    let mut child = Command::new(&exe)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| InstallError::Version(format!("{}: {e}", exe.display())))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(InstallError::Version("--version did not return".into()));
            }
            Err(e) => return Err(InstallError::Version(e.to_string())),
        }
    }
    let mut out = String::new();
    if let Some(s) = child.stdout.take() {
        let _ = s.take(4096).read_to_string(&mut out);
    }
    let want = format!("gander-host {version}");
    if out.lines().next().map(str::trim) == Some(want.as_str()) {
        Ok(())
    } else {
        Err(InstallError::Version(format!(
            "expected {want:?}, got {:?}",
            out.lines().next().unwrap_or("")
        )))
    }
}

fn old_name(b: &str) -> String {
    format!("{b}.old")
}

/// Step 3: renames only. On success `<lib>/<bin>.old` holds the previous binaries.
pub fn swap(lib: &Path, staging: &Path, version: &str) -> Result<(), InstallError> {
    let marker = read_marker(lib)
        .ok_or_else(|| InstallError::Package(format!("{} has no {INSTALL_JSON}", lib.display())))?;
    let mut done: Vec<&str> = Vec::new();
    let undo = |done: &[&str]| {
        for b in done.iter().rev() {
            let _ = std::fs::rename(lib.join(old_name(b)), lib.join(b));
        }
    };
    for b in BINARIES {
        let cur = lib.join(b);
        let old = lib.join(old_name(b));
        let _ = std::fs::remove_file(&old);
        let step = std::fs::rename(&cur, &old).and_then(|()| {
            std::fs::rename(staging.join(b), &cur).inspect_err(|_| {
                let _ = std::fs::rename(&old, &cur);
            })
        });
        if let Err(e) = step {
            undo(&done);
            return Err(InstallError::Io {
                what: format!("replace {}", cur.display()),
                source: e,
            });
        }
        done.push(b);
    }
    let new = InstallMarker {
        kind: KIND_LINUX_USER.to_owned(),
        version: version.to_owned(),
        previous: Some(marker.version.clone()),
    };
    if let Err(e) = write_marker(lib, &new) {
        undo(&done);
        return Err(InstallError::Io {
            what: format!("write {INSTALL_JSON}"),
            source: e,
        });
    }
    let _ = std::fs::remove_dir_all(staging);
    Ok(())
}

/// Undoes [`swap`]: the `*.old` binaries go back and `install.json` names the previous version.
pub fn rollback(lib: &Path) -> Result<(), InstallError> {
    for b in BINARIES {
        let old = lib.join(old_name(b));
        if old.exists() {
            std::fs::rename(&old, lib.join(b)).map_err(io(format!("restore {b}")))?;
        }
    }
    if let Some(m) = read_marker(lib)
        && let Some(prev) = m.previous
    {
        write_marker(
            lib,
            &InstallMarker {
                kind: KIND_LINUX_USER.to_owned(),
                version: prev,
                previous: None,
            },
        )
        .map_err(io(format!("write {INSTALL_JSON}")))?;
    }
    Ok(())
}

/// Starts `exe` with `args` in its own process group, detached from this process's terminal
/// and standard streams, so it outlives this process.
pub fn spawn_detached(
    exe: &Path,
    args: &[String],
    env: Option<(&str, &Path)>,
) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt as _;
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    match env {
        Some((k, v)) => {
            cmd.env(k, v);
        }
        None => {
            cmd.env_remove(MARKER_ENV);
        }
    }
    cmd.spawn()
}

/// What the watchdog is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchdogParams {
    /// The install folder.
    pub dir: PathBuf,
    /// The old host's process id (waited for before the new one starts).
    pub pid: Option<u32>,
    /// The new version (for the log line only).
    pub version: String,
    /// The host's arguments, passed on unchanged.
    pub args: Vec<String>,
    /// How long the new host has to write its marker.
    pub timeout: Duration,
}

impl WatchdogParams {
    /// The command-line form, after `--post-update-check`.
    pub fn to_args(&self) -> Vec<String> {
        let mut v = vec![
            "--dir".to_owned(),
            self.dir.to_string_lossy().into_owned(),
            "--version".to_owned(),
            self.version.clone(),
        ];
        if let Some(pid) = self.pid {
            v.extend(["--pid".to_owned(), pid.to_string()]);
        }
        v.push("--".to_owned());
        v.extend(self.args.iter().cloned());
        v
    }

    /// Parses what [`WatchdogParams::to_args`] wrote.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut p = Self {
            dir: PathBuf::new(),
            pid: None,
            version: String::new(),
            args: Vec::new(),
            timeout: START_TIMEOUT,
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--dir" => p.dir = it.next().ok_or("--dir needs a value")?.into(),
                "--version" => p.version = it.next().ok_or("--version needs a value")?.clone(),
                "--pid" => {
                    p.pid = Some(
                        it.next()
                            .ok_or("--pid needs a value")?
                            .parse()
                            .map_err(|_| "--pid is not a number")?,
                    )
                }
                "--" => {
                    p.args = it.cloned().collect();
                    break;
                }
                other => return Err(format!("unknown argument {other}")),
            }
        }
        if p.dir.as_os_str().is_empty() || p.version.is_empty() {
            return Err("--post-update-check needs --dir and --version".into());
        }
        Ok(p)
    }
}

/// Step 4: starts `<lib>/gander-host.old --post-update-check ...` detached. `wait_pid` is the
/// process the watchdog waits for before it starts the new host (the running host).
pub fn spawn_watchdog(
    lib: &Path,
    version: &str,
    args: &[String],
    wait_pid: Option<u32>,
) -> std::io::Result<()> {
    let params = WatchdogParams {
        dir: lib.to_path_buf(),
        pid: wait_pid,
        version: version.to_owned(),
        args: args.to_vec(),
        timeout: START_TIMEOUT,
    };
    let mut argv = vec!["--post-update-check".to_owned()];
    argv.extend(params.to_args());
    spawn_detached(&lib.join(old_name("gander-host")), &argv, None).map(drop)
}

/// How the update ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogOutcome {
    /// The new host started and wrote its marker.
    Started,
    /// It did not: the old binaries are back and the old host was started again.
    RolledBack,
}

fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && std::fs::read_to_string(format!("/proc/{pid}/stat"))
            // A zombie (state Z) has exited.
            .map(|s| {
                s.rsplit_once(')')
                    .is_none_or(|(_, rest)| !rest.trim_start().starts_with('Z'))
            })
            .unwrap_or(false)
}

/// Step 5, in the watchdog process. See the module docs.
pub fn run_watchdog(p: &WatchdogParams) -> Result<WatchdogOutcome, InstallError> {
    if let Some(pid) = p.pid {
        let until = Instant::now() + EXIT_TIMEOUT;
        while alive(pid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let marker = p.dir.join(MARKER_FILE);
    let _ = std::fs::remove_file(&marker);
    let host = p.dir.join("gander-host");
    let started = spawn_detached(&host, &p.args, Some((MARKER_ENV, &marker)));
    let ok = match started {
        Ok(mut child) => {
            let until = Instant::now() + p.timeout;
            let ok = loop {
                if marker.exists() {
                    break true;
                }
                match child.try_wait() {
                    Ok(None) if Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    // Exited before it listened, timed out, or cannot be watched.
                    _ => break marker.exists(),
                }
            };
            if !ok {
                let _ = child.kill();
                let _ = child.wait();
            }
            ok
        }
        Err(_) => false,
    };
    let _ = std::fs::remove_file(&marker);
    if ok {
        return Ok(WatchdogOutcome::Started);
    }
    rollback(&p.dir)?;
    // The old host again, as it was started.
    let _ = spawn_detached(&host, &p.args, None);
    Ok(WatchdogOutcome::RolledBack)
}

/// Step 6, in every host started from a per-user install once it listens: writes the marker
/// the watchdog waits for (when [`MARKER_ENV`] names one in this folder), then removes `*.old`
/// and stale staging folders. Returns whether a marker was written.
pub fn after_start(exe: &Path) -> bool {
    let Some(dir) = install_dir_of(exe) else {
        return false;
    };
    let mut wrote = false;
    if let Some(m) = std::env::var_os(MARKER_ENV).map(PathBuf::from) {
        // Only the one file name in this install folder: the variable is not a write primitive.
        if m == dir.join(MARKER_FILE) {
            wrote = std::fs::write(&m, b"ok\n").is_ok();
        }
    }
    cleanup(&dir);
    wrote
}

/// Removes `*.old` binaries and `.staging-*` folders in `dir`.
pub fn cleanup(dir: &Path) {
    for b in BINARIES {
        let _ = std::fs::remove_file(dir.join(old_name(b)));
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(".staging-")
                && e.file_type().is_ok_and(|t| t.is_dir())
            {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// Steps 1 to 4 for a verified tarball: stage, check the version, swap, start the watchdog
/// (which waits for this process to exit). The caller then exits the host.
pub fn install(
    lib: &Path,
    version: &str,
    tarball: &Path,
    args: &[String],
) -> Result<(), InstallError> {
    install_with(lib, version, tarball, args, Some(std::process::id()))
}

/// [`install`] with the process the watchdog waits for (`None`: start the new host at once).
pub fn install_with(
    lib: &Path,
    version: &str,
    tarball: &Path,
    args: &[String],
    wait_pid: Option<u32>,
) -> Result<(), InstallError> {
    let staging = stage(lib, version, tarball)?;
    if let Err(e) = check_version(&staging, version) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    swap(lib, &staging, version)?;
    if let Err(e) = spawn_watchdog(lib, version, args, wait_pid) {
        // Without the watchdog nothing would start the new host: put the old one back.
        let _ = rollback(lib);
        return Err(InstallError::Io {
            what: "start the update watchdog".into(),
            source: e,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_arguments_round_trip() {
        let p = WatchdogParams {
            dir: "/home/u/.local/lib/gander".into(),
            pid: Some(42),
            version: "0.2.0".into(),
            args: vec!["--open".into(), "--data-dir".into(), "/x y".into()],
            timeout: START_TIMEOUT,
        };
        assert_eq!(WatchdogParams::parse(&p.to_args()).unwrap(), p);
        assert!(WatchdogParams::parse(&["--dir".into()]).is_err());
        assert!(WatchdogParams::parse(&[]).is_err());
    }

    #[test]
    fn the_marker_reads_only_the_per_user_kind() {
        let dir = std::env::temp_dir().join(format!("gander-marker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_marker(&dir).is_none());
        std::fs::write(
            dir.join(INSTALL_JSON),
            r#"{"kind":"linux-user","version":"0.1.1"}"#,
        )
        .unwrap();
        assert_eq!(read_marker(&dir).unwrap().version, "0.1.1");
        std::fs::write(
            dir.join(INSTALL_JSON),
            r#"{"kind":"system","version":"0.1.1"}"#,
        )
        .unwrap();
        assert!(read_marker(&dir).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dead_process_is_not_alive() {
        let mut c = Command::new("true").spawn().unwrap();
        let pid = c.id();
        c.wait().unwrap();
        assert!(!alive(pid));
        assert!(alive(std::process::id()));
    }
}
