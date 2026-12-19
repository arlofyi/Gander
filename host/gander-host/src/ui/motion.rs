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

use std::sync::OnceLock;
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

/// How often the breathing animation redraws (about 30 frames a second is plenty for a halo).
const BREATH_FRAME: Duration = Duration::from_millis(33);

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
/// configuration, not when the operating system asks for reduced animation.
pub fn resolve_enabled(config_reduce_motion: bool) -> bool {
    !(config_reduce_motion || os_prefers_reduced())
}

/// Whether the operating system asks for reduced animation (read once per process).
pub fn os_prefers_reduced() -> bool {
    static REDUCED: OnceLock<bool> = OnceLock::new();
    *REDUCED.get_or_init(query_os)
}

/// Linux: GNOME's `enable-animations` is false when animation is off. Any failure (no
/// `gsettings`, another desktop, no such key) counts as "not reduced".
#[cfg(target_os = "linux")]
fn query_os() -> bool {
    use std::process::{Command, Stdio};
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

/// `gsettings get ... enable-animations` prints `true` or `false`; `false` means reduced.
#[cfg(any(target_os = "linux", test))]
fn parse_enable_animations(stdout: &str) -> bool {
    stdout.trim() == "false"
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
    fn the_configuration_alone_can_turn_motion_off() {
        assert!(!resolve_enabled(true));
    }
}
