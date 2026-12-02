// SPDX-License-Identifier: Apache-2.0
//! Stream input on Linux (ADR-0009 #7): the same [`InputController`] contract as Windows, with
//! the events sent through the portal session that captures the window
//! ([`crate::portal::PortalSession`]): `NotifyPointerMotionAbsolute` in the stream's own
//! coordinates, `NotifyPointerButton` (evdev buttons), `NotifyPointerAxisDiscrete` (wheel
//! notches), `NotifyKeyboardKeycode` (evdev key codes: the set-1 scan codes of
//! [`gander_core::input::keys`] translated, so the host's layout decides the character, as on
//! Windows) and `NotifyKeyboardKeysym` for `text` (Unicode keysyms).
//!
//! # The gate on Wayland
//!
//! The decisions are [`gander_core::input`]'s, unchanged; the facts are read differently:
//!
//! - **locked**: the [`LockProbe`] before every message (fail closed), as on Windows.
//! - **foreground**: Wayland has no reliable "which window is in front" for other clients. The
//!   fact is "the portal session is open and the lock probe says unlocked". So `focus_lost` is
//!   reported only when the session is gone.
//! - **local activity**: Mutter's idle time (`session::idle::idle_duration`) turned into a
//!   last-input tick and classified against this module's own injection log, as on Windows.
//!
//! # What cannot be enforced on Wayland (documented residual)
//!
//! - There is no pre-click check: Gander cannot see whether another window covers the point.
//!   Pointer events are confined to the shared window's area by the compositor (window-stream
//!   coordinates), but a click lands on whatever is on top there.
//! - Keys and text go to whatever window has keyboard focus on the computer, which may not be
//!   the streamed window (a click on the window gives it focus first, the phone's usual flow).
//! - "Bring to front" cannot raise a window from outside on Wayland: [`foreground::acquire`]
//!   reports `acquired = true` only when the session is live and unlocked, without any call.
//! - [`cursor`] and [`set_cursor`] are not available (no global pointer position).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gander_core::input::activity::{InjectionLog, Origin};
use gander_core::input::channel::{channel_allows, decode};
use gander_core::input::keys::{
    KeySpec, TextEvent, check_key, key_for_code, modifier_code, modifier_of, text_events,
};
use gander_core::input::mapping::{map_normalised, wheel_data};
use gander_core::input::{
    ChannelKind, Facts, GateConfig, GateState, InputGate, InputSink, MessageKind, OutOfRange,
    PauseCause, PictureArea, Point, Refusal, WindowGeometry,
};
use gander_core::launch::discovery::{Hwnd, Rect};
use gander_core::protocol::input::{InputMessage, Modifier, MouseButton};

use crate::launch::WindowTarget;
use crate::portal::{PortalError, PortalSession, button, registry};
use crate::session::{self, SessionWatcher};

/// Kept for API parity with Windows (`dwExtraInfo` marker); unused on Linux.
pub const GANDER_EXTRA_INFO: usize = 0x474E_4452;

/// Not available on Wayland.
pub fn cursor() -> Option<Point> {
    None
}

/// Not available on Wayland.
pub fn set_cursor(_p: Point) -> bool {
    false
}

/// Where the events go: the portal session, behind a trait so tests can record them.
pub trait Injector: Send + Sync + std::fmt::Debug {
    /// The stream's size in logical pixels; `None` when the session is closed.
    fn stream_size(&self) -> Option<(u32, u32)>;
    /// Absolute pointer motion in stream coordinates.
    fn motion(&self, x: f64, y: f64) -> Result<(), PortalError>;
    /// An evdev button.
    fn button(&self, code: i32, pressed: bool) -> Result<(), PortalError>;
    /// Wheel notches (axis 0 vertical, 1 horizontal; positive = down/right).
    fn axis_discrete(&self, axis: u32, steps: i32) -> Result<(), PortalError>;
    /// An evdev key.
    fn keycode(&self, code: i32, pressed: bool) -> Result<(), PortalError>;
    /// An X keysym.
    fn keysym(&self, sym: i32, pressed: bool) -> Result<(), PortalError>;
}

impl Injector for PortalSession {
    fn stream_size(&self) -> Option<(u32, u32)> {
        (!self.is_closed()).then(|| PortalSession::stream_size(self))
    }
    fn motion(&self, x: f64, y: f64) -> Result<(), PortalError> {
        self.pointer_motion_absolute(x, y)
    }
    fn button(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        self.pointer_button(code, pressed)
    }
    fn axis_discrete(&self, axis: u32, steps: i32) -> Result<(), PortalError> {
        self.pointer_axis_discrete(axis, steps)
    }
    fn keycode(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        self.keyboard_keycode(code, pressed)
    }
    fn keysym(&self, sym: i32, pressed: bool) -> Result<(), PortalError> {
        self.keyboard_keysym(sym, pressed)
    }
}

/// The evdev key code of a set-1 key ([`KeySpec`]). Non-extended set-1 codes equal the evdev
/// codes; the `E0` keys are mapped by table. `None` for keys Gander does not inject.
pub fn evdev_code(spec: KeySpec) -> Option<i32> {
    if !spec.extended {
        return (1..=0x58)
            .contains(&spec.scan)
            .then_some(i32::from(spec.scan));
    }
    Some(match spec.scan {
        0x1C => 96,  // KEY_KPENTER
        0x1D => 97,  // KEY_RIGHTCTRL
        0x35 => 98,  // KEY_KPSLASH
        0x38 => 100, // KEY_RIGHTALT
        0x47 => 102, // KEY_HOME
        0x48 => 103, // KEY_UP
        0x49 => 104, // KEY_PAGEUP
        0x4B => 105, // KEY_LEFT
        0x4D => 106, // KEY_RIGHT
        0x4F => 107, // KEY_END
        0x50 => 108, // KEY_DOWN
        0x51 => 109, // KEY_PAGEDOWN
        0x52 => 110, // KEY_INSERT
        0x53 => 111, // KEY_DELETE
        0x5B => 125, // KEY_LEFTMETA
        0x5C => 126, // KEY_RIGHTMETA
        0x5D => 127, // KEY_COMPOSE (menu)
        _ => return None,
    })
}

/// The X keysym of a Unicode scalar: Latin-1 printables are their own keysym, everything else
/// is `0x0100_0000 | code point`.
pub fn keysym_for(c: char) -> i32 {
    let cp = c as u32;
    if (0x20..=0x7E).contains(&cp) || (0xA0..=0xFF).contains(&cp) {
        cp as i32
    } else {
        (0x0100_0000 | cp) as i32
    }
}

/// The window input goes to: registry handle plus the started process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InputTarget {
    /// Registry key ([`crate::portal::registry`]).
    pub hwnd: Hwnd,
    /// The started process (information).
    pub pid: u32,
}

fn stream_rect((w, h): (u32, u32)) -> Rect {
    Rect {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    }
}

impl InputTarget {
    /// A target from a handle and its process.
    pub const fn new(hwnd: Hwnd, pid: u32) -> Self {
        Self { hwnd, pid }
    }

    fn injector(&self) -> Option<Arc<dyn Injector>> {
        registry::get(self.hwnd).map(|w| Arc::new(w.session.clone()) as Arc<dyn Injector>)
    }

    /// The stream rectangle as the geometry (frame = client = desktop), `None` when gone.
    pub fn geometry(&self) -> Option<WindowGeometry> {
        let r = stream_rect(self.injector()?.stream_size()?);
        Some(WindowGeometry {
            frame: r,
            client: r,
            dpi: 96,
            desktop: r,
        })
    }

    /// The portal session is open (module documentation: no foreground on Wayland).
    pub fn is_foreground(&self) -> bool {
        self.injector().is_some_and(|i| i.stream_size().is_some())
    }

    /// Maps a normalised picture point to stream coordinates (no covering check on Wayland).
    pub fn check_point(&self, x: f64, y: f64, _area: PictureArea) -> Result<Point, Refusal> {
        let size = self
            .injector()
            .and_then(|i| i.stream_size())
            .ok_or(Refusal::WindowGone)?;
        Ok(map_normalised(x, y, stream_rect(size), OutOfRange::Refuse)?)
    }
}

impl From<&WindowTarget> for InputTarget {
    fn from(t: &WindowTarget) -> Self {
        Self::new(t.hwnd, t.pid)
    }
}

/// Answers "is the session locked?" (fail closed).
pub type LockProbe = Arc<dyn Fn() -> bool + Send + Sync>;

/// A probe that queries the session state on every call (fail closed).
pub fn query_lock_probe() -> LockProbe {
    Arc::new(|| session::query_session_state().map_or(true, |s| s.is_locked()))
}

/// A probe over a running [`SessionWatcher`].
pub fn watcher_lock_probe(watcher: Arc<SessionWatcher>) -> LockProbe {
    Arc::new(move || watcher.state().is_locked())
}

/// Foreground on Linux (module documentation).
pub mod foreground {
    use std::time::Duration;

    use gander_core::input::Refusal;
    use gander_core::input::activity::InjectionLog;

    use super::InputTarget;

    /// One way of taking the foreground.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Method {
        /// The window counts as in front (Linux: the portal session is live).
        AlreadyForeground,
        /// Windows only.
        Restore,
        /// Windows only.
        SetForegroundWindow,
        /// Windows only.
        AllowSetForegroundWindow,
        /// Windows only.
        AttachThreadInput,
        /// Windows only.
        AltKey,
    }

    /// Which fallbacks may be used (ignored on Linux).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AcquirePolicy {
        /// Windows only.
        pub attach_thread_input: bool,
        /// Windows only.
        pub alt_key: bool,
        /// Windows only.
        pub settle: Duration,
    }

    impl Default for AcquirePolicy {
        fn default() -> Self {
            Self {
                attach_thread_input: true,
                alt_key: false,
                settle: Duration::from_millis(250),
            }
        }
    }

    /// One step.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Attempt {
        /// The method.
        pub method: Method,
        /// The call worked.
        pub api_ok: bool,
        /// In front afterwards.
        pub foreground_after: bool,
    }

    /// What [`acquire`] did.
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct ForegroundReport {
        /// The steps.
        pub attempts: Vec<Attempt>,
        /// In front at the end.
        pub acquired: bool,
    }

    impl ForegroundReport {
        /// The method that worked, if any.
        pub fn method(&self) -> Option<Method> {
            self.attempts
                .iter()
                .find(|a| a.foreground_after)
                .map(|a| a.method)
        }
    }

    /// Wayland cannot raise another client's window; reports the session's liveness.
    pub fn acquire(
        target: &InputTarget,
        _policy: &AcquirePolicy,
        _log: &mut InjectionLog,
    ) -> Result<ForegroundReport, Refusal> {
        if !target.is_foreground() {
            return Err(Refusal::WindowGone);
        }
        Ok(ForegroundReport {
            attempts: vec![Attempt {
                method: Method::AlreadyForeground,
                api_ok: true,
                foreground_after: true,
            }],
            acquired: true,
        })
    }
}

pub use foreground::{AcquirePolicy, Attempt, ForegroundReport, Method};

/// Per-session settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputOptions {
    /// What the streamed picture shows (the portal stream: the window as captured).
    pub picture: PictureArea,
    /// Pause timing.
    pub gate: GateConfig,
    /// Ignored on Linux.
    pub foreground: AcquirePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Button {
    Left,
    Right,
    Middle,
}

impl From<MouseButton> for Button {
    fn from(b: MouseButton) -> Self {
        match b {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
        }
    }
}

impl Button {
    fn code(self) -> i32 {
        match self {
            Button::Left => button::LEFT,
            Button::Right => button::RIGHT,
            Button::Middle => button::MIDDLE,
        }
    }
}

#[derive(Debug, Clone)]
struct HeldKey {
    code: i32,
    modifier: Option<Modifier>,
    auto_mods: Vec<i32>,
}

/// One queued event.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ev {
    Motion(f64, f64),
    Button(i32, bool),
    Axis(u32, i32),
    Key(i32, bool),
    Sym(i32, bool),
}

/// The ms clock the idle classification uses.
fn tick() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// The last-input tick from Mutter's idle time, stabilised: two reads that differ by less than
/// [`TICK_JITTER`] are the same input (the idle time is read with D-Bus latency).
const TICK_JITTER: u32 = 40;

fn stabilise(prev: Option<u32>, now: u32) -> u32 {
    match prev {
        Some(p) if now.abs_diff(p) <= TICK_JITTER => p,
        _ => now,
    }
}

fn last_input_tick(prev: Option<u32>) -> Option<u32> {
    let idle = session::idle::idle_duration().ok()?;
    let t = tick().wrapping_sub(idle.as_millis().min(u128::from(u32::MAX / 2)) as u32);
    Some(stabilise(prev, t))
}

/// The injector of one stream session (module documentation).
pub struct InputController {
    target: InputTarget,
    options: InputOptions,
    sink: Arc<dyn InputSink>,
    locked: LockProbe,
    injector: Option<Arc<dyn Injector>>,
    gate: InputGate,
    log: InjectionLog,
    started: Instant,
    last_local: Option<Duration>,
    last_tick: Option<u32>,
    idle_read: Option<Instant>,
    read_idle: bool,
    buttons: BTreeSet<Button>,
    keys: BTreeMap<String, HeldKey>,
    wheel: (i32, i32),
    last_refusal: Option<(MessageKind, Refusal)>,
}

impl std::fmt::Debug for InputController {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputController")
            .field("target", &self.target)
            .field("state", &self.gate.state())
            .field("buttons", &self.buttons)
            .field("keys", &self.keys.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// How often Mutter's idle time is read at most.
const IDLE_EVERY: Duration = Duration::from_millis(250);

impl InputController {
    /// A controller for `target` (its portal session is looked up in the registry).
    pub fn new(
        target: InputTarget,
        sink: Arc<dyn InputSink>,
        locked: LockProbe,
        options: InputOptions,
    ) -> Self {
        let injector = target.injector();
        Self::build(target, injector, sink, locked, options, true)
    }

    /// A controller over a given injector (tests and harnesses); the local-activity fact is not
    /// read (no idle monitor).
    pub fn with_injector(
        target: InputTarget,
        injector: Arc<dyn Injector>,
        sink: Arc<dyn InputSink>,
        locked: LockProbe,
        options: InputOptions,
    ) -> Self {
        Self::build(target, Some(injector), sink, locked, options, false)
    }

    fn build(
        target: InputTarget,
        injector: Option<Arc<dyn Injector>>,
        sink: Arc<dyn InputSink>,
        locked: LockProbe,
        options: InputOptions,
        read_idle: bool,
    ) -> Self {
        let mut c = Self {
            target,
            options,
            sink,
            locked,
            injector,
            gate: InputGate::new(options.gate),
            log: InjectionLog::new(),
            started: Instant::now(),
            last_local: None,
            last_tick: None,
            idle_read: None,
            read_idle,
            buttons: BTreeSet::new(),
            keys: BTreeMap::new(),
            wheel: (0, 0),
            last_refusal: None,
        };
        c.poll();
        c
    }

    /// The window input goes to.
    pub fn target(&self) -> InputTarget {
        self.target
    }

    /// The options it was made with.
    pub fn options(&self) -> InputOptions {
        self.options
    }

    /// The gate state as of the last observation.
    pub fn state(&self) -> GateState {
        self.gate.state()
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn live_size(&self) -> Option<(u32, u32)> {
        self.injector.as_ref()?.stream_size()
    }

    fn observe(&mut self) -> Facts {
        let locked = (self.locked)();
        let foreground = !locked && self.live_size().is_some();
        let due = self.idle_read.is_none_or(|t| t.elapsed() >= IDLE_EVERY);
        if self.read_idle && due {
            self.idle_read = Some(Instant::now());
            if let Some(t) = last_input_tick(self.last_tick) {
                self.last_tick = Some(t);
                if self.log.classify(t) == Origin::Local {
                    let age = Duration::from_millis(u64::from(tick().wrapping_sub(t)));
                    self.last_local = Some(self.now().saturating_sub(age));
                }
            }
        }
        Facts {
            locked,
            foreground,
            last_local_input: self.last_local,
        }
    }

    fn apply(&mut self, changed: Option<GateState>) {
        if let Some(s) = changed {
            if let GateState::Paused(cause) = s {
                self.release_held(cause != PauseCause::Locked);
            }
            self.sink.state_changed(s);
        }
    }

    /// Re-reads the facts and reports a state change (call it every 100 ms, [`spawn_poller`]).
    pub fn poll(&mut self) -> GateState {
        let facts = self.observe();
        let now = self.now();
        let changed = self.gate.update(now, &facts);
        self.apply(changed);
        self.gate.state()
    }

    /// `stream.pause` / `stream.resume` from the client.
    pub fn set_client_paused(&mut self, paused: bool) -> GateState {
        let facts = self.observe();
        let now = self.now();
        let changed = self.gate.set_client_paused(paused, now, &facts);
        self.apply(changed);
        self.gate.state()
    }

    /// "Bring to front" (module documentation). Refused while locked.
    pub fn bring_to_front(&mut self) -> Result<ForegroundReport, Refusal> {
        if (self.locked)() {
            self.poll();
            return Err(Refusal::Paused(PauseCause::Locked));
        }
        let r = if self.live_size().is_some() {
            Ok(ForegroundReport {
                attempts: vec![Attempt {
                    method: Method::AlreadyForeground,
                    api_ok: true,
                    foreground_after: true,
                }],
                acquired: true,
            })
        } else {
            Err(Refusal::WindowGone)
        };
        self.poll();
        r
    }

    /// Decodes and handles one data-channel message.
    pub fn handle_bytes(&mut self, channel: ChannelKind, bytes: &[u8]) -> Result<(), Refusal> {
        match decode(bytes) {
            Ok(m) => self.handle(channel, &m),
            Err(e) => {
                let r = Refusal::from(e);
                self.report(MessageKind::Undecodable, &r);
                Err(r)
            }
        }
    }

    /// Handles one decoded message: gate, mapping, portal call.
    pub fn handle(&mut self, channel: ChannelKind, message: &InputMessage) -> Result<(), Refusal> {
        let kind = MessageKind::of(message);
        let result = self.dispatch(channel, message);
        match &result {
            Ok(()) => self.last_refusal = None,
            Err(r) => self.report(kind, r),
        }
        result
    }

    fn report(&mut self, kind: MessageKind, r: &Refusal) {
        let key = (kind, r.clone());
        if self.last_refusal.as_ref() != Some(&key) {
            self.sink.refused(kind, r);
            self.last_refusal = Some(key);
        }
    }

    fn point(&self, x: f64, y: f64, mode: OutOfRange) -> Result<Ev, Refusal> {
        let size = self.live_size().ok_or(Refusal::WindowGone)?;
        let p = map_normalised(x, y, stream_rect(size), mode)?;
        Ok(Ev::Motion(f64::from(p.x), f64::from(p.y)))
    }

    fn dispatch(&mut self, channel: ChannelKind, message: &InputMessage) -> Result<(), Refusal> {
        if !channel_allows(channel, message) {
            return Err(Refusal::WrongChannel);
        }
        if matches!(
            message,
            InputMessage::ClipboardGet {} | InputMessage::Clipboard { .. }
        ) {
            return Err(Refusal::Unsupported);
        }
        match self.poll() {
            GateState::Active => {}
            GateState::Paused(cause) => return Err(Refusal::Paused(cause)),
        }
        if self.live_size().is_none() {
            return Err(Refusal::WindowGone);
        }
        match message {
            InputMessage::Move { x, y } => {
                let m = self.point(*x, *y, OutOfRange::Clamp)?;
                self.send(&[m])
            }
            InputMessage::Down { b, x, y } => {
                let m = self.point(*x, *y, OutOfRange::Refuse)?;
                let b = Button::from(*b);
                self.send(&[m, Ev::Button(b.code(), true)])?;
                self.buttons.insert(b);
                Ok(())
            }
            InputMessage::Up { b, x, y } => {
                let b = Button::from(*b);
                let m = self.point(*x, *y, OutOfRange::Clamp)?;
                self.send(&[m, Ev::Button(b.code(), false)])?;
                self.buttons.remove(&b);
                Ok(())
            }
            InputMessage::Scroll { dx, dy, x, y } => {
                let m = self.point(*x, *y, OutOfRange::Refuse)?;
                let mut events = vec![m];
                // Windows convention in, evdev out: positive dy (wheel away from the user,
                // content up) is negative evdev steps. 120 units a notch; the rest carries over.
                let (vertical, horizontal) = wheel_data(*dx, *dy);
                if let Some(d) = vertical {
                    self.wheel.1 += d;
                    let steps = self.wheel.1 / 120;
                    self.wheel.1 -= steps * 120;
                    if steps != 0 {
                        events.push(Ev::Axis(0, -steps));
                    }
                }
                if let Some(d) = horizontal {
                    self.wheel.0 += d;
                    let steps = self.wheel.0 / 120;
                    self.wheel.0 -= steps * 120;
                    if steps != 0 {
                        events.push(Ev::Axis(1, steps));
                    }
                }
                self.send(&events)
            }
            InputMessage::Key { code, down, mods } => self.key(code, *down, mods),
            InputMessage::Text { s } => {
                let mut events = Vec::new();
                let mut units = Vec::new();
                let flush = |units: &mut Vec<u16>, events: &mut Vec<Ev>| {
                    for c in char::decode_utf16(units.drain(..)).flatten() {
                        let sym = keysym_for(c);
                        events.push(Ev::Sym(sym, true));
                        events.push(Ev::Sym(sym, false));
                    }
                };
                for e in text_events(s)? {
                    match e {
                        TextEvent::Unicode(u) => units.push(u),
                        TextEvent::Key(k) => {
                            flush(&mut units, &mut events);
                            let code = evdev_code(k).ok_or(Refusal::Unsupported)?;
                            events.push(Ev::Key(code, true));
                            events.push(Ev::Key(code, false));
                        }
                    }
                }
                flush(&mut units, &mut events);
                if events.is_empty() {
                    return Ok(());
                }
                self.send(&events)
            }
            InputMessage::ClipboardGet {} | InputMessage::Clipboard { .. } => {
                Err(Refusal::Unsupported)
            }
        }
    }

    fn held_modifiers(&self) -> BTreeSet<Modifier> {
        self.keys.values().filter_map(|k| k.modifier).collect()
    }

    fn key(&mut self, code: &str, down: bool, mods: &[Modifier]) -> Result<(), Refusal> {
        if !down {
            let Some(held) = self.keys.get(code).cloned() else {
                return Ok(());
            };
            let mut events = vec![Ev::Key(held.code, false)];
            events.extend(held.auto_mods.iter().rev().map(|m| Ev::Key(*m, false)));
            self.send(&events)?;
            self.keys.remove(code);
            return Ok(());
        }
        let held_mods = self.held_modifiers();
        let spec = check_key(code, mods, &held_mods)?;
        let key = evdev_code(spec).ok_or(Refusal::Unsupported)?;
        let mut events = Vec::new();
        let mut auto_mods = Vec::new();
        let repeat = self.keys.contains_key(code);
        if !repeat {
            for m in mods {
                if held_mods.contains(m) || modifier_of(code) == Some(*m) {
                    continue;
                }
                if let Some(mc) = key_for_code(modifier_code(*m)).and_then(evdev_code) {
                    events.push(Ev::Key(mc, true));
                    auto_mods.push(mc);
                }
            }
        }
        events.push(Ev::Key(key, true));
        self.send(&events)?;
        if !repeat {
            self.keys.insert(
                code.to_owned(),
                HeldKey {
                    code: key,
                    modifier: modifier_of(code),
                    auto_mods,
                },
            );
        }
        Ok(())
    }

    fn send(&mut self, events: &[Ev]) -> Result<(), Refusal> {
        let inj = self.injector.clone().ok_or(Refusal::WindowGone)?;
        let t0 = tick();
        let mut accepted = 0u32;
        let mut error = 0u32;
        for e in events {
            let r = match *e {
                Ev::Motion(x, y) => inj.motion(x, y),
                Ev::Button(c, p) => inj.button(c, p),
                Ev::Axis(a, s) => inj.axis_discrete(a, s),
                Ev::Key(c, p) => inj.keycode(c, p),
                Ev::Sym(s, p) => inj.keysym(s, p),
            };
            match r {
                Ok(()) => accepted += 1,
                Err(PortalError::Closed) => return Err(Refusal::WindowGone),
                Err(_) => {
                    error = 1;
                    break;
                }
            }
        }
        let t1 = tick();
        self.log.record(t0, t1);
        record_global((t0, t1));
        if accepted as usize == events.len() {
            Ok(())
        } else {
            Err(Refusal::Blocked {
                accepted,
                expected: events.len() as u32,
                error,
            })
        }
    }

    fn release_held(&mut self, send: bool) {
        let mut events = Vec::new();
        for held in std::mem::take(&mut self.keys).into_values() {
            events.push(Ev::Key(held.code, false));
            events.extend(held.auto_mods.iter().rev().map(|m| Ev::Key(*m, false)));
        }
        for b in std::mem::take(&mut self.buttons) {
            events.push(Ev::Button(b.code(), false));
        }
        if send && !events.is_empty() {
            let _ = self.send(&events);
        }
    }

    /// Releases every key and button this session holds (nothing is sent while locked).
    pub fn release_all(&mut self) {
        let unlocked = !(self.locked)();
        self.release_held(unlocked);
    }
}

impl Drop for InputController {
    fn drop(&mut self) {
        self.release_all();
    }
}

static GLOBAL: Mutex<LocalIdle> = Mutex::new(LocalIdle {
    log: None,
    last_local: None,
    last_tick: None,
});

#[derive(Debug)]
struct LocalIdle {
    log: Option<InjectionLog>,
    last_local: Option<u32>,
    last_tick: Option<u32>,
}

fn global() -> std::sync::MutexGuard<'static, LocalIdle> {
    GLOBAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn record_global(ticks: (u32, u32)) {
    global()
        .log
        .get_or_insert_with(InjectionLog::new)
        .record(ticks.0, ticks.1);
}

/// Time since the last input that Gander did not inject (`host.state` `attended`), from Mutter's
/// idle time and the injection log (unknown origin counts as local).
pub fn local_idle_duration() -> std::io::Result<Duration> {
    let prev = global().last_tick;
    let t = last_input_tick(prev).ok_or_else(|| std::io::Error::other("idle time unavailable"))?;
    let now = tick();
    let mut g = global();
    g.last_tick = Some(t);
    let first = g.log.is_none();
    let origin = g.log.get_or_insert_with(InjectionLog::new).classify(t);
    if first || origin == Origin::Local || g.last_local.is_none() {
        g.last_local = Some(t);
    }
    let last = g.last_local.unwrap_or(t);
    Ok(Duration::from_millis(u64::from(now.wrapping_sub(last))))
}

/// Polls a shared controller until dropped.
#[derive(Debug)]
pub struct Poller {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Calls [`InputController::poll`] every `interval` until the [`Poller`] is dropped.
pub fn spawn_poller(controller: Arc<Mutex<InputController>>, interval: Duration) -> Poller {
    let stop = Arc::new(AtomicBool::new(false));
    let thread = std::thread::Builder::new()
        .name("gander-input-poll".to_owned())
        .spawn({
            let stop = Arc::clone(&stop);
            move || {
                while !stop.load(Ordering::SeqCst) {
                    controller
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .poll();
                    std::thread::sleep(interval);
                }
            }
        })
        .ok();
    Poller { stop, thread }
}

/// A recording [`Injector`] for tests.
#[derive(Debug, Default)]
pub struct RecordingInjector {
    /// The size reported; `None` acts as a closed session.
    pub size: Mutex<Option<(u32, u32)>>,
    /// Every call, as text (`motion 10 20`, `button 272 down`, ...).
    pub calls: Mutex<Vec<String>>,
}

impl RecordingInjector {
    /// Open, with a stream of `size`.
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            size: Mutex::new(Some(size)),
            calls: Mutex::new(Vec::new()),
        }
    }
    /// The calls so far.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn push(&self, s: String) -> Result<(), PortalError> {
        if self
            .size
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            return Err(PortalError::Closed);
        }
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).push(s);
        Ok(())
    }
}

fn ud(p: bool) -> &'static str {
    if p { "down" } else { "up" }
}

impl Injector for RecordingInjector {
    fn stream_size(&self) -> Option<(u32, u32)> {
        *self.size.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn motion(&self, x: f64, y: f64) -> Result<(), PortalError> {
        self.push(format!("motion {x} {y}"))
    }
    fn button(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        self.push(format!("button {code} {}", ud(pressed)))
    }
    fn axis_discrete(&self, axis: u32, steps: i32) -> Result<(), PortalError> {
        self.push(format!("axis {axis} {steps}"))
    }
    fn keycode(&self, code: i32, pressed: bool) -> Result<(), PortalError> {
        self.push(format!("key {code} {}", ud(pressed)))
    }
    fn keysym(&self, sym: i32, pressed: bool) -> Result<(), PortalError> {
        self.push(format!("sym {sym:#x} {}", ud(pressed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gander_core::input::{RecordingSink, SinkRecord};

    fn controller(
        inj: &Arc<RecordingInjector>,
        locked: bool,
    ) -> (InputController, Arc<RecordingSink>) {
        let sink = Arc::new(RecordingSink::default());
        let c = InputController::with_injector(
            InputTarget::new(1, 1),
            Arc::clone(inj) as Arc<dyn Injector>,
            Arc::clone(&sink) as Arc<dyn InputSink>,
            Arc::new(move || locked),
            InputOptions::default(),
        );
        (c, sink)
    }

    #[test]
    fn evdev_codes_and_keysyms() {
        let code = |c: &str| key_for_code(c).and_then(evdev_code);
        assert_eq!(code("KeyA"), Some(30));
        assert_eq!(code("Escape"), Some(1));
        assert_eq!(code("Enter"), Some(28));
        assert_eq!(code("ArrowUp"), Some(103));
        assert_eq!(code("ControlRight"), Some(97));
        assert_eq!(code("NumpadEnter"), Some(96));
        assert_eq!(code("Delete"), Some(111));
        assert_eq!(code("MetaLeft"), Some(125));
        assert_eq!(code("F12"), Some(88));
        assert_eq!(keysym_for('a'), 0x61);
        assert_eq!(keysym_for('é'), 0xE9);
        assert_eq!(keysym_for('€'), 0x0100_20AC);
        assert_eq!(keysym_for('😀'), 0x0101_F600);
    }

    #[test]
    fn locked_refuses_everything() {
        let inj = Arc::new(RecordingInjector::new((800, 600)));
        let (mut c, sink) = controller(&inj, true);
        assert_eq!(c.state(), GateState::Paused(PauseCause::Locked));
        assert_eq!(
            c.handle(ChannelKind::Input, &InputMessage::Move { x: 0.5, y: 0.5 }),
            Err(Refusal::Paused(PauseCause::Locked))
        );
        assert_eq!(c.bring_to_front(), Err(Refusal::Paused(PauseCause::Locked)));
        assert!(inj.calls().is_empty());
        assert_eq!(sink.states(), vec![GateState::Paused(PauseCause::Locked)]);
    }

    #[test]
    fn pointer_keys_text_and_wheel_reach_the_portal() {
        let inj = Arc::new(RecordingInjector::new((800, 600)));
        let (mut c, _sink) = controller(&inj, false);
        // The gate starts in the client pause until the stream says otherwise.
        c.set_client_paused(false);
        assert_eq!(c.state(), GateState::Active);
        c.handle(
            ChannelKind::Control,
            &InputMessage::Down {
                b: MouseButton::Left,
                x: 0.5,
                y: 0.25,
            },
        )
        .unwrap();
        c.handle(
            ChannelKind::Control,
            &InputMessage::Up {
                b: MouseButton::Left,
                x: 2.0,
                y: 0.25,
            },
        )
        .unwrap();
        assert!(matches!(
            c.handle(
                ChannelKind::Control,
                &InputMessage::Down {
                    b: MouseButton::Left,
                    x: 1.5,
                    y: 0.5
                }
            ),
            Err(Refusal::Map(_))
        ));
        c.handle(
            ChannelKind::Control,
            &InputMessage::Scroll {
                dx: 0,
                dy: 60,
                x: 0.5,
                y: 0.5,
            },
        )
        .unwrap();
        c.handle(
            ChannelKind::Control,
            &InputMessage::Scroll {
                dx: 0,
                dy: 60,
                x: 0.5,
                y: 0.5,
            },
        )
        .unwrap();
        c.handle(
            ChannelKind::Control,
            &InputMessage::Key {
                code: "KeyA".into(),
                down: true,
                mods: vec![Modifier::Shift],
            },
        )
        .unwrap();
        c.handle(
            ChannelKind::Control,
            &InputMessage::Key {
                code: "KeyA".into(),
                down: false,
                mods: vec![],
            },
        )
        .unwrap();
        c.handle(
            ChannelKind::Control,
            &InputMessage::Text { s: "é\n".into() },
        )
        .unwrap();
        assert_eq!(
            c.handle(ChannelKind::Input, &InputMessage::Text { s: "x".into() }),
            Err(Refusal::WrongChannel)
        );
        let calls = inj.calls();
        assert_eq!(
            calls,
            vec![
                "motion 400 150",
                "button 272 down",
                "motion 799 150",
                "button 272 up",
                "motion 400 300",
                "motion 400 300",
                "axis 0 -1",
                "key 42 down",
                "key 30 down",
                "key 30 up",
                "key 42 up",
                "sym 0xe9 down",
                "sym 0xe9 up",
                "key 28 down",
                "key 28 up",
            ]
        );
    }

    #[test]
    fn closed_session_is_window_gone_and_releases_nothing_after() {
        let inj = Arc::new(RecordingInjector::new((100, 100)));
        let (mut c, sink) = controller(&inj, false);
        c.set_client_paused(false);
        *inj.size.lock().unwrap() = None;
        assert!(
            c.handle(ChannelKind::Input, &InputMessage::Move { x: 0.1, y: 0.1 })
                .is_err()
        );
        assert_eq!(c.state(), GateState::Paused(PauseCause::FocusLost));
        assert!(sink.records().iter().any(|r| matches!(
            r,
            SinkRecord::State(GateState::Paused(PauseCause::FocusLost))
        )));
    }

    #[test]
    fn tick_stabilises_jitter() {
        assert_eq!(stabilise(Some(1000), 1020), 1000);
        assert_eq!(stabilise(Some(1000), 1100), 1100);
        assert_eq!(stabilise(None, 5), 5);
    }
}
