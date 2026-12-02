// SPDX-License-Identifier: Apache-2.0
//! Linux backend of [`super`]: GNOME ScreenSaver and logind over D-Bus (ADR-0009 #5).
//!
//! Measured on Ubuntu 26.04 / GNOME Shell 50 (`docs/specs/2026-12-02-linux-session-net-findings.md`):
//! `org.gnome.ScreenSaver.GetActive` and logind `LockedHint` both turn true when the screen
//! locks; a process started outside a logind session (a systemd user unit, an IDE terminal)
//! has no `$XDG_SESSION_ID` and `/org/freedesktop/login1/session/self` does not exist for it,
//! while `/org/freedesktop/login1/session/auto` resolves to the user's display session.
//!
//! Differences from Windows, both stricter: a LOCK notification overrides the query at once, an
//! UNLOCK notification only triggers a re-query (two sources can disagree for a moment, and the
//! session stays locked until the query agrees); and the state is the combination of every
//! source that answered, locked if any says locked.

pub(crate) mod bus;

use std::collections::HashMap;
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use futures_util::StreamExt as _;
use zbus::message::Type as MessageType;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection as Bus, MatchRule, MessageStream};

use super::{Connection, LockState, SessionState};
use bus::Bus as BusKind;

/// How often the watcher re-queries to catch a missed signal (as on Windows).
const RECONCILE_INTERVAL: Duration = Duration::from_secs(15);

const SCREENSAVER_DEST: &str = "org.gnome.ScreenSaver";
const SCREENSAVER_PATH: &str = "/org/gnome/ScreenSaver";
const SCREENSAVER_IFACE: &str = "org.gnome.ScreenSaver";
const LOGIND_DEST: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";
/// The user's display session when the caller is not inside a session.
const LOGIND_SESSION_AUTO: &str = "/org/freedesktop/login1/session/auto";

/// What each source said; `None` where a source did not answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sources {
    /// `org.gnome.ScreenSaver.GetActive`.
    pub screensaver_active: Option<bool>,
    /// logind `Session.LockedHint`.
    pub locked_hint: Option<bool>,
    /// logind `Session.Active` (foreground on its seat).
    pub active: Option<bool>,
    /// logind `Session.Id`.
    pub id: Option<String>,
}

impl Sources {
    /// Whether any source answered at all.
    fn any(&self) -> bool {
        self.screensaver_active.is_some() || self.locked_hint.is_some() || self.active.is_some()
    }
}

/// Combines the sources, failing closed: locked if any lock source says locked, unlocked only
/// if at least one answered and none said locked, unknown otherwise. Without logind's `Active`
/// the connection is unknown (`Other(-1)`), which also counts as locked.
pub(crate) fn combine(s: &Sources) -> SessionState {
    let lock_sources = [s.screensaver_active, s.locked_hint];
    let lock = if lock_sources.contains(&Some(true)) {
        LockState::Locked
    } else if lock_sources.contains(&Some(false)) {
        LockState::Unlocked
    } else {
        LockState::Unknown
    };
    let connection = match s.active {
        Some(true) => Connection::Active,
        Some(false) => Connection::Disconnected,
        None => Connection::Other(-1),
    };
    SessionState {
        session_id: s.id.as_deref().and_then(|i| i.parse().ok()).unwrap_or(0),
        lock,
        connection,
    }
}

/// The object path of the caller's logind session: `$XDG_SESSION_ID`, else the session of this
/// process, else the user's display session (`session/auto`), always as the canonical path
/// (signals are emitted there, not on the alias).
async fn session_path(system: &Bus) -> zbus::Result<OwnedObjectPath> {
    let get_session = |id: String| async move {
        let reply = system
            .call_method(
                Some(LOGIND_DEST),
                LOGIND_PATH,
                Some(LOGIND_MANAGER),
                "GetSession",
                &(id.as_str(),),
            )
            .await?;
        reply.body().deserialize::<OwnedObjectPath>()
    };
    if let Some(id) = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|i| !i.is_empty())
        && let Ok(p) = get_session(id).await
    {
        return Ok(p);
    }
    let by_pid = system
        .call_method(
            Some(LOGIND_DEST),
            LOGIND_PATH,
            Some(LOGIND_MANAGER),
            "GetSessionByPID",
            &(std::process::id(),),
        )
        .await;
    if let Ok(reply) = by_pid
        && let Ok(p) = reply.body().deserialize::<OwnedObjectPath>()
    {
        return Ok(p);
    }
    let id = bus::get_property(
        system,
        LOGIND_DEST,
        LOGIND_SESSION_AUTO,
        LOGIND_SESSION,
        "Id",
    )
    .await?;
    let id = String::try_from(id)?;
    get_session(id).await
}

async fn screensaver_active(session: &Bus) -> zbus::Result<bool> {
    let reply = session
        .call_method(
            Some(SCREENSAVER_DEST),
            SCREENSAVER_PATH,
            Some(SCREENSAVER_IFACE),
            "GetActive",
            &(),
        )
        .await?;
    reply.body().deserialize::<bool>()
}

/// Reads every source over the given connections.
async fn read_sources(session: Option<&Bus>, system: Option<&Bus>) -> Sources {
    let mut s = Sources::default();
    if let Some(c) = session {
        s.screensaver_active = screensaver_active(c).await.ok();
    }
    if let Some(c) = system
        && let Ok(path) = session_path(c).await
    {
        let path = path.as_str();
        s.locked_hint = bus::get_bool(c, LOGIND_DEST, path, LOGIND_SESSION, "LockedHint")
            .await
            .ok();
        s.active = bus::get_bool(c, LOGIND_DEST, path, LOGIND_SESSION, "Active")
            .await
            .ok();
        s.id = bus::get_property(c, LOGIND_DEST, path, LOGIND_SESSION, "Id")
            .await
            .ok()
            .and_then(|v| String::try_from(v).ok());
    }
    s
}

/// One authoritative read of the session this process belongs to (or the user's display
/// session). An error means no source answered at all.
///
/// Runs on a helper thread (see [`bus`]), so it may be called from any thread, including a tokio
/// worker.
pub fn query_session_state() -> io::Result<SessionState> {
    let sources = bus::run("session-state", || async {
        let session = bus::connect(BusKind::Session).await.ok();
        let system = bus::connect(BusKind::System).await.ok();
        Ok(read_sources(session.as_ref(), system.as_ref()).await)
    })?;
    if !sources.any() {
        return Err(io::Error::other(
            "neither GNOME ScreenSaver nor logind answered",
        ));
    }
    Ok(combine(&sources))
}

type QueryFn = Arc<dyn Fn() -> io::Result<SessionState> + Send + Sync>;
type ChangeCallback = Box<dyn Fn(SessionState) + Send + Sync>;

/// State shared between the watcher thread and the owner.
struct Ctx {
    query: QueryFn,
    current: Mutex<SessionState>,
    callback: ChangeCallback,
}

impl Ctx {
    fn current(&self) -> SessionState {
        *self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Re-reads the state after a signal (`event`: the lock state it announced, if any) or a
    /// tick, stores it and calls the callback when it changed. A lock event wins over the
    /// query; an unlock event does not (fail closed: the query has to agree).
    fn refresh(&self, event: Option<LockState>) {
        let before = self.current();
        let mut next = (self.query)().unwrap_or(before);
        if event == Some(LockState::Locked) {
            next.lock = LockState::Locked;
        }
        let changed = {
            let mut cur = self.current.lock().unwrap_or_else(|e| e.into_inner());
            let changed = *cur != next;
            *cur = next;
            changed
        };
        if changed {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.callback)(next);
            }));
        }
    }
}

/// Keeps the session state current and calls back on changes. Dropping it stops the thread.
pub struct SessionWatcher {
    ctx: Arc<Ctx>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for SessionWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionWatcher")
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl SessionWatcher {
    /// The current state; never blocks.
    pub fn state(&self) -> SessionState {
        self.ctx.current()
    }

    /// Re-queries now and updates the state (and calls the callback if it changed).
    pub fn refresh(&self) {
        self.ctx.refresh(None);
    }
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Starts watching the session lock state.
///
/// `on_change` is called on the watcher thread each time the state changes, with the new state.
/// The initial state is available at once from [`SessionWatcher::state`] and does not trigger the
/// callback. Fails when neither the session bus (GNOME ScreenSaver) nor the system bus (logind)
/// can be subscribed to; the caller then polls [`query_session_state`].
pub fn watch(
    on_change: impl Fn(SessionState) + Send + Sync + 'static,
) -> io::Result<SessionWatcher> {
    watch_with(Arc::new(query_session_state), Box::new(on_change), true)
}

/// The lock state a `PropertiesChanged` body announces through `LockedHint`, if it does.
pub(crate) fn lock_from_properties(changed: &HashMap<String, OwnedValue>) -> Option<LockState> {
    let v = changed.get("LockedHint")?;
    let locked = bool::try_from(v).ok()?;
    Some(if locked {
        LockState::Locked
    } else {
        LockState::Unlocked
    })
}

fn signal_rule(
    sender: &'static str,
    path: &str,
    interface: &'static str,
    member: &'static str,
) -> zbus::Result<MatchRule<'static>> {
    Ok(MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(sender)?
        .path(path.to_owned())?
        .interface(interface)?
        .member(member)?
        .build())
}

async fn next_or_pending(
    stream: &mut Option<MessageStream>,
) -> Option<zbus::Result<zbus::Message>> {
    match stream {
        Some(s) => s.next().await,
        None => std::future::pending().await,
    }
}

/// Subscribes to the ScreenSaver and logind signals; `None` where a source is missing.
async fn subscribe() -> (Option<MessageStream>, Option<MessageStream>) {
    let screensaver = async {
        let conn = bus::connect(BusKind::Session).await.ok()?;
        let rule = signal_rule(
            SCREENSAVER_DEST,
            SCREENSAVER_PATH,
            SCREENSAVER_IFACE,
            "ActiveChanged",
        )
        .ok()?;
        MessageStream::for_match_rule(rule, &conn, Some(32))
            .await
            .ok()
    }
    .await;
    let logind = async {
        let conn = bus::connect(BusKind::System).await.ok()?;
        let path = session_path(&conn).await.ok()?;
        let rule = signal_rule(
            LOGIND_DEST,
            path.as_str(),
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
        )
        .ok()?;
        MessageStream::for_match_rule(rule, &conn, Some(32))
            .await
            .ok()
    }
    .await;
    (screensaver, logind)
}

fn watcher_thread(
    ctx: Arc<Ctx>,
    ready: mpsc::Sender<io::Result<()>>,
    stop: tokio::sync::oneshot::Receiver<()>,
    subscribe_signals: bool,
) {
    let rt = match bus::runtime() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    rt.block_on(async move {
        let (mut screensaver, mut logind) = if subscribe_signals {
            subscribe().await
        } else {
            (None, None)
        };
        if subscribe_signals && screensaver.is_none() && logind.is_none() {
            let _ = ready.send(Err(io::Error::other(
                "cannot subscribe to GNOME ScreenSaver or logind session signals",
            )));
            return;
        }
        // Query AFTER subscribing, so no transition falls into the gap. A failed query leaves
        // the state unknown (locked) until the next tick.
        {
            let state = (ctx.query)().unwrap_or_else(|_| ctx.current());
            *ctx.current.lock().unwrap_or_else(|e| e.into_inner()) = state;
        }
        if ready.send(Ok(())).is_err() {
            return;
        }
        let mut stop = stop;
        let mut tick = tokio::time::interval(RECONCILE_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await; // the first tick is immediate; the state was just read
        loop {
            tokio::select! {
                _ = &mut stop => break,
                m = next_or_pending(&mut screensaver) => match m {
                    Some(Ok(msg)) => {
                        let active = msg.body().deserialize::<bool>().ok();
                        ctx.refresh(active.map(|a| {
                            if a { LockState::Locked } else { LockState::Unlocked }
                        }));
                    }
                    Some(Err(_)) => {}
                    None => screensaver = None,
                },
                m = next_or_pending(&mut logind) => match m {
                    Some(Ok(msg)) => {
                        let event = msg
                            .body()
                            .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
                            .ok()
                            .and_then(|(_, changed, _)| lock_from_properties(&changed));
                        ctx.refresh(event);
                    }
                    Some(Err(_)) => {}
                    None => logind = None,
                },
                _ = tick.tick() => ctx.refresh(None),
            }
        }
    });
}

fn watch_with(
    query: QueryFn,
    callback: ChangeCallback,
    subscribe_signals: bool,
) -> io::Result<SessionWatcher> {
    let ctx = Arc::new(Ctx {
        current: Mutex::new(SessionState::unknown(0)),
        query,
        callback,
    });
    let (tx, rx) = mpsc::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("gander-session-watch".to_owned())
        .spawn({
            let ctx = Arc::clone(&ctx);
            move || watcher_thread(ctx, tx, stop_rx, subscribe_signals)
        })?;
    match rx.recv() {
        Ok(Ok(())) => Ok(SessionWatcher {
            ctx,
            stop: Some(stop_tx),
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(io::Error::other(
                "session watcher thread ended during setup",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn sources(ss: Option<bool>, hint: Option<bool>, active: Option<bool>) -> Sources {
        Sources {
            screensaver_active: ss,
            locked_hint: hint,
            active,
            id: Some("2".into()),
        }
    }

    #[test]
    fn combine_fails_closed() {
        let open = combine(&sources(Some(false), Some(false), Some(true)));
        assert!(open.is_interactive(), "{open:?}");
        assert_eq!(open.session_id, 2);
        // One source answering unlocked is enough when the other is missing.
        assert!(combine(&sources(None, Some(false), Some(true))).is_interactive());
        assert!(combine(&sources(Some(false), None, Some(true))).is_interactive());
        for locked in [
            sources(Some(true), Some(false), Some(true)),
            sources(Some(false), Some(true), Some(true)),
            sources(None, None, Some(true)),
            sources(Some(false), Some(false), Some(false)),
            sources(Some(false), Some(false), None),
            Sources::default(),
        ] {
            let s = combine(&locked);
            assert!(s.is_locked(), "{locked:?} -> {s:?} must count as locked");
        }
        assert_eq!(
            combine(&sources(None, None, Some(true))).lock,
            LockState::Unknown
        );
        let mut odd = sources(Some(false), Some(false), Some(true));
        odd.id = Some("c1".into());
        assert_eq!(combine(&odd).session_id, 0, "non-numeric ids map to 0");
    }

    #[test]
    fn locked_hint_in_properties_changed() {
        let mut m = HashMap::new();
        assert_eq!(lock_from_properties(&m), None);
        m.insert("Active".to_owned(), OwnedValue::from(true));
        assert_eq!(lock_from_properties(&m), None);
        m.insert("LockedHint".to_owned(), OwnedValue::from(true));
        assert_eq!(lock_from_properties(&m), Some(LockState::Locked));
        m.insert("LockedHint".to_owned(), OwnedValue::from(false));
        assert_eq!(lock_from_properties(&m), Some(LockState::Unlocked));
    }

    fn state(lock: LockState) -> SessionState {
        SessionState {
            session_id: 2,
            lock,
            connection: Connection::Active,
        }
    }

    #[test]
    fn lock_event_wins_unlock_event_needs_the_query() {
        let fake = Arc::new(Mutex::new(state(LockState::Unlocked)));
        let calls = Arc::new(AtomicU32::new(0));
        let ctx = Ctx {
            query: {
                let fake = Arc::clone(&fake);
                Arc::new(move || Ok(*fake.lock().unwrap()))
            },
            current: Mutex::new(state(LockState::Unlocked)),
            callback: {
                let calls = Arc::clone(&calls);
                Box::new(move |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                })
            },
        };
        // The query still says unlocked (racing), the lock signal wins.
        ctx.refresh(Some(LockState::Locked));
        assert!(ctx.current().is_locked());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // An unlock signal while the query says locked keeps it locked.
        *fake.lock().unwrap() = state(LockState::Locked);
        ctx.refresh(Some(LockState::Unlocked));
        assert!(ctx.current().is_locked());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "no change, no callback");
        // Once the query agrees it unlocks.
        *fake.lock().unwrap() = state(LockState::Unlocked);
        ctx.refresh(Some(LockState::Unlocked));
        assert!(ctx.current().is_interactive());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn failed_query_keeps_the_state_but_takes_a_lock_event() {
        let ctx = Ctx {
            query: Arc::new(|| Err(io::Error::other("bus down"))),
            current: Mutex::new(state(LockState::Unlocked)),
            callback: Box::new(|_| {}),
        };
        ctx.refresh(None);
        assert!(ctx.current().is_interactive());
        ctx.refresh(Some(LockState::Locked));
        assert!(ctx.current().is_locked());
        ctx.refresh(Some(LockState::Unlocked));
        assert!(ctx.current().is_locked(), "an unlock needs a working query");
    }

    #[test]
    fn watcher_plumbing_with_a_fake_query() {
        let fake = Arc::new(Mutex::new(state(LockState::Unlocked)));
        let query: QueryFn = {
            let fake = Arc::clone(&fake);
            Arc::new(move || Ok(*fake.lock().unwrap()))
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let cb: ChangeCallback = {
            let seen = Arc::clone(&seen);
            Box::new(move |s| seen.lock().unwrap().push(s))
        };
        let w = watch_with(query, cb, false).expect("watcher");
        assert!(w.state().is_interactive());
        fake.lock().unwrap().lock = LockState::Locked;
        w.refresh();
        assert!(w.state().is_locked());
        assert_eq!(seen.lock().unwrap().len(), 1);
        drop(w);
    }

    /// Live: the real query on this desktop. Prints the answer for the findings file.
    /// `cargo test -p gander-win session::linux -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a GNOME desktop session and logind"]
    fn live_query_and_watcher() {
        let t0 = std::time::Instant::now();
        let s = query_session_state().expect("ScreenSaver or logind");
        eprintln!(
            "Linux session query: {s:?} locked={} in {:?}",
            s.is_locked(),
            t0.elapsed()
        );
        assert!(s.session_id > 0, "{s:?}");
        assert_ne!(s.lock, LockState::Unknown, "{s:?}");
        let w = watch(|s| eprintln!("session changed: {s:?}")).expect("watcher");
        assert_eq!(w.state().lock, s.lock);
        drop(w);
        drop(watch(|_| {}).expect("second watcher"));
    }
}
