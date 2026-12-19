// SPDX-License-Identifier: Apache-2.0
//! Motion for the host's windows (docs/design/2026-12-19-slate-and-signal.md, section 3.6).
//!
//! Four durations and one curve: micro (hover, press, the toggle knob) 100 ms, component
//! (dropdown, toast, flyout, navigation bar) 160 ms, screen (page change, dialog) 220 ms, ease-out
//! cubic; the only repeating motion is the live dot breathing, 2.4 s.
//!
//! # Rules
//!
//! - **Off unless switched on.** [`enabled`] is false until [`set_enabled`] is called, so tests and
//!   the offscreen renders (`ui::raster`) see the final state of everything and kittest never runs
//!   out of steps. The application turns it on per window session ([`resolve_enabled`]) unless the
//!   owner set `[ui] reduce_motion` or the operating system asks for reduced animation.
//! - **No idle repaint.** [`toward`] asks for a repaint only while its tween is running; a
//!   settled tween costs nothing. [`breathe`] is the one loop and its caller only draws it while
//!   live content is on screen.
//! - **No movement when reduced.** Disabled, every function returns its end state at once.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use egui::{Context, Id};

/// Hover, press, toggle knob: 100 ms.
pub const MICRO: f32 = 0.100;
/// Dropdown, toast, flyout, navigation indicator: 160 ms.
pub const COMPONENT: f32 = 0.160;
/// Page change, dialog: 220 ms.
pub const SCREEN: f32 = 0.220;
/// One breath of the live dot: 2.4 s.
pub const BREATH: f32 = 2.4;

/// How often the breathing animation redraws: about 14 frames a second. A 2.4 s halo does not need
/// more, and every frame of every window that shows it (the pill, the live card, the window's
/// band) costs the integrated GPU a repaint for as long as a stream runs.
pub const BREATH_FRAME: Duration = Duration::from_millis(70);

/// Ease-out cubic: fast at first, settling softly. `t` is clamped to 0..=1.
pub fn cubic_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn switch_id() -> Id {
    Id::new("gander-motion")
}

/// Turns animation on or off for this context.
pub fn set_enabled(ctx: &Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(switch_id(), on));
}

/// Whether animation is on. False when nobody has said so.
pub fn enabled(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(switch_id()))
        .unwrap_or(false)
}

/// One running (or settled) tween, kept in `ctx.data` under the caller's id.
#[derive(Debug, Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
    dur: f32,
}

impl Tween {
    fn settled(at: f32) -> Self {
        Self {
            from: at,
            to: at,
            start: 0.0,
            dur: MICRO,
        }
    }

    /// Progress 0..=1 at `now`.
    fn progress(&self, now: f64) -> f32 {
        if self.dur <= 0.0 {
            return 1.0;
        }
        (((now - self.start) as f32) / self.dur).clamp(0.0, 1.0)
    }

    fn value(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * cubic_out(self.progress(now))
    }
}

/// The value of the tween `id` at `now`, after retargeting it to `target` taking `dur` seconds.
/// Pure (no context), so the unit tests drive it with a fake clock. Returns the value and
/// whether the tween is still running.
fn step(state: Option<Tween>, target: f32, dur: f32, now: f64) -> (Tween, f32, bool) {
    let mut tw = match state {
        // First sight: start settled at the target, nothing to animate.
        None => Tween::settled(target),
        Some(t) => t,
    };
    if (tw.to - target).abs() > f32::EPSILON {
        // A new target: continue from wherever the value is now.
        tw = Tween {
            from: tw.value(now),
            to: target,
            start: now,
            dur,
        };
    }
    let value = tw.value(now);
    let running = tw.progress(now) < 1.0;
    (tw, value, running)
}

/// `target` approached over `dur` seconds with ease-out, remembered under `id`. The first call
/// for an `id` returns `target` (no animation on first sight); a repaint is requested only while
/// the value is still moving. Disabled: always `target`.
pub fn toward(ctx: &Context, id: Id, target: f32, dur: f32) -> f32 {
    if !enabled(ctx) {
        // Keep the state settled so switching motion on later does not jump.
        ctx.data_mut(|d| d.insert_temp(id, Tween::settled(target)));
        return target;
    }
    let now = ctx.input(|i| i.time);
    let before = ctx.data(|d| d.get_temp::<Tween>(id));
    let (tw, value, running) = step(before, target, dur, now);
    ctx.data_mut(|d| d.insert_temp(id, tw));
    if running {
        ctx.request_repaint();
    }
    value
}

/// [`toward`] for a boolean: 0.0 off, 1.0 on (hover, press, a toggle, a selected row).
pub fn flag(ctx: &Context, id: Id, on: bool, dur: f32) -> f32 {
    toward(ctx, id, if on { 1.0 } else { 0.0 }, dur)
}

/// The breathing phase, 0..=1 over [`BREATH`] seconds (a raised cosine, starting and ending at 0).
/// Disabled it is a constant 0.5: the halo stays at mid strength and nothing repaints. Enabled it
/// schedules the next frame itself, so call it only while live content is being drawn.
pub fn breathe(ctx: &Context, id: Id) -> f32 {
    let _ = id; // one global phase keeps every live dot in step; the id documents the caller
    if !enabled(ctx) {
        return 0.5;
    }
    let now = ctx.input(|i| i.time);
    ctx.request_repaint_after(BREATH_FRAME);
    breath_phase(now)
}

fn breath_phase(now: f64) -> f32 {
    let cycle = (now / f64::from(BREATH)).fract() as f32;
    0.5 - 0.5 * (cycle * std::f32::consts::TAU).cos()
}

/// Whether to animate in a window session: not when the owner turned animation off in the
/// configuration, not when the operating system asks for reduced animation. Never waits: the
/// system's answer comes from [`refresh_os_preference`]'s thread and is read from a cache.
pub fn resolve_enabled(config_reduce_motion: bool) -> bool {
    !(config_reduce_motion || os_prefers_reduced())
}

/// What the last system query found: unknown, animations on, animations reduced.
const OS_UNKNOWN: u8 = 0;
const OS_ANIMATED: u8 = 1;
const OS_REDUCED: u8 = 2;

static OS_PREFERENCE: AtomicU8 = AtomicU8::new(OS_UNKNOWN);
static OS_QUERY_RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether the operating system asks for reduced animation, from the last answer of
/// [`refresh_os_preference`] (animated until it has answered: the owner's own setting and a quick
/// first frame matter more than a guess).
pub fn os_prefers_reduced() -> bool {
    OS_PREFERENCE.load(Ordering::Acquire) == OS_REDUCED
}

/// Asks the system again, on a thread of its own, so a slow or missing `gsettings` can never
/// stall a frame, and keeps the answer for [`os_prefers_reduced`]. Call it when the application
/// starts and when a window session opens (a change in the system setting is seen the next time a
/// window opens); at most one query runs at a time.
pub fn refresh_os_preference() {
    if OS_QUERY_RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("gander-os-motion".to_owned())
        .spawn(|| {
            let reduced = query_os();
            OS_PREFERENCE.store(
                if reduced { OS_REDUCED } else { OS_ANIMATED },
                Ordering::Release,
            );
            OS_QUERY_RUNNING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        OS_QUERY_RUNNING.store(false, Ordering::Release);
    }
}

/// Linux: reduced when KDE's `AnimationDurationFactor` is 0 (a plain file read), or GNOME's
/// `enable-animations` is false. Any failure (no `gsettings`, another desktop, no such key) counts
/// as "not reduced". Runs on the query's thread, never on the UI thread.
#[cfg(target_os = "linux")]
fn query_os() -> bool {
    use std::process::{Command, Stdio};
    if kde_animations_off() {
        return true;
    }
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => parse_enable_animations(&String::from_utf8_lossy(&o.stdout)),
        _ => false,
    }
}

/// KDE Plasma stores "Animation speed" as `AnimationDurationFactor` in the `[KDE]` group of
/// `$XDG_CONFIG_HOME/kdeglobals` (the slider's far left, "instant", is 0).
#[cfg(target_os = "linux")]
fn kde_animations_off() -> bool {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")));
    base.and_then(|dir| std::fs::read_to_string(dir.join("kdeglobals")).ok())
        .is_some_and(|text| parse_kde_animation_factor(&text))
}

/// `gsettings get ... enable-animations` prints `true` or `false`; `false` means reduced.
#[cfg(any(target_os = "linux", test))]
fn parse_enable_animations(stdout: &str) -> bool {
    stdout.trim() == "false"
}

/// Whether a `kdeglobals` file turns animation off: `AnimationDurationFactor=0` in `[KDE]`.
/// Other groups' keys of the same name, other values (`0.5`, `1`) and a missing key are "on".
#[cfg(any(target_os = "linux", test))]
fn parse_kde_animation_factor(text: &str) -> bool {
    let mut in_kde = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(group) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_kde = group == "KDE";
        } else if in_kde
            && let Some(value) = line.strip_prefix("AnimationDurationFactor")
            && let Some(value) = value.trim_start().strip_prefix('=')
        {
            return value.trim().parse::<f64>().is_ok_and(|v| v <= 0.0);
        }
    }
    false
}

/// Windows: `SPI_GETCLIENTAREAANIMATION` is the "Show animations in Windows" switch. Compiled
/// only on Windows (CI builds it; it cannot be run on the Linux development machine).
#[cfg(windows)]
fn query_os() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes exactly one BOOL (an i32) through pvParam, which
    // points at a live local; uiParam and fWinIni are unused for a read.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&raw mut on).cast::<core::ffi::c_void>(),
            0,
        )
    };
    ok != 0 && on == 0
}

#[cfg(not(any(target_os = "linux", windows)))]
fn query_os() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one pass of `ctx` at `time` seconds and returns what `f` produced and whether the pass
    /// asked for another frame.
    fn pass<R>(ctx: &Context, time: f64, f: impl FnOnce(&Context) -> R) -> (R, bool) {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = None;
        let mut f = Some(f);
        let full = ctx.run(input, |ctx| {
            if let Some(f) = f.take() {
                out = Some(f(ctx));
            }
        });
        let again = full
            .viewport_output
            .values()
            .any(|v| v.repaint_delay < Duration::from_secs(1));

        (out.expect("the closure ran"), again)
    }

    /// Whether passes at `time` stop asking for repaints within two extra passes. egui itself
    /// runs one more pass after a pass that asked for one, so "settled" means quiet by the
    /// third pass at the same time, never a request that keeps coming.
    fn settles(ctx: &Context, time: f64, f: impl Fn(&Context)) -> bool {
        (0..3).any(|_| !pass(ctx, time, |c| f(c)).1)
    }

    /// A context that has run a few passes, so egui's own start-up repaints are over.
    fn warm() -> Context {
        let ctx = Context::default();
        for i in 0..4 {
            let _ = pass(&ctx, f64::from(i) * 0.01, |_| ());
        }
        ctx
    }

    #[test]
    fn the_curve_is_ease_out_and_bounded() {
        assert_eq!(cubic_out(0.0), 0.0);
        assert_eq!(cubic_out(1.0), 1.0);
        assert_eq!(cubic_out(-3.0), 0.0);
        assert_eq!(cubic_out(7.0), 1.0);
        // Fast first: more than half the way after a quarter of the time, never going back.
        assert!(cubic_out(0.25) > 0.5);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = cubic_out(i as f32 / 100.0);
            assert!(v >= last);
            last = v;
        }
    }

    #[test]
    fn the_durations_are_the_spec_tokens() {
        assert_eq!(
            [MICRO, COMPONENT, SCREEN, BREATH],
            [0.100, 0.160, 0.220, 2.4]
        );
    }

    #[test]
    fn motion_is_off_until_it_is_turned_on() {
        let ctx = Context::default();
        assert!(!enabled(&ctx));
        set_enabled(&ctx, true);
        assert!(enabled(&ctx));
        set_enabled(&ctx, false);
        assert!(!enabled(&ctx));
    }

    #[test]
    fn disabled_returns_the_target_at_once_and_never_repaints() {
        let ctx = warm();
        let id = Id::new("t");
        let (a, again_a) = pass(&ctx, 1.0, |c| toward(c, id, 0.0, MICRO));
        let (b, again_b) = pass(&ctx, 1.01, |c| toward(c, id, 1.0, MICRO));
        assert_eq!((a, b), (0.0, 1.0));
        assert!(
            !again_a && !again_b,
            "an animation repainted while disabled"
        );
        let (v, again) = pass(&ctx, 1.02, |c| breathe(c, id));
        assert_eq!(v, 0.5, "breathing is a constant when disabled");
        assert!(!again);
    }

    #[test]
    fn first_sight_returns_the_target_without_animating() {
        let ctx = warm();
        set_enabled(&ctx, true);
        let id = Id::new("first");
        let (v, again) = pass(&ctx, 10.0, |c| toward(c, id, 1.0, COMPONENT));
        assert_eq!(v, 1.0);
        assert!(!again, "a settled value must not ask for a repaint");
    }

    #[test]
    fn a_tween_runs_for_its_duration_then_settles_and_stops_repainting() {
        let ctx = warm();
        set_enabled(&ctx, true);
        let id = Id::new("run");
        let (_, _) = pass(&ctx, 5.0, |c| toward(c, id, 0.0, COMPONENT));
        // The target changes at t = 6.0.
        let (start, again) = pass(&ctx, 6.0, |c| toward(c, id, 1.0, COMPONENT));
        assert_eq!(start, 0.0);
        assert!(again, "a running tween asks for the next frame");
        let (mid, again) = pass(&ctx, 6.0 + f64::from(COMPONENT) / 2.0, |c| {
            toward(c, id, 1.0, COMPONENT)
        });
        assert!(
            mid > 0.5 && mid < 1.0,
            "ease-out is past half at half time: {mid}"
        );
        assert!(again);
        let t_end = 6.0 + f64::from(COMPONENT) + 0.001;
        let (end, _) = pass(&ctx, t_end, |c| toward(c, id, 1.0, COMPONENT));
        assert_eq!(end, 1.0);
        assert!(
            settles(&ctx, t_end, |c| {
                toward(c, id, 1.0, COMPONENT);
            }),
            "a settled tween stops repainting"
        );
        let (after, again) = pass(&ctx, 20.0, |c| toward(c, id, 1.0, COMPONENT));
        assert_eq!(after, 1.0);
        assert!(!again, "nothing repaints while idle");
    }

    #[test]
    fn retargeting_mid_flight_continues_from_the_current_value() {
        let ctx = warm();
        set_enabled(&ctx, true);
        let id = Id::new("retarget");
        let (_, _) = pass(&ctx, 1.0, |c| toward(c, id, 0.0, COMPONENT));
        let (_, _) = pass(&ctx, 2.0, |c| toward(c, id, 1.0, COMPONENT));
        let (up, _) = pass(&ctx, 2.0 + f64::from(COMPONENT) / 2.0, |c| {
            toward(c, id, 1.0, COMPONENT)
        });
        // Reverse half way up: the value starts from `up`, not from 0 or 1.
        let (turn, again) = pass(&ctx, 2.0 + f64::from(COMPONENT) / 2.0, |c| {
            toward(c, id, 0.0, COMPONENT)
        });
        assert!((turn - up).abs() < 1e-4, "{turn} vs {up}");
        assert!(again);
    }

    #[test]
    fn flag_is_a_tween_between_zero_and_one() {
        let ctx = warm();
        set_enabled(&ctx, true);
        let id = Id::new("flag");
        let (off, _) = pass(&ctx, 1.0, |c| flag(c, id, false, MICRO));
        let (turning, again) = pass(&ctx, 1.5, |c| flag(c, id, true, MICRO));
        let t_end = 1.5 + f64::from(MICRO) + 0.001;
        let (on, _) = pass(&ctx, t_end, |c| flag(c, id, true, MICRO));
        assert_eq!((off, turning, on), (0.0, 0.0, 1.0));
        assert!(again, "the change asks for the next frame");
        assert!(settles(&ctx, t_end, |c| {
            flag(c, id, true, MICRO);
        }));
    }

    #[test]
    fn breathing_cycles_in_2_4_seconds_and_repaints_only_while_asked() {
        // The phase is 0 at the start of a breath, 1 at half way, 0 again after 2.4 s.
        assert!(breath_phase(0.0).abs() < 1e-6);
        assert!((breath_phase(1.2) - 1.0).abs() < 1e-6);
        assert!(breath_phase(2.4).abs() < 1e-5);
        assert!((breath_phase(2.4 * 7.0 + 0.6) - breath_phase(0.6)).abs() < 1e-4);
        let ctx = warm();
        set_enabled(&ctx, true);
        let id = Id::new("breath");
        let (v, again) = pass(&ctx, 1.2, |c| breathe(c, id));
        assert!((v - 1.0).abs() < 1e-3);
        assert!(again, "the live dot keeps the next frame coming");
        // A pass that never calls it (no live content) schedules nothing.
        let (_, again) = pass(&ctx, 1.3, |_| ());
        assert!(!again);
    }

    #[test]
    fn the_os_setting_is_read_from_gsettings_text() {
        assert!(parse_enable_animations("false\n"));
        assert!(!parse_enable_animations("true\n"));
        assert!(!parse_enable_animations(""));
        assert!(!parse_enable_animations("error"));
    }

    #[test]
    fn kde_turns_animation_off_with_a_factor_of_zero() {
        assert!(parse_kde_animation_factor(
            "[KDE]\nAnimationDurationFactor=0\n"
        ));
        assert!(parse_kde_animation_factor(
            "[General]\nColorScheme=Breeze\n\n[KDE]\nSingleClick=false\nAnimationDurationFactor = 0.0\n"
        ));
        // Slower or faster is still animation; no key is the default.
        assert!(!parse_kde_animation_factor(
            "[KDE]\nAnimationDurationFactor=0.5\n"
        ));
        assert!(!parse_kde_animation_factor(
            "[KDE]\nAnimationDurationFactor=1\n"
        ));
        assert!(!parse_kde_animation_factor("[KDE]\nSingleClick=false\n"));
        assert!(!parse_kde_animation_factor(""));
        // The same key in another group is not KDE's setting.
        assert!(!parse_kde_animation_factor(
            "[Other]\nAnimationDurationFactor=0\n"
        ));
        assert!(!parse_kde_animation_factor(
            "[KDE]\nAnimationDurationFactor=fast\n"
        ));
    }

    #[test]
    fn the_configuration_alone_can_turn_motion_off() {
        assert!(!resolve_enabled(true));
    }

    #[test]
    fn asking_the_system_never_blocks_and_never_runs_twice_at_once() {
        // Returns at once even when the query is slow; a second call while one runs is a no-op.
        let started = std::time::Instant::now();
        refresh_os_preference();
        refresh_os_preference();
        assert!(started.elapsed() < Duration::from_millis(200));
        // Whatever the machine says, the cache answers without waiting.
        let _ = os_prefers_reduced();
    }

    #[test]
    fn the_breathing_is_about_fourteen_frames_a_second() {
        assert!(
            BREATH_FRAME >= Duration::from_millis(66),
            "{BREATH_FRAME:?}"
        );
        assert!(
            BREATH_FRAME <= Duration::from_millis(84),
            "{BREATH_FRAME:?}"
        );
    }
}
