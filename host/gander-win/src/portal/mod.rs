// SPDX-License-Identifier: Apache-2.0
//! The xdg-desktop-portal session Stream uses on Linux (ADR-0009 #6, #7, #9).
//!
//! On GNOME Wayland an ordinary application can neither list other applications' windows nor
//! capture or drive them; the only way is the portal's `RemoteDesktop` interface with a
//! `ScreenCast` source selected on the same session (measured on GNOME 50, 2026-12-02:
//! `org.gnome.Shell.Introspect.GetWindows` answers `AccessDenied`, Mutter's own ScreenCast and
//! RemoteDesktop objects are private). One [`PortalSession`] therefore carries all three parts
//! of a Stream session:
//!
//! - **capture**: the PipeWire node of the window the owner picked in the GNOME dialog, and
//!   [`PortalSession::open_pipewire_remote`] (a new PipeWire connection fd per call, so a capture
//!   child can be restarted);
//! - **input**: `NotifyPointerMotionAbsolute` (stream coordinates), `NotifyPointerButton`,
//!   `NotifyPointerAxis(Discrete)`, `NotifyKeyboardKeycode` / `NotifyKeyboardKeysym`;
//! - **clipboard**: the `Clipboard` interface (requested before `Start`), text only.
//!
//! # The dialog
//!
//! [`PortalSession::open`] calls `CreateSession`, `SelectDevices` (keyboard and pointer),
//! `ScreenCast.SelectSources` (one window, cursor embedded), optionally `RequestClipboard`, then
//! `Start`, which shows GNOME's dialog **on the computer**: someone there must choose the window
//! and allow remote control. Stream on Linux is attended by construction. The call blocks until
//! the dialog is answered or [`OpenOptions::timeout`] passes (the request is then closed, which
//! dismisses the dialog). It never runs on an async runtime thread of the caller: every D-Bus
//! call runs on this module's own small runtime and the caller waits on a channel.
//!
//! # Requests
//!
//! Every portal method that shows UI answers with a `Request` object and later a `Response`
//! signal on it. The signal can arrive before the method call returns, so the subscription is
//! made first, on the path the portal will use (`/org/freedesktop/portal/desktop/request/
//! <sender>/<handle_token>`, the sender's unique name without `:` and with `.` as `_`); if an
//! old portal answers with another path, the subscription moves there.
//!
//! # Restore token
//!
//! With [`OpenOptions::persist`] the session asks for `persist_mode = 2` (until revoked) on
//! `SelectDevices` (RemoteDesktop v2 carries persistence for the whole session) and hands the
//! `restore_token` back ([`PortalSession::restore_token`]); the caller stores it (owner-only
//! file) and passes it to the next [`OpenOptions::restore_token`]. GNOME decides whether a token
//! skips the dialog; for a window source it restores only the same window, so a new launch
//! normally shows the dialog again.
//!
//! # Registry
//!
//! The engine and the lifecycle pass windows around as an integer handle (`hwnd` on Windows).
//! On Linux that handle is a key into [`registry`]: the launch registers the session with the
//! launched process id under a fresh key, and the video source, the audio source, the input
//! controller and the clipboard look it up.

pub mod registry;

use std::collections::HashMap;
use std::future::Future;
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::StreamExt as _;
use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

/// The portal's bus name.
pub const DEST: &str = "org.freedesktop.portal.Desktop";
/// The portal's object.
pub const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE_DESKTOP: &str = "org.freedesktop.portal.RemoteDesktop";
const SCREEN_CAST: &str = "org.freedesktop.portal.ScreenCast";
const CLIPBOARD: &str = "org.freedesktop.portal.Clipboard";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";

/// `SelectDevices` types: keyboard.
pub const DEVICE_KEYBOARD: u32 = 1;
/// `SelectDevices` types: pointer.
pub const DEVICE_POINTER: u32 = 2;
/// `SelectSources` types: a monitor.
pub const SOURCE_MONITOR: u32 = 1;
/// `SelectSources` types: a window.
pub const SOURCE_WINDOW: u32 = 2;
/// `cursor_mode`: drawn into the picture.
pub const CURSOR_EMBEDDED: u32 = 2;
/// `persist_mode`: until revoked.
pub const PERSIST_UNTIL_REVOKED: u32 = 2;

/// The MIME type of clipboard text.
pub const TEXT_MIME: &str = "text/plain;charset=utf-8";

/// Linux evdev button codes for `NotifyPointerButton`.
pub mod button {
    /// `BTN_LEFT`.
    pub const LEFT: i32 = 0x110;
    /// `BTN_RIGHT`.
    pub const RIGHT: i32 = 0x111;
    /// `BTN_MIDDLE`.
    pub const MIDDLE: i32 = 0x112;
}

/// Why a portal call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PortalError {
    /// No session bus, no portal, or the interface is missing.
    #[error("the desktop portal is not available: {0}")]
    Unavailable(String),
    /// The person at the computer cancelled the dialog.
    #[error("the share dialog was cancelled on the computer")]
    Cancelled,
    /// Nobody answered the dialog in time (it was closed).
    #[error("nobody answered the share dialog on the computer")]
    TimedOut,
    /// The portal answered with an error.
    #[error("the portal refused: {0}")]
    Failed(String),
    /// The dialog was answered but no window stream or no input device came back.
    #[error("the portal returned no {0}")]
    Missing(&'static str),
    /// The session was closed (by the computer's user, the compositor, or [`PortalSession::close`]).
    #[error("the portal session is closed")]
    Closed,
}

impl From<zbus::Error> for PortalError {
    fn from(e: zbus::Error) -> Self {
        match e {
            zbus::Error::MethodError(name, msg, _) => PortalError::Failed(format!(
                "{}{}",
                name.as_str(),
                msg.map(|m| format!(": {m}")).unwrap_or_default()
            )),
            other => PortalError::Unavailable(other.to_string()),
        }
    }
}

impl From<zbus::zvariant::Error> for PortalError {
    fn from(e: zbus::zvariant::Error) -> Self {
        PortalError::Failed(format!("unexpected reply: {e}"))
    }
}

/// The module's runtime: one worker thread for the D-Bus connection and the signal tasks.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("gander-portal")
            .enable_all()
            .build()
            .expect("the portal runtime starts")
    })
}

/// Runs `f` on the module's runtime and waits for it from any thread (also from a blocking-pool
/// thread of another runtime). Must not be called from a task of the module's own runtime.
pub(crate) fn run<F>(f: F) -> F::Output
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    runtime().spawn(async move {
        let _ = tx.send(f.await);
    });
    rx.recv().expect("the portal task finished")
}

/// What [`PortalSession::open`] asks for.
#[derive(Debug, Clone)]
pub struct OpenOptions {
    /// Give up (and close the dialog) after this long.
    pub timeout: Duration,
    /// `SelectSources` types ([`SOURCE_WINDOW`]).
    pub source_types: u32,
    /// Ask for keyboard and pointer (input). Without it the session is view-only.
    pub input: bool,
    /// Ask for the clipboard (text bridge).
    pub clipboard: bool,
    /// Ask for a restore token (`persist_mode = 2`).
    pub persist: bool,
    /// A token from an earlier session.
    pub restore_token: Option<String>,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(60),
            source_types: SOURCE_WINDOW,
            input: true,
            clipboard: true,
            persist: true,
            restore_token: None,
        }
    }
}

/// One stream of a started session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalStream {
    /// The PipeWire node.
    pub node_id: u32,
    /// Size in the compositor's logical pixels, when the portal said.
    pub size: Option<(i32, i32)>,
    /// Position (monitor streams), when the portal said.
    pub position: Option<(i32, i32)>,
    /// [`SOURCE_MONITOR`], [`SOURCE_WINDOW`], ...
    pub source_type: Option<u32>,
}

struct Inner {
    conn: Connection,
    handle: OwnedObjectPath,
    stream: PortalStream,
    devices: u32,
    clipboard: bool,
    restore_token: Option<String>,
    closed: AtomicBool,
    /// The stream's current size, logical pixels (updated by the capture when the window resizes).
    size: Mutex<(u32, u32)>,
    /// The text this session offers to the computer's clipboard.
    selection: Mutex<Option<String>>,
    /// Serial of the last offer (a stale transfer is answered with failure).
    offers: AtomicU64,
}

/// A started portal session (module documentation). Cheap to clone; the session stays open until
/// [`PortalSession::close`] or the last clone is dropped.
#[derive(Clone)]
pub struct PortalSession {
    inner: Arc<Inner>,
    _guard: Arc<CloseOnDrop>,
}

struct CloseOnDrop(Arc<Inner>);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        close_inner(&self.0);
    }
}

impl std::fmt::Debug for PortalSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortalSession")
            .field("stream", &self.inner.stream)
            .field("devices", &self.inner.devices)
            .field("clipboard", &self.inner.clipboard)
            .field("closed", &self.is_closed())
            .finish_non_exhaustive()
    }
}

fn close_inner(inner: &Arc<Inner>) {
    if inner.closed.swap(true, Ordering::AcqRel) {
        return;
    }
    let inner = Arc::clone(inner);
    // Fire and forget: the session object may already be gone.
    runtime().spawn(async move {
        if let Ok(p) = zbus::Proxy::new(&inner.conn, DEST, inner.handle.as_ref(), SESSION).await {
            let _ = p.call_method("Close", &()).await;
        }
    });
}

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;

fn token(prefix: &str) -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!("gander_{prefix}_{}_{n}", std::process::id())
}

/// `:1.42` -> `1_42`.
pub fn sender_path_part(unique: &str) -> String {
    unique.trim_start_matches(':').replace('.', "_")
}

fn request_path(conn: &Connection, token: &str) -> Result<OwnedObjectPath, PortalError> {
    let unique = conn
        .unique_name()
        .ok_or_else(|| PortalError::Unavailable("no unique bus name".into()))?;
    let p = format!(
        "{PATH}/request/{}/{token}",
        sender_path_part(unique.as_str())
    );
    OwnedObjectPath::try_from(p).map_err(PortalError::from)
}

/// Calls `method` on `iface` with `body`, whose options carry `handle_token = token`, and waits
/// for the `Response` (subscribed before the call). Closes the request on timeout.
async fn request<B>(
    conn: &Connection,
    iface: &str,
    method: &str,
    body: &B,
    token: &str,
    timeout: Duration,
) -> Result<Results, PortalError>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let path = request_path(conn, token)?;
    let req = zbus::Proxy::new(conn, DEST, path.clone(), REQUEST).await?;
    let responses = req.receive_signal("Response").await?;
    let proxy = zbus::Proxy::new(conn, DEST, PATH, iface).await?;
    let returned: OwnedObjectPath = proxy.call(method, body).await?;
    let (req, mut responses) = if returned == path {
        (req, responses)
    } else {
        // An old portal chose its own path; the signal cannot have been sent before the call
        // returned the path to us only if we listen now (portal versions >= 0.9 never do this).
        let req = zbus::Proxy::new(conn, DEST, returned, REQUEST).await?;
        let r = req.receive_signal("Response").await?;
        drop(responses);
        (req, r)
    };
    let msg = match tokio::time::timeout(timeout, responses.next()).await {
        Ok(Some(m)) => m,
        Ok(None) => return Err(PortalError::Unavailable("the portal went away".into())),
        Err(_) => {
            let _ = req.call_method("Close", &()).await;
            return Err(PortalError::TimedOut);
        }
    };
    let (code, results): (u32, Results) = msg.body().deserialize()?;
    match code {
        0 => Ok(results),
        1 => Err(PortalError::Cancelled),
        _ => Err(PortalError::Failed(format!("{method} answered {code}"))),
    }
}

fn as_u32(v: &Value<'_>) -> Option<u32> {
    match v {
        Value::U32(n) => Some(*n),
        Value::Value(b) => as_u32(b),
        _ => None,
    }
}

fn as_bool(v: &Value<'_>) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Value(b) => as_bool(b),
        _ => None,
    }
}

fn as_str(v: &Value<'_>) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.as_str().to_owned()),
        Value::Value(b) => as_str(b),
        _ => None,
    }
}

fn as_pair(v: &Value<'_>) -> Option<(i32, i32)> {
    match v {
        Value::Structure(s) => match s.fields() {
            [Value::I32(a), Value::I32(b)] => Some((*a, *b)),
            _ => None,
        },
        Value::Value(b) => as_pair(b),
        _ => None,
    }
}

/// The `streams` entry of a `Start` response: `a(ua{sv})`.
pub fn parse_streams(v: &Value<'_>) -> Vec<PortalStream> {
    let Value::Array(arr) = v else {
        return match v {
            Value::Value(b) => parse_streams(b),
            _ => Vec::new(),
        };
    };
    let mut out = Vec::new();
    for item in arr.inner() {
        let item = match item {
            Value::Value(b) => b.as_ref(),
            other => other,
        };
        let Value::Structure(s) = item else { continue };
        let [Value::U32(node_id), Value::Dict(props)] = s.fields() else {
            continue;
        };
        let mut st = PortalStream {
            node_id: *node_id,
            size: None,
            position: None,
            source_type: None,
        };
        for (k, val) in props.iter() {
            let Value::Str(k) = k else { continue };
            match k.as_str() {
                "size" => st.size = as_pair(val),
                "position" => st.position = as_pair(val),
                "source_type" => st.source_type = as_u32(val),
                _ => {}
            }
        }
        out.push(st);
    }
    out
}

impl PortalSession {
    /// Creates the session and shows the dialog on the computer (module documentation). Blocks
    /// until it is answered or [`OpenOptions::timeout`] passes.
    pub fn open(opts: &OpenOptions) -> Result<Self, PortalError> {
        let opts = opts.clone();
        let inner = run(async move { open_async(opts).await })?;
        let inner = Arc::new(inner);
        spawn_watchers(&inner);
        Ok(Self {
            _guard: Arc::new(CloseOnDrop(Arc::clone(&inner))),
            inner,
        })
    }

    /// The portal version of `RemoteDesktop` and `ScreenCast` and their `Available*Types`
    /// (diagnostics; no dialog).
    pub fn probe() -> Result<String, PortalError> {
        run(async move {
            let conn = Connection::session().await?;
            let mut out = String::new();
            for (iface, props) in [
                (REMOTE_DESKTOP, ["version", "AvailableDeviceTypes"]),
                (SCREEN_CAST, ["version", "AvailableSourceTypes"]),
            ] {
                let p = zbus::Proxy::new(&conn, DEST, PATH, iface).await?;
                for prop in props {
                    let v: Result<u32, _> = p.get_property(prop).await;
                    out.push_str(&format!(
                        "{iface}.{prop} = {}\n",
                        v.map_or_else(|e| format!("error: {e}"), |v| v.to_string())
                    ));
                }
            }
            let p = zbus::Proxy::new(&conn, DEST, PATH, CLIPBOARD).await?;
            let v: Result<u32, _> = p.get_property("version").await;
            out.push_str(&format!(
                "{CLIPBOARD}.version = {}\n",
                v.map_or_else(|e| format!("error: {e}"), |v| v.to_string())
            ));
            Ok(out)
        })
    }

    /// The captured window's stream.
    pub fn stream(&self) -> PortalStream {
        self.inner.stream
    }

    /// The PipeWire node of the captured window.
    pub fn node_id(&self) -> u32 {
        self.inner.stream.node_id
    }

    /// Devices granted (`DEVICE_KEYBOARD | DEVICE_POINTER`); 0 when input was refused.
    pub fn devices(&self) -> u32 {
        self.inner.devices
    }

    /// The clipboard was granted.
    pub fn clipboard_enabled(&self) -> bool {
        self.inner.clipboard
    }

    /// The token to store for the next session, if the portal gave one.
    pub fn restore_token(&self) -> Option<&str> {
        self.inner.restore_token.as_deref()
    }

    /// True once the session was closed by anyone.
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// Closes the session (ends capture and input at once). Idempotent.
    pub fn close(&self) {
        close_inner(&self.inner);
    }

    /// The stream's current size in logical pixels (the coordinate space of pointer motion).
    pub fn stream_size(&self) -> (u32, u32) {
        *self.inner.size.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records a new stream size (the capture saw the window resize).
    pub fn set_stream_size(&self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            *self.inner.size.lock().unwrap_or_else(|e| e.into_inner()) = (w, h);
        }
    }

    /// A new PipeWire connection that can see only this session's node.
    pub fn open_pipewire_remote(&self) -> Result<OwnedFd, PortalError> {
        self.check()?;
        let inner = Arc::clone(&self.inner);
        run(async move {
            let p = zbus::Proxy::new(&inner.conn, DEST, PATH, SCREEN_CAST).await?;
            let opts: Options<'_> = HashMap::new();
            let fd: zbus::zvariant::OwnedFd = p
                .call("OpenPipeWireRemote", &(inner.handle.as_ref(), opts))
                .await?;
            Ok(OwnedFd::from(fd))
        })
    }

    fn check(&self) -> Result<(), PortalError> {
        if self.is_closed() {
            Err(PortalError::Closed)
        } else {
            Ok(())
        }
    }

    fn notify<B>(&self, method: &'static str, body: B) -> Result<(), PortalError>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync + 'static,
    {
        self.check()?;
        let inner = Arc::clone(&self.inner);
        run(async move {
            let p = zbus::Proxy::new(&inner.conn, DEST, PATH, REMOTE_DESKTOP).await?;
            p.call_method(method, &body).await?;
            Ok(())
        })
    }

    fn handle(&self) -> ObjectPath<'static> {
        self.inner.handle.clone().into_inner()
    }

    /// Moves the pointer to `(x, y)` in the stream's logical pixels.
    pub fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), PortalError> {
        let opts: HashMap<String, OwnedValue> = HashMap::new();
        self.notify(
            "NotifyPointerMotionAbsolute",
            (self.handle(), opts, self.inner.stream.node_id, x, y),
        )
    }

    /// Presses or releases an evdev button ([`button`]).
    pub fn pointer_button(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        let opts: HashMap<String, OwnedValue> = HashMap::new();
        self.notify(
            "NotifyPointerButton",
            (self.handle(), opts, code, u32::from(pressed)),
        )
    }

    /// Turns the wheel by `steps` notches on `axis` (0 vertical, 1 horizontal). Positive steps
    /// scroll down / right (evdev convention).
    pub fn pointer_axis_discrete(&self, axis: u32, steps: i32) -> Result<(), PortalError> {
        let opts: HashMap<String, OwnedValue> = HashMap::new();
        self.notify(
            "NotifyPointerAxisDiscrete",
            (self.handle(), opts, axis, steps),
        )
    }

    /// Presses or releases an evdev key code.
    pub fn keyboard_keycode(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        let opts: HashMap<String, OwnedValue> = HashMap::new();
        self.notify(
            "NotifyKeyboardKeycode",
            (self.handle(), opts, code, u32::from(pressed)),
        )
    }

    /// Presses or releases an X keysym (text the layout may not have a key for).
    pub fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), PortalError> {
        let opts: HashMap<String, OwnedValue> = HashMap::new();
        self.notify(
            "NotifyKeyboardKeysym",
            (self.handle(), opts, keysym, u32::from(pressed)),
        )
    }

    /// Reads the computer's clipboard text (at most `max` bytes are read; more is an error).
    /// `Ok(None)` when it holds no text.
    pub fn selection_read(&self, max: usize) -> Result<Option<Vec<u8>>, PortalError> {
        self.check()?;
        if !self.inner.clipboard {
            return Err(PortalError::Missing("clipboard"));
        }
        let inner = Arc::clone(&self.inner);
        let fd = run(async move {
            let p = zbus::Proxy::new(&inner.conn, DEST, PATH, CLIPBOARD).await?;
            let r: Result<zbus::zvariant::OwnedFd, zbus::Error> = p
                .call("SelectionRead", &(inner.handle.as_ref(), TEXT_MIME))
                .await;
            match r {
                Ok(fd) => Ok(Some(OwnedFd::from(fd))),
                // No text on the clipboard (or no owner) is a method error, not a failure.
                Err(zbus::Error::MethodError(..)) => Ok(None),
                Err(e) => Err(PortalError::from(e)),
            }
        })?;
        let Some(fd) = fd else { return Ok(None) };
        read_capped(fd, max).map(Some)
    }

    /// Offers `text` as the computer's clipboard content. The bytes are written when an
    /// application pastes (`SelectionTransfer`).
    pub fn set_selection(&self, text: &str) -> Result<(), PortalError> {
        self.check()?;
        if !self.inner.clipboard {
            return Err(PortalError::Missing("clipboard"));
        }
        *self
            .inner
            .selection
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(text.to_owned());
        self.inner.offers.fetch_add(1, Ordering::AcqRel);
        let inner = Arc::clone(&self.inner);
        run(async move {
            let p = zbus::Proxy::new(&inner.conn, DEST, PATH, CLIPBOARD).await?;
            let mut opts: Options<'_> = HashMap::new();
            opts.insert("mime_types", Value::from(vec![TEXT_MIME]));
            p.call_method("SetSelection", &(inner.handle.as_ref(), opts))
                .await?;
            Ok(())
        })
    }
}

/// Reads a pipe to its end, refusing more than `max` bytes. Gives up after 2 s of silence.
fn read_capped(fd: OwnedFd, max: usize) -> Result<Vec<u8>, PortalError> {
    use std::io::Read as _;
    let file = std::fs::File::from(fd);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("gander-clip-read".into())
        .spawn(move || {
            let mut buf = Vec::new();
            let r = file.take(max as u64 + 1).read_to_end(&mut buf).map(|_| buf);
            let _ = tx.send(r);
        })
        .map_err(|e| PortalError::Failed(e.to_string()))?;
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(Ok(buf)) if buf.len() > max => Err(PortalError::Failed("too large".into())),
        Ok(Ok(buf)) => Ok(buf),
        Ok(Err(e)) => Err(PortalError::Failed(e.to_string())),
        Err(_) => Err(PortalError::TimedOut),
    }
}

async fn open_async(opts: OpenOptions) -> Result<Inner, PortalError> {
    let conn = Connection::session().await?;
    let t = opts.timeout;

    // CreateSession.
    let tok = token("create");
    let stok = token("session");
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(tok.as_str()));
    o.insert("session_handle_token", Value::from(stok.as_str()));
    let r = request(&conn, REMOTE_DESKTOP, "CreateSession", &(o,), &tok, t).await?;
    let handle = r
        .get("session_handle")
        .and_then(|v| as_str(v))
        .ok_or(PortalError::Missing("session handle"))?;
    let handle = OwnedObjectPath::try_from(handle)?;
    let result = select_and_start(&conn, &handle, &opts).await;
    if result.is_err() {
        // Do not leave a half-made session behind.
        if let Ok(p) = zbus::Proxy::new(&conn, DEST, handle.as_ref(), SESSION).await {
            let _ = p.call_method("Close", &()).await;
        }
    }
    let (stream, devices, clipboard, restore_token) = result?;
    let size = stream
        .size
        .map_or((0, 0), |(w, h)| (w.max(0) as u32, h.max(0) as u32));
    Ok(Inner {
        conn,
        handle,
        stream,
        devices,
        clipboard,
        restore_token,
        closed: AtomicBool::new(false),
        size: Mutex::new(size),
        selection: Mutex::new(None),
        offers: AtomicU64::new(0),
    })
}

async fn select_and_start(
    conn: &Connection,
    handle: &OwnedObjectPath,
    opts: &OpenOptions,
) -> Result<(PortalStream, u32, bool, Option<String>), PortalError> {
    let t = opts.timeout;
    let rd = zbus::Proxy::new(conn, DEST, PATH, REMOTE_DESKTOP).await?;
    let rd_version: u32 = rd.get_property("version").await.unwrap_or(1);

    // SelectDevices (persistence lives here since RemoteDesktop v2).
    let tok = token("devices");
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(tok.as_str()));
    let types = if opts.input {
        DEVICE_KEYBOARD | DEVICE_POINTER
    } else {
        0
    };
    o.insert("types", Value::from(types));
    if rd_version >= 2 && opts.persist {
        o.insert("persist_mode", Value::from(PERSIST_UNTIL_REVOKED));
        if let Some(rt) = &opts.restore_token {
            o.insert("restore_token", Value::from(rt.as_str()));
        }
    }
    request(
        conn,
        REMOTE_DESKTOP,
        "SelectDevices",
        &(handle.as_ref(), o),
        &tok,
        t,
    )
    .await?;

    // SelectSources on the same session.
    let tok = token("sources");
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(tok.as_str()));
    o.insert("types", Value::from(opts.source_types));
    o.insert("multiple", Value::from(false));
    let sc = zbus::Proxy::new(conn, DEST, PATH, SCREEN_CAST).await?;
    let cursor_modes: u32 = sc.get_property("AvailableCursorModes").await.unwrap_or(0);
    if cursor_modes & CURSOR_EMBEDDED != 0 {
        o.insert("cursor_mode", Value::from(CURSOR_EMBEDDED));
    }
    request(
        conn,
        SCREEN_CAST,
        "SelectSources",
        &(handle.as_ref(), o),
        &tok,
        t,
    )
    .await?;

    // The clipboard must be requested before Start.
    if opts.clipboard {
        let cb = zbus::Proxy::new(conn, DEST, PATH, CLIPBOARD).await?;
        let o: Options<'_> = HashMap::new();
        if let Err(e) = cb
            .call_method("RequestClipboard", &(handle.as_ref(), o))
            .await
        {
            tracing::debug!(error = %e, "portal clipboard not available");
        }
    }

    // Start: the dialog.
    let tok = token("start");
    let mut o: Options<'_> = HashMap::new();
    o.insert("handle_token", Value::from(tok.as_str()));
    let r = request(
        conn,
        REMOTE_DESKTOP,
        "Start",
        &(handle.as_ref(), "", o),
        &tok,
        t,
    )
    .await?;
    let streams = r
        .get("streams")
        .map(|v| parse_streams(v))
        .unwrap_or_default();
    let stream = streams
        .into_iter()
        .next()
        .ok_or(PortalError::Missing("window stream"))?;
    let devices = r.get("devices").and_then(|v| as_u32(v)).unwrap_or(0);
    if opts.input && devices & DEVICE_POINTER == 0 {
        tracing::info!(devices, "the portal granted no pointer: view only");
    }
    let clipboard = r
        .get("clipboard_enabled")
        .and_then(|v| as_bool(v))
        .unwrap_or(false);
    let restore_token = r.get("restore_token").and_then(|v| as_str(v));
    Ok((stream, devices, clipboard, restore_token))
}

/// Watches `Session.Closed` and answers `SelectionTransfer` for this session.
fn spawn_watchers(inner: &Arc<Inner>) {
    let weak = Arc::downgrade(inner);
    let conn = inner.conn.clone();
    let handle = inner.handle.clone();
    runtime().spawn(async move {
        let Ok(p) = zbus::Proxy::new(&conn, DEST, handle, SESSION).await else {
            return;
        };
        let Ok(mut closed) = p.receive_signal("Closed").await else {
            return;
        };
        if closed.next().await.is_some()
            && let Some(inner) = weak.upgrade()
        {
            inner.closed.store(true, Ordering::Release);
            tracing::info!("the portal session was closed on the computer");
        }
    });
    if !inner.clipboard {
        return;
    }
    let weak = Arc::downgrade(inner);
    let conn = inner.conn.clone();
    runtime().spawn(async move {
        let Ok(p) = zbus::Proxy::new(&conn, DEST, PATH, CLIPBOARD).await else {
            return;
        };
        let Ok(mut transfers) = p.receive_signal("SelectionTransfer").await else {
            return;
        };
        while let Some(msg) = transfers.next().await {
            let Some(inner) = weak.upgrade() else { return };
            if inner.closed.load(Ordering::Acquire) {
                return;
            }
            let Ok((session, mime, serial)) =
                msg.body().deserialize::<(OwnedObjectPath, String, u32)>()
            else {
                continue;
            };
            if session != inner.handle {
                continue;
            }
            let text = inner
                .selection
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let ok = match (text, mime.as_str()) {
                (Some(text), TEXT_MIME | "text/plain" | "UTF8_STRING" | "STRING") => {
                    write_selection(&p, &inner.handle, serial, text.into_bytes()).await
                }
                _ => false,
            };
            let _ = p
                .call_method("SelectionWriteDone", &(inner.handle.as_ref(), serial, ok))
                .await;
        }
    });
}

async fn write_selection(
    p: &zbus::Proxy<'_>,
    handle: &OwnedObjectPath,
    serial: u32,
    bytes: Vec<u8>,
) -> bool {
    let fd: zbus::zvariant::OwnedFd =
        match p.call("SelectionWrite", &(handle.as_ref(), serial)).await {
            Ok(fd) => fd,
            Err(_) => return false,
        };
    let fd = OwnedFd::from(fd);
    tokio::task::spawn_blocking(move || {
        use std::io::Write as _;
        let mut f = std::fs::File::from(fd);
        f.write_all(&bytes).is_ok()
    })
    .await
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{Array, Dict, Signature, Structure, StructureBuilder};

    #[test]
    fn sender_part_follows_the_portal_rule() {
        assert_eq!(sender_path_part(":1.42"), "1_42");
        assert_eq!(sender_path_part(":1.2.3"), "1_2_3");
    }

    #[test]
    fn streams_are_parsed_from_a_start_response() {
        let mut props = Dict::new(
            &Signature::try_from("s").unwrap(),
            &Signature::try_from("v").unwrap(),
        );
        props
            .append(
                Value::from("size"),
                Value::Value(Box::new(Value::Structure(
                    StructureBuilder::new()
                        .add_field(800i32)
                        .add_field(600i32)
                        .build()
                        .unwrap(),
                ))),
            )
            .unwrap();
        props
            .append(
                Value::from("source_type"),
                Value::Value(Box::new(Value::U32(SOURCE_WINDOW))),
            )
            .unwrap();
        let item: Structure<'_> = StructureBuilder::new()
            .add_field(57u32)
            .append_field(Value::Dict(props))
            .build()
            .unwrap();
        let arr = Array::from(vec![Value::Structure(item)]);
        let streams = parse_streams(&Value::Array(arr));
        assert_eq!(
            streams,
            vec![PortalStream {
                node_id: 57,
                size: Some((800, 600)),
                position: None,
                source_type: Some(SOURCE_WINDOW),
            }]
        );
        assert!(parse_streams(&Value::U32(1)).is_empty());
    }

    #[test]
    fn run_works_from_plain_and_runtime_threads() {
        assert_eq!(run(async { 2 + 2 }), 4);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let v = rt.block_on(async { tokio::task::spawn_blocking(|| run(async { 7 })).await });
        assert_eq!(v.unwrap(), 7);
    }

    /// Live: shows the GNOME dialog. Run by hand at the computer:
    /// `cargo test -p gander-win --lib portal::tests::live_dialog -- --ignored --nocapture`,
    /// then pick a window and allow remote control within 60 s.
    #[test]
    #[ignore = "shows the portal dialog; needs someone at the computer"]
    fn live_dialog() {
        eprintln!("{}", PortalSession::probe().expect("probe"));
        let s = PortalSession::open(&OpenOptions::default()).expect("session");
        eprintln!("{s:?} size={:?}", s.stream_size());
        let fd = s.open_pipewire_remote().expect("pipewire fd");
        drop(fd);
        s.close();
        assert!(s.is_closed());
    }
}
