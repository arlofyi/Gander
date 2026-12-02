// SPDX-License-Identifier: Apache-2.0
//! Stream launch on Linux (ADR-0009 #6, #10). Same entry points as the Windows module; what
//! differs:
//!
//! - **Launch.** The handler is the policy-checked `.desktop` entry
//!   ([`crate::assoc::LinuxAssociations`]), re-read and re-checked here (it must still be the
//!   entry the policy saw: same `Exec`). Its `Exec` is expanded without a shell
//!   ([`crate::assoc::expand_exec`]: the file is one argument) or, for a catalogue `{exe} ...
//!   {file}` template, the template's arguments follow the entry's program. The file itself is
//!   checked again ([`crate::assoc::refused_file`]: no ELF, no `#!`, no execute bit, no refused
//!   extension). The process starts in a new session (`setsid`), stdin/stdout/stderr on
//!   `/dev/null`, working directory `$HOME`, and is reaped by a thread.
//! - **Discovery.** Wayland does not let one client see another's windows. After a short settle
//!   (the app needs a moment to show its window), the portal dialog opens on the computer
//!   ([`crate::portal::PortalSession::open`]) and the person there picks the window. The answer
//!   is [`DiscoveryOutcome::Found`] (never `Pick`: the dialog is the pick), or
//!   [`DiscoveryOutcome::TimedOut`] when the dialog was cancelled or not answered. The window's
//!   handle is a [`crate::portal::registry`] key; the registry entry carries the started
//!   process id for audio and the close policy.
//! - **Fit and restore.** A Wayland client cannot move or resize another client's window:
//!   [`fit_to_phone`] reports the stream size as it is and changes nothing; [`restore`] does
//!   nothing.
//! - **Close.** [`close_window`] sends `SIGTERM` to the process group Gander started, only when
//!   the window is [`WindowTarget::launched_by_us`] (the started process is still running, so the
//!   window is not an instance the owner had open before: single-instance apps hand the file to a
//!   running instance and exit at once). Unlike `WM_CLOSE`, most applications do not ask to save
//!   on `SIGTERM`; the phone's "close the app" should say so.

use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gander_core::config::{AppCatalogue, CloseOnEnd, LaunchSpec};
use gander_core::launch::discovery::{Candidate, DiscoveryTiming, Hwnd, Rect, WindowInfo};
use gander_core::launch::fit::{FitError, Size};
use gander_core::launch::plan::{Authorisation, PlanError};
use gander_core::policy::{IsolatedBrowserLaunch, PolicyDecision, entry_matches, rules};
use gander_core::protocol::files::StreamDecision;
use gander_core::protocol::stream::Viewport;

use crate::assoc::{ExecCommand, LinuxAssociations, refused_file};
use crate::portal::{OpenOptions, PortalError, PortalSession, registry};

/// One launch request.
#[derive(Debug, Clone, Copy)]
pub struct LaunchRequest<'a> {
    /// The policy decision for this file and device.
    pub decision: &'a PolicyDecision,
    /// The catalogue the decision was made with.
    pub catalogue: &'a AppCatalogue,
    /// The resolved absolute path of the file.
    pub file: &'a Path,
    /// Policy alone, or with the owner's "Allow once".
    pub authorisation: Authorisation,
    /// Unused on Linux (browsers are refused, module documentation of `assoc`).
    pub browser_profile_dir: Option<&'a Path>,
    /// Unused on Linux (a window cannot be resized from outside).
    pub viewport: Option<Viewport>,
    /// Overrides the catalogue timing (tests); `timeout` also bounds the portal dialog.
    pub timing: Option<DiscoveryTiming>,
    /// Linux: where the portal restore token is kept (owner-only file in the host's data
    /// directory). `None`: no token is read or written.
    pub token_file: Option<&'a Path>,
}

/// What [`fit_to_phone`] reports (Linux: the size as it is).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitResult {
    /// The dpi assumed (96: the portal reports logical pixels).
    pub dpi: u32,
    /// The window's size (the stream size, logical pixels).
    pub client: Size,
    /// The stream rectangle (origin 0, 0).
    pub outer: Rect,
}

/// The window a stream session captures.
#[derive(Debug, Clone)]
pub struct WindowTarget {
    /// The registry key ([`crate::portal::registry`]).
    pub hwnd: Hwnd,
    /// The process Gander started (0: none).
    pub pid: u32,
    /// Title (the file name; Wayland does not share window titles).
    pub title: String,
    /// Always empty on Linux.
    pub class: String,
    /// Always empty on Linux.
    pub owned: Vec<WindowInfo>,
    /// The started process was still running when the window was shared.
    pub launched_by_us: bool,
    /// The last fit, if any.
    pub fit: Option<FitResult>,
    alive: Arc<AtomicBool>,
}

impl PartialEq for WindowTarget {
    fn eq(&self, other: &Self) -> bool {
        self.hwnd == other.hwnd && self.pid == other.pid
    }
}

impl WindowTarget {
    /// The started process is still running.
    pub fn process_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }
}

/// The answer of [`launch_and_discover`].
#[derive(Debug, Clone, PartialEq)]
pub enum DiscoveryOutcome {
    /// The owner shared a window.
    Found(WindowTarget),
    /// Never on Linux (the portal dialog is the pick).
    Pick(Vec<Candidate>),
    /// The dialog was cancelled or not answered (`app_unavailable`).
    TimedOut,
}

/// A launch and its outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    /// What discovery found.
    pub outcome: DiscoveryOutcome,
    /// The process started.
    pub pid: u32,
    /// Always `None` on Linux.
    pub browser: Option<IsolatedBrowserLaunch>,
    /// The catalogue's `close_on_end`.
    pub close_on_end: CloseOnEnd,
    /// Always `None` on Linux.
    pub fit_error: Option<String>,
}

/// Why nothing was launched.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LaunchError {
    /// The policy or the plan refused.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// The process could not be started.
    #[error("the app could not be started: {0}")]
    Spawn(std::io::Error),
    /// Not on Linux.
    #[error("the app needs administrator rights")]
    NeedsElevation,
    /// Not on Linux.
    #[error("the packaged app could not be activated (0x{0:08X})")]
    Activation(i32),
    /// A Linux check refused the file or the handler.
    #[error("refused: {0}")]
    Refused(String),
    /// The desktop portal failed (not a cancel or timeout, which are `TimedOut`).
    #[error(transparent)]
    Portal(PortalError),
}

/// Why a window operation failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WindowError {
    /// The window's session is closed or its handle unknown.
    #[error("the window is gone")]
    Gone,
    /// Not reported on Linux.
    #[error("the app is not responding")]
    NotResponding,
    /// No fit plan.
    #[error(transparent)]
    Fit(FitError),
    /// A call failed.
    #[error("window call failed: {0}")]
    Os(std::io::Error),
}

/// How [`close_window`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseOutcome {
    /// The process group is gone.
    Closed,
    /// Still running after the wait (or not ours to close).
    LeftOpen {
        /// Always false on Linux (dialogs are not visible to Gander).
        dialog: bool,
    },
}

/// The decision checks of `plan_launch` (the core planner builds Windows command lines only).
fn check_decision(req: &LaunchRequest<'_>) -> Result<(), LaunchError> {
    let decision = req.decision;
    match (decision.outcome, req.authorisation) {
        (StreamDecision::Allowed, _) | (StreamDecision::Ask, Authorisation::OwnerApprovedOnce) => {}
        (StreamDecision::Ask, Authorisation::Policy) => {
            return Err(PlanError::NeedsOwnerApproval.into());
        }
        (StreamDecision::Refused, _) => return Err(PlanError::Refused(decision.reason).into()),
    }
    let name = req
        .file
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(PlanError::DecisionMismatch)?;
    if decision.extension.is_none() || rules::final_extension(name) != decision.extension {
        return Err(PlanError::DecisionMismatch.into());
    }
    if decision.browser.is_some() {
        return Err(LaunchError::Refused(
            "browsers have no isolated launch on Linux".into(),
        ));
    }
    Ok(())
}

/// Plans the command (module documentation). No process is started.
pub fn plan_command(
    req: &LaunchRequest<'_>,
    resolver: &LinuxAssociations,
) -> Result<(ExecCommand, CloseOnEnd, bool), LaunchError> {
    check_decision(req)?;
    if let Some(why) = refused_file(req.file) {
        return Err(LaunchError::Refused(format!("file kind {why:?}")));
    }
    let handler = req.decision.handler.as_ref().ok_or(PlanError::NoHandler)?;
    let entry = match &req.decision.app {
        Some(app) => {
            let e = req
                .catalogue
                .apps
                .iter()
                .find(|e| e.id == app.id)
                .ok_or(PlanError::EntryMismatch)?;
            if !entry_matches(e, handler) {
                return Err(PlanError::EntryMismatch.into());
            }
            Some(e)
        }
        None => None,
    };
    // Re-read the desktop entry: it must still be acceptable and unchanged since the decision.
    let current = resolver
        .handler_at(&handler.exe)
        .map_err(LaunchError::Refused)?;
    if current.entry.exec != handler.command {
        return Err(LaunchError::Refused(
            "the handler changed since the policy decision".into(),
        ));
    }
    let exec = current.entry.exec.as_deref().ok_or(PlanError::NoHandler)?;
    let dirs = resolver
        .dirs
        .clone()
        .unwrap_or_else(crate::assoc::XdgDirs::from_env);
    let resolve = |p: &str| crate::assoc::resolve_program(p, dirs.user_bin.as_deref());
    let mut cmd = crate::assoc::expand_exec(exec, req.file, &resolve)
        .map_err(|e| LaunchError::Refused(e.to_string()))?;
    if let Some(LaunchSpec::Template(t)) = entry.map(|e| &e.launch) {
        cmd.args = template_args(t, &cmd.program, req.file)?;
    }
    let slow = entry.is_some_and(|e| e.slow_start);
    Ok((
        cmd,
        entry.map_or(CloseOnEnd::default(), |e| e.close_on_end),
        slow,
    ))
}

/// The arguments of a catalogue template `{exe} ... {file} ...`: split on whitespace with `"`
/// grouping, `{file}` and `{exe}` substituted in place, nothing else allowed in braces.
pub fn template_args(
    template: &str,
    program: &Path,
    file: &Path,
) -> Result<Vec<String>, LaunchError> {
    let bad = |m: &str| {
        LaunchError::Plan(PlanError::Command(match m {
            "program" => gander_core::launch::command::CommandError::TemplateProgram,
            "file" => gander_core::launch::command::CommandError::TemplateNoFile,
            "empty" => gander_core::launch::command::CommandError::TemplateEmpty,
            "unsafe" => gander_core::launch::command::CommandError::UnsafeFile,
            _ => gander_core::launch::command::CommandError::TemplatePlaceholder,
        }))
    };
    let file = file.to_str().ok_or_else(|| bad("unsafe"))?;
    let program = program.to_str().ok_or_else(|| bad("unsafe"))?;
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let (mut in_q, mut in_t) = (false, false);
    for c in template.chars() {
        match c {
            '"' => {
                in_q = !in_q;
                in_t = true;
            }
            c if c.is_whitespace() && !in_q => {
                if in_t {
                    tokens.push(std::mem::take(&mut cur));
                    in_t = false;
                }
            }
            c => {
                cur.push(c);
                in_t = true;
            }
        }
    }
    if in_t {
        tokens.push(cur);
    }
    let (first, rest) = tokens.split_first().ok_or_else(|| bad("empty"))?;
    if first != "{exe}" {
        return Err(bad("program"));
    }
    let mut saw = false;
    let mut out = Vec::new();
    for t in rest {
        let mut s = String::new();
        let mut tail = t.as_str();
        while let Some(i) = tail.find('{') {
            s.push_str(&tail[..i]);
            let at = &tail[i..];
            if let Some(after) = at.strip_prefix("{file}") {
                s.push_str(file);
                saw = true;
                tail = after;
            } else if let Some(after) = at.strip_prefix("{exe}") {
                s.push_str(program);
                tail = after;
            } else {
                return Err(bad("placeholder"));
            }
        }
        s.push_str(tail);
        out.push(s);
    }
    if !saw {
        return Err(bad("file"));
    }
    Ok(out)
}

/// A started process and its liveness.
#[derive(Debug, Clone)]
pub struct Spawned {
    /// Process id (also its process group and session id).
    pub pid: u32,
    /// Cleared when the process exits.
    pub alive: Arc<AtomicBool>,
}

/// Starts `cmd` detached (module documentation).
pub fn spawn(cmd: &ExecCommand) -> Result<Spawned, LaunchError> {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args)
        .envs(cmd.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .current_dir(std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from));
    // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
    unsafe {
        c.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = c.spawn().map_err(LaunchError::Spawn)?;
    let pid = child.id();
    let alive = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&alive);
    std::thread::Builder::new()
        .name("gander-launch-reap".into())
        .spawn(move || {
            let _ = child.wait();
            flag.store(false, Ordering::Release);
        })
        .map_err(LaunchError::Spawn)?;
    Ok(Spawned { pid, alive })
}

/// Reads a stored restore token (ignored when unreadable or implausible).
pub fn read_token(path: &Path) -> Option<String> {
    let t = std::fs::read_to_string(path).ok()?;
    let t = t.trim();
    (!t.is_empty() && t.len() <= 256 && t.chars().all(|c| c.is_ascii_graphic()))
        .then(|| t.to_owned())
}

/// Stores a restore token: owner-only (0600), temp file then rename.
pub fn write_token(path: &Path, token: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)?;
    f.write_all(token.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

/// Plans, launches, then opens the portal dialog (module documentation). Blocks until the
/// dialog is answered or the discovery timeout passes.
pub fn launch_and_discover(req: &LaunchRequest<'_>) -> Result<Launched, LaunchError> {
    let resolver = LinuxAssociations::default();
    let (cmd, close_on_end, slow) = plan_command(req, &resolver)?;
    let timing = req
        .timing
        .unwrap_or_else(|| DiscoveryTiming::for_entry(slow));
    let spawned = spawn(&cmd)?;
    // Let the app show its window before the picker lists the windows.
    let settle = if slow {
        Duration::from_secs(3)
    } else {
        Duration::from_millis(1200)
    };
    let until = Instant::now() + settle.min(timing.timeout);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    let restore_token = req.token_file.and_then(read_token);
    // The dialog waits for a person: at least a minute, more for a slow app.
    let opts = OpenOptions {
        timeout: timing.timeout.max(Duration::from_secs(60)),
        restore_token,
        ..OpenOptions::default()
    };
    let title = req
        .file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let outcome = match PortalSession::open(&opts) {
        Ok(session) => {
            if let (Some(path), Some(tok)) = (req.token_file, session.restore_token())
                && let Err(e) = write_token(path, tok)
            {
                tracing::warn!(error = %e, "portal restore token not stored");
            }
            let size = session.stream_size();
            let w = registry::register(session, spawned.pid, title.clone());
            DiscoveryOutcome::Found(WindowTarget {
                hwnd: w.id,
                pid: spawned.pid,
                title,
                class: String::new(),
                owned: Vec::new(),
                launched_by_us: spawned.alive.load(Ordering::Acquire),
                fit: Some(fit_of(size)),
                alive: spawned.alive,
            })
        }
        Err(PortalError::Cancelled | PortalError::TimedOut) => DiscoveryOutcome::TimedOut,
        Err(e) => return Err(LaunchError::Portal(e)),
    };
    Ok(Launched {
        outcome,
        pid: spawned.pid,
        browser: None,
        close_on_end,
        fit_error: None,
    })
}

fn fit_of((w, h): (u32, u32)) -> FitResult {
    FitResult {
        dpi: 96,
        client: Size {
            width: w,
            height: h,
        },
        outer: Rect {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        },
    }
}

/// Never on Linux (there are no candidates).
pub fn target_from_candidate(
    _c: &Candidate,
    _launched_by_us: bool,
) -> Result<WindowTarget, WindowError> {
    Err(WindowError::Gone)
}

/// Linux cannot resize another client's window: reports the current stream size.
pub fn fit_to_phone(
    target: &mut WindowTarget,
    _viewport: Viewport,
    _dpi: Option<u32>,
) -> Result<FitResult, WindowError> {
    let w = registry::get(target.hwnd).ok_or(WindowError::Gone)?;
    let fit = fit_of(w.session.stream_size());
    target.fit = Some(fit);
    Ok(fit)
}

/// Nothing to restore on Linux (nothing was moved).
pub fn restore(target: &mut WindowTarget) -> Result<(), WindowError> {
    registry::get(target.hwnd)
        .map(|_| ())
        .ok_or(WindowError::Gone)
}

/// No owned windows are visible on Linux.
pub fn secondary_windows(_target: &WindowTarget) -> Vec<WindowInfo> {
    Vec::new()
}

/// True when the window is ours (module documentation): Gander cannot see other windows of the
/// process, so "only window" means "the process Gander started for this file".
pub fn is_only_window(target: &WindowTarget) -> bool {
    target.launched_by_us && target.process_alive()
}

/// Ends the portal session; when `target` is ours, sends `SIGTERM` to its process group and
/// waits up to `wait` (module documentation).
pub fn close_window(target: &WindowTarget, wait: Duration) -> Result<CloseOutcome, WindowError> {
    let _ = registry::remove(target.hwnd);
    if !(target.launched_by_us && target.process_alive()) || target.pid == 0 {
        return Ok(CloseOutcome::LeftOpen { dialog: false });
    }
    let pgid = i32::try_from(target.pid).map_err(|_| WindowError::Gone)?;
    // SAFETY: plain syscall; a negative pid addresses the process group the launch created
    // with `setsid` (its id equals the started process id).
    if unsafe { libc::kill(-pgid, libc::SIGTERM) } != 0 {
        return Err(WindowError::Os(std::io::Error::last_os_error()));
    }
    let end = Instant::now() + wait;
    while Instant::now() < end {
        if !target.process_alive() {
            return Ok(CloseOutcome::Closed);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(CloseOutcome::LeftOpen { dialog: false })
}

/// `(pid, parent pid)` of every process (from `/proc/<pid>/stat`).
pub fn process_parents() -> Vec<(u32, u32)> {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            // `pid (comm) state ppid ...`: comm may contain spaces and parentheses.
            let after = &stat[stat.rfind(')')? + 1..];
            let ppid = after.split_whitespace().nth(1)?.parse().ok()?;
            Some((pid, ppid))
        })
        .collect()
}

/// No window list on Wayland.
pub fn snapshot() -> Vec<WindowInfo> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_keep_the_file_one_argument() {
        let a = template_args(
            "{exe} --new-window \"--title=a b\" --open={file}",
            Path::new("/usr/bin/app"),
            Path::new("/s/x y.pdf"),
        )
        .unwrap();
        assert_eq!(a, vec!["--new-window", "--title=a b", "--open=/s/x y.pdf"]);
        for bad in ["app {file}", "{exe}", "{exe} {nope} {file}", ""] {
            assert!(
                template_args(bad, Path::new("/usr/bin/app"), Path::new("/s/x.pdf")).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn process_parents_sees_this_process() {
        let me = std::process::id();
        let pairs = process_parents();
        assert!(pairs.iter().any(|&(p, _)| p == me));
    }

    #[test]
    fn spawn_is_detached_and_reaped() {
        let s = spawn(&ExecCommand {
            program: PathBuf::from("/bin/sleep"),
            args: vec!["0.2".into()],
            env: vec![],
        })
        .unwrap();
        // A new session: its session id is its own pid.
        // SAFETY: plain query.
        let sid = unsafe { libc::getsid(s.pid as i32) };
        assert_eq!(sid, s.pid as i32);
        let end = Instant::now() + Duration::from_secs(3);
        while s.alive.load(Ordering::Acquire) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!s.alive.load(Ordering::Acquire), "reaped");
    }

    #[test]
    fn tokens_are_owner_only_and_validated() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("gander-tok-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("portal-restore-token");
        write_token(&p, "abc-123").unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(read_token(&p).as_deref(), Some("abc-123"));
        write_token(&p, "bad token\n").unwrap();
        assert_eq!(read_token(&p), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
