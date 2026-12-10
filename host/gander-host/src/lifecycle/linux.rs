// SPDX-License-Identifier: Apache-2.0
//! The Linux [`WindowPlatform`] (ADR-0009 #6, #7, #10): the launch through the freedesktop
//! association and one xdg-desktop-portal RemoteDesktop + ScreenCast session in which the owner
//! picks the window in the GNOME dialog on the computer (`gander_win::launch`), input through the
//! same portal session (`gander_stream::input`), keep-awake through logind
//! (`gander_win::session::power::KeepAwake`).
//!
//! Differences from Windows:
//!
//! - `launch` blocks while the GNOME share dialog is open (up to about a minute); the phone waits
//!   for "approval on the computer" meanwhile. A cancelled or unanswered dialog is
//!   `app_unavailable`. The portal restore token is kept in `<data>/portal-restore-token`.
//! - There is never a pick list: the portal dialog is the pick.
//! - Browsers are refused for now (the browser detection is Windows only), so there is no
//!   isolated browser profile.
//! - Ending the session closes the portal session (`gander_win::portal::registry::remove`), with
//!   or without closing the app.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gander_core::clipboard::ClipboardService;
use gander_core::protocol::stream::Viewport;
use gander_stream::Session;
use gander_stream::input::ClipboardLink;
use gander_win::input::{InputOptions, InputTarget, LockProbe};
use gander_win::launch::{
    CloseOutcome, DiscoveryOutcome, LaunchRequest, WindowTarget, close_window, is_only_window,
    launch_and_discover, restore,
};

use super::{
    Awake, FinishReport, FoundWindow, LaunchJob, LaunchOutcome, LaunchResult, PickCandidate,
    WindowPlatform,
};

/// How long a polite close may take before the app counts as "left open".
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The file the portal restore token is kept in, under the data directory.
pub const RESTORE_TOKEN_FILE: &str = "portal-restore-token";

/// The production platform on Linux.
#[derive(Clone)]
pub struct LinuxPlatform {
    /// The data directory (`$XDG_DATA_HOME/gander`): the portal restore token lives here.
    pub data_dir: PathBuf,
    /// The lock check for input (fail closed).
    pub lock_probe: LockProbe,
    /// Test hosts only: the one executable a launch may start. Any other handler is refused
    /// before anything runs.
    pub only_exe: Option<PathBuf>,
    /// The clipboard text bridge (WP-56) through the portal session.
    pub clipboard: Option<ClipboardService>,
}

impl std::fmt::Debug for LinuxPlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinuxPlatform")
            .field("only_exe", &self.only_exe)
            .finish_non_exhaustive()
    }
}

fn found(target: WindowTarget) -> FoundWindow {
    FoundWindow {
        hwnd: target.hwnd,
        pid: target.pid,
        title: target.title.clone(),
        launched_by_us: target.launched_by_us,
        size: target.fit.map(|f| (f.client.width, f.client.height, f.dpi)),
        native: Some(Arc::new(Mutex::new(target))),
    }
}

fn native(window: &FoundWindow) -> Option<&Mutex<WindowTarget>> {
    window
        .native
        .as_ref()?
        .downcast_ref::<Mutex<WindowTarget>>()
}

impl WindowPlatform for LinuxPlatform {
    fn launch(&self, job: &LaunchJob) -> Result<LaunchResult, String> {
        if let Some(only) = &self.only_exe {
            let ok = job
                .decision
                .handler
                .as_ref()
                .is_some_and(|h| h.exe == *only);
            if !ok {
                return Err("this test host launches only its test application".to_owned());
            }
        }
        if job.decision.browser.is_some() {
            return Err("browsers are not streamed on Linux yet".to_owned());
        }
        let token_file = self.data_dir.join(RESTORE_TOKEN_FILE);
        let launched = launch_and_discover(&LaunchRequest {
            decision: &job.decision,
            catalogue: &job.catalogue,
            file: &job.file,
            authorisation: job.authorisation,
            browser_profile_dir: None,
            viewport: Some(job.viewport),
            timing: None,
            token_file: Some(&token_file),
        })
        .map_err(|e| e.to_string())?;
        if let Some(e) = &launched.fit_error {
            tracing::warn!(error = %e, "fit to phone failed; streaming the window as it is");
        }
        let outcome = match launched.outcome {
            DiscoveryOutcome::Found(t) => LaunchOutcome::Found(found(t)),
            // The portal dialog is the pick; a list never comes back on Linux.
            DiscoveryOutcome::Pick(_) | DiscoveryOutcome::TimedOut => LaunchOutcome::TimedOut,
        };
        Ok(LaunchResult {
            outcome,
            pid: launched.pid,
            close_on_end: launched.close_on_end,
        })
    }

    fn pick(
        &self,
        _launched_pid: u32,
        _candidate: &PickCandidate,
        _viewport: Viewport,
    ) -> Result<FoundWindow, String> {
        Err("no pick on Linux: the window is chosen in the share dialog on the computer".to_owned())
    }

    fn attach_input(
        &self,
        session: &Session,
        window: &FoundWindow,
        front_on_connect: bool,
    ) -> Option<Box<dyn Send>> {
        match gander_stream::input::attach_with_clipboard(
            session,
            InputTarget::new(window.hwnd, window.pid),
            Arc::clone(&self.lock_probe),
            InputOptions::default(),
            self.clipboard.clone().map(ClipboardLink::new),
            front_on_connect,
        ) {
            Ok(link) => Some(Box::new(link)),
            Err(e) => {
                tracing::warn!(error = %e, "input could not be attached; the stream is view-only");
                None
            }
        }
    }

    fn is_only_window(&self, window: &FoundWindow) -> bool {
        native(window).is_some_and(|t| is_only_window(&t.lock().unwrap_or_else(|e| e.into_inner())))
    }

    fn finish(&self, window: &FoundWindow, close: bool) -> FinishReport {
        let report = native(window).map_or_else(FinishReport::default, |t| {
            let mut t = t.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = restore(&mut t) {
                tracing::debug!(error = %e, "window placement not restored");
            }
            if !close {
                return FinishReport::default();
            }
            match close_window(&t, CLOSE_WAIT) {
                Ok(CloseOutcome::Closed) => FinishReport {
                    closed: true,
                    left_open_dialog: false,
                },
                Ok(CloseOutcome::LeftOpen { dialog }) => FinishReport {
                    closed: false,
                    left_open_dialog: dialog,
                },
                Err(e) => {
                    tracing::debug!(error = %e, "close on end skipped");
                    FinishReport::default()
                }
            }
        });
        // The portal session ends with the stream either way (GNOME's sharing indicator goes).
        if let Some(shared) = gander_win::portal::registry::remove(window.hwnd) {
            shared.session.close();
        }
        report
    }
}

/// Keep-awake through a logind `idle:sleep` inhibitor while a session streams.
#[derive(Debug, Default)]
pub struct SystemAwake;

impl Awake for SystemAwake {
    fn hold(&self) -> Option<Box<dyn Send>> {
        match gander_win::session::power::KeepAwake::start() {
            Ok(g) => Some(Box::new(g)),
            Err(e) => {
                tracing::warn!(error = %e, "keep-awake unavailable");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gander_core::config::{AppCatalogue, AppEntry, CloseOnEnd, LaunchSpec, WindowMatch};
    use gander_core::launch::plan::Authorisation;
    use gander_core::policy::{
        HandlerInfo, PolicyEnvironment, PolicyInput, Signature, StaticAssociations, StreamPolicy,
    };
    use gander_core::protocol::AppId;
    use gander_core::protocol::files::StreamDecision;

    use super::*;

    fn job(exe: &Path) -> LaunchJob {
        let catalogue = AppCatalogue {
            apps: vec![AppEntry {
                id: AppId::from("viewer".to_owned()),
                name: "Viewer".into(),
                exe: exe.to_path_buf(),
                publisher: None,
                extensions: vec!["gtw".into()],
                approved_by_owner: Some(time::OffsetDateTime::UNIX_EPOCH),
                launch: LaunchSpec::Template("{exe} {file}".into()),
                window_match: WindowMatch::NewWindowOfProcess,
                close_on_end: CloseOnEnd::IfLaunchedByUs,
                slow_start: false,
                package_family_name: None,
            }],
            ..AppCatalogue::default()
        };
        let assoc =
            StaticAssociations::new().with("gtw", HandlerInfo::new(exe, Signature::Unsigned));
        let env = PolicyEnvironment::default();
        let decision = StreamPolicy::new(&catalogue, &assoc, &env).evaluate(&PolicyInput {
            file_name: "a.gtw",
            stream_permitted: true,
            share_default: StreamDecision::Ask,
            requested_app: None,
        });
        assert_eq!(decision.outcome, StreamDecision::Allowed, "{decision:?}");
        LaunchJob {
            decision,
            catalogue: Arc::new(catalogue),
            file: std::env::temp_dir().join("a.gtw"),
            authorisation: Authorisation::Policy,
            viewport: Viewport {
                width: 1080,
                height: 2280,
                dpr: 2.625,
            },
        }
    }

    fn platform(only: Option<PathBuf>) -> LinuxPlatform {
        LinuxPlatform {
            data_dir: std::env::temp_dir(),
            lock_probe: Arc::new(|| true),
            only_exe: only,
            clipboard: None,
        }
    }

    #[test]
    fn the_test_host_guard_refuses_any_other_executable_before_anything_runs() {
        let p = platform(Some(PathBuf::from("/usr/bin/true")));
        let e = p
            .launch(&job(Path::new("/usr/bin/false")))
            .expect_err("refused");
        assert!(e.contains("only its test application"), "{e}");
    }

    #[test]
    fn there_is_no_pick_list_and_an_unknown_window_ends_quietly() {
        let p = platform(None);
        let candidate = PickCandidate {
            title: "x".into(),
            native: Arc::new(()),
        };
        let viewport = Viewport {
            width: 1,
            height: 1,
            dpr: 1.0,
        };
        assert!(p.pick(1, &candidate, viewport).is_err());
        let window = FoundWindow {
            hwnd: u64::MAX,
            pid: 0,
            title: String::new(),
            launched_by_us: false,
            size: None,
            native: None,
        };
        let report = p.finish(&window, true);
        assert!(!report.closed && !report.left_open_dialog);
        assert!(!p.is_only_window(&window));
    }
}
