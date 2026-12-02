// SPDX-License-Identifier: Apache-2.0
//! The Linux [`VideoSource`] (ADR-0009 #6): the portal's PipeWire node, encoded by a
//! `gst-launch-1.0` child, access units read back over a pipe.
//!
//! ```text
//! pipewiresrc name=src fd=3 path=<node> do-timestamp=true keepalive-time=<keepalive ms>
//!   ! videorate max-rate=<fps> ! videoconvert ! videoscale
//!   ! video/x-raw,format=I420|NV12,width=W,height=H,pixel-aspect-ratio=1/1
//!   ! x264enc tune=zerolatency speed-preset=ultrafast ...   (or vah264enc when it works)
//!   ! video/x-h264,profile=constrained-baseline,stream-format=byte-stream,alignment=au
//!   ! rtph264pay ... ! rtpstreampay ! fdsink fd=4
//! ```
//!
//! # How the source rules are met without controlling the encoder
//!
//! `gst-launch-1.0` takes no commands once running, and no GStreamer library is linked into the
//! host, so the encoder's settings are fixed for the life of one child. The child is therefore
//! **restarted** (about 150 ms on the reference machine, a new PipeWire connection from
//! `OpenPipeWireRemote` each time; its first access unit is an IDR with SPS/PPS):
//!
//! - **pause** stops the child; resume starts a new one (nothing is captured or encoded while
//!   paused, as the contract requires);
//! - **keyframe on request**: a pending request restarts the child, at most once per
//!   [`KEY_RESTART_EVERY`]; meanwhile the periodic IDR (every [`GOP_SECONDS`]) may serve it;
//! - **bitrate**: a set point more than [`RATE_STEP`] away from the running one restarts the
//!   child, at most once per [`RATE_RESTART_EVERY`] (the encoder's own rate control holds the
//!   target in between);
//! - **window resize**: the picture is scaled to the size fixed at start (`videoscale` keeps the
//!   aspect with borders), so a resize never breaks the stream; once the new size has been
//!   stable for [`RESIZE_SETTLE`] and gives a different fitted size, the child is restarted at it.
//!   The new size (in the portal's logical pixels) is also handed to the portal session for
//!   pointer mapping.
//! - **keepalive**: `pipewiresrc keepalive-time` repeats the last picture after the keepalive
//!   interval when the window is static (the same rule as on Windows). The repeat is not marked
//!   by GStreamer; a non-IDR access unit of at most [`KEEPALIVE_MAX_BYTES`] counts as a
//!   keepalive in the statistics only.
//!
//! The child is started with `PR_SET_PDEATHSIG` and killed when the source ends, so it never
//! outlives the session. It sees only the portal's PipeWire connection for the shared window.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use tokio::sync::mpsc;

use super::child::{GstChild, gst_launch, va_available, watch_caps};
use super::rtp::{Depacketizer, Rfc4571};
use crate::error::EngineError;
use crate::source::{
    EncodedFrame, SourceControl, SourceEnd, SourceInfo, SourceSpec, VideoSource, fit_size,
};

/// Seconds between periodic IDRs.
pub const GOP_SECONDS: u32 = 4;
/// Keyframe restarts at most this often.
pub const KEY_RESTART_EVERY: Duration = Duration::from_millis(1000);
/// A new bitrate restarts the child when it differs from the running one by more than this share.
pub const RATE_STEP: f64 = 0.3;
/// Bitrate restarts at most this often.
pub const RATE_RESTART_EVERY: Duration = Duration::from_secs(4);
/// A resized window restarts the child after its size held this long.
pub const RESIZE_SETTLE: Duration = Duration::from_millis(600);
/// Non-IDR access units up to this size count as keepalive repeats (statistics).
pub const KEEPALIVE_MAX_BYTES: usize = 96;
/// Children that die on their own this many times within [`FAIL_WINDOW`] end the source.
const MAX_FAILS: usize = 3;
const FAIL_WINDOW: Duration = Duration::from_secs(15);

/// The H.264 encoder element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    /// `x264enc` (software, always present with gst-plugins-ugly).
    X264,
    /// `vah264enc` (VA-API, Intel/AMD GPUs).
    Va,
}

/// Which encoder to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EncoderChoice {
    /// VA-API when a test encode works, else x264.
    #[default]
    Auto,
    /// Always x264.
    X264,
    /// Always VA-API.
    Va,
}

impl EncoderChoice {
    /// The encoder to use on this machine.
    pub fn resolve(self) -> Encoder {
        match self {
            EncoderChoice::X264 => Encoder::X264,
            EncoderChoice::Va => Encoder::Va,
            EncoderChoice::Auto => {
                if va_available() {
                    Encoder::Va
                } else {
                    Encoder::X264
                }
            }
        }
    }
}

impl Encoder {
    /// The element name.
    pub fn name(self) -> &'static str {
        match self {
            Encoder::X264 => "x264enc",
            Encoder::Va => "vah264enc",
        }
    }

    fn raw_format(self) -> &'static str {
        match self {
            Encoder::X264 => "I420",
            Encoder::Va => "NV12",
        }
    }

    fn element(self, kbps: u32, keyint: u32) -> Vec<String> {
        let mut v = vec![self.name().to_owned()];
        match self {
            Encoder::X264 => v.extend([
                "tune=zerolatency".to_owned(),
                "speed-preset=ultrafast".to_owned(),
                format!("key-int-max={keyint}"),
                format!("bitrate={kbps}"),
                "vbv-buf-capacity=300".to_owned(),
                "byte-stream=true".to_owned(),
            ]),
            Encoder::Va => v.extend([
                format!("key-int-max={}", keyint.min(1024)),
                format!("bitrate={kbps}"),
                "rate-control=cbr".to_owned(),
                "b-frames=0".to_owned(),
                "ref-frames=1".to_owned(),
                "cabac=false".to_owned(),
                "target-usage=7".to_owned(),
            ]),
        }
        v
    }
}

/// What the child captures.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CaptureInput {
    /// The portal session registered for `SourceSpec::window.hwnd`
    /// (`gander_win::portal::registry`).
    #[default]
    Portal,
    /// A moving test picture of this size (`videotestsrc pattern=ball`): tests and diagnostics,
    /// no portal and no person needed.
    TestPattern {
        /// Width.
        width: u32,
        /// Height.
        height: u32,
    },
}

/// The Linux capture + encode source (module documentation).
#[derive(Debug, Clone, Default)]
pub struct GstSource {
    /// What to capture.
    pub input: CaptureInput,
    /// Which encoder.
    pub encoder: EncoderChoice,
}

/// Where a child's frames come from (resolved once per session).
#[derive(Clone)]
enum Input {
    Portal(gander_win::portal::PortalSession),
    Test(u32, u32),
}

/// The pipeline arguments (after `gst-launch-1.0 -v`). Public for diagnostics and tests.
pub fn pipeline_args(
    source: &[String],
    fps: u32,
    out: (u32, u32),
    encoder: Encoder,
    kbps: u32,
) -> Vec<String> {
    let mut a: Vec<String> = source.to_vec();
    let s = |x: &str| x.to_owned();
    a.extend([
        s("!"),
        s("videorate"),
        format!("max-rate={}", fps.max(1)),
        s("!"),
        s("videoconvert"),
        s("!"),
        s("videoscale"),
        s("!"),
        format!(
            "video/x-raw,format={},width={},height={},pixel-aspect-ratio=1/1",
            encoder.raw_format(),
            out.0,
            out.1
        ),
        s("!"),
    ]);
    a.extend(encoder.element(kbps, fps.max(1) * GOP_SECONDS));
    a.extend([
        s("!"),
        s("video/x-h264,profile=constrained-baseline,stream-format=byte-stream,alignment=au"),
        s("!"),
        s("rtph264pay"),
        s("mtu=60000"),
        s("config-interval=-1"),
        s("aggregate-mode=none"),
        s("pt=96"),
        s("!"),
        s("rtpstreampay"),
        s("!"),
        s("fdsink"),
        s("fd=4"),
        s("sync=false"),
    ]);
    a
}

fn source_args(input: &Input, keepalive: Duration, fps: u32) -> Vec<String> {
    match input {
        Input::Portal(s) => vec![
            "pipewiresrc".into(),
            "name=src".into(),
            "fd=3".into(),
            format!("path={}", s.node_id()),
            "do-timestamp=true".into(),
            format!("keepalive-time={}", keepalive.as_millis().max(1)),
        ],
        Input::Test(w, h) => vec![
            "videotestsrc".into(),
            "name=src".into(),
            "is-live=true".into(),
            "pattern=ball".into(),
            "!".into(),
            format!(
                "video/x-raw,width={w},height={h},framerate={}/1",
                fps.max(1)
            ),
        ],
    }
}

/// Events of one child.
enum Ev {
    Au(Vec<u8>),
    Caps(u32, u32),
    Eof,
}

struct Running {
    child: GstChild,
    rx: std_mpsc::Receiver<Ev>,
    out: (u32, u32),
    bps: u32,
}

fn start_child(
    input: &Input,
    spec: &SourceSpec,
    out: (u32, u32),
    encoder: Encoder,
    bps: u32,
) -> Result<Running, String> {
    let program = gst_launch().ok_or("gst-launch-1.0 is not installed")?;
    let fd3 = match input {
        Input::Portal(s) => Some(s.open_pipewire_remote().map_err(|e| e.to_string())?),
        Input::Test(..) => None,
    };
    let mut args = vec!["-v".to_owned()];
    args.extend(pipeline_args(
        &source_args(input, spec.keepalive, spec.fps),
        spec.fps,
        out,
        encoder,
        (bps / 1000).max(100),
    ));
    let mut child = GstChild::spawn(&program, &args, fd3, true).map_err(|e| e.to_string())?;
    let (tx, rx) = std_mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        watch_caps(stdout, move |w, h| {
            let _ = tx.send(Ev::Caps(w, h));
        });
    }
    let mut data = child.data.take().ok_or("no data pipe")?;
    std::thread::Builder::new()
        .name("gander-gst-video-read".into())
        .spawn(move || {
            use std::io::Read as _;
            let mut framing = Rfc4571::default();
            let mut depay = Depacketizer::default();
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                match data.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        for p in framing.push(&buf[..n]) {
                            if let Some(au) = depay.push(&p)
                                && tx.send(Ev::Au(au)).is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
            let _ = tx.send(Ev::Eof);
        })
        .map_err(|e| e.to_string())?;
    Ok(Running {
        child,
        rx,
        out,
        bps,
    })
}

/// 100 ns ticks since the first call (the frame-id SEI's capture time).
fn ticks_100ns() -> i64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    (T0.get_or_init(Instant::now).elapsed().as_nanos() / 100) as i64
}

impl VideoSource for GstSource {
    fn start(
        &self,
        spec: &SourceSpec,
        ctl: Arc<SourceControl>,
        out: mpsc::Sender<EncodedFrame>,
    ) -> Result<SourceInfo, EngineError> {
        if gst_launch().is_none() {
            return Err(EngineError::Source(
                "gst-launch-1.0 is not installed".into(),
            ));
        }
        let input = match self.input {
            CaptureInput::Portal => {
                let w = u64::try_from(spec.window.hwnd)
                    .ok()
                    .and_then(gander_win::portal::registry::get)
                    .ok_or_else(|| EngineError::Source("the shared window is gone".into()))?;
                Input::Portal(w.session.clone())
            }
            CaptureInput::TestPattern { width, height } => Input::Test(width, height),
        };
        let src = match &input {
            Input::Portal(s) => s.stream_size(),
            Input::Test(w, h) => (*w, *h),
        };
        let src = if src.0 == 0 || src.1 == 0 {
            (1280, 720)
        } else {
            src
        };
        let encoder = self.encoder.resolve();
        let size = fit_size(src, spec.viewport);
        let spec = spec.clone();
        let info = SourceInfo {
            adapter: match input {
                Input::Portal(_) => "pipewire (portal)".into(),
                Input::Test(..) => "videotestsrc".into(),
            },
            vendor_id: 0,
            encoder: format!("gstreamer {}", encoder.name()),
            width: size.0,
            height: size.1,
        };
        std::thread::Builder::new()
            .name("gander-gst-source".into())
            .spawn(move || run(input, spec, ctl, out, encoder, src))
            .map_err(|e| EngineError::Source(e.to_string()))?;
        Ok(info)
    }
}

/// The source thread (module documentation).
fn run(
    input: Input,
    spec: SourceSpec,
    ctl: Arc<SourceControl>,
    out: mpsc::Sender<EncodedFrame>,
    encoder: Encoder,
    portal_size: (u32, u32),
) {
    let mut running: Option<Running> = None;
    let mut src = portal_size;
    // Portal (logical) pixels per captured pixel, fixed at the first caps (HiDPI scale).
    let mut scale: Option<f64> = None;
    let mut resize: Option<(Instant, (u32, u32))> = None;
    let mut fails: Vec<Instant> = Vec::new();
    let mut last_key_restart = Instant::now() - KEY_RESTART_EVERY;
    let mut last_rate_restart = Instant::now();
    let mut started_once = false;
    let mut frame_id = 0u64;

    let end = |why: SourceEnd, running: Option<Running>| {
        if let Some(r) = running {
            r.child.stop();
        }
        ctl.set_end(why);
    };

    loop {
        if ctl.is_stopping() || out.is_closed() {
            break;
        }
        if let Input::Portal(s) = &input
            && s.is_closed()
        {
            end(SourceEnd::WindowClosed, running.take());
            return;
        }
        if ctl.is_paused() {
            if let Some(r) = running.take() {
                r.child.stop();
            }
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        // Decide whether the running child must be replaced.
        let target = ctl.target_bps.load(Ordering::Acquire).max(100_000);
        let want = fit_size(src, spec.viewport);
        if let Some(r) = &running {
            let age = r.child.started.elapsed();
            let key = ctl.keyframe_pending()
                && age >= Duration::from_millis(300)
                && last_key_restart.elapsed() >= KEY_RESTART_EVERY;
            let rate = (f64::from(target) - f64::from(r.bps)).abs() / f64::from(r.bps.max(1))
                > RATE_STEP
                && last_rate_restart.elapsed() >= RATE_RESTART_EVERY;
            let resized =
                resize.is_some_and(|(t, _)| t.elapsed() >= RESIZE_SETTLE) && want != r.out;
            if key || rate || resized {
                if key {
                    last_key_restart = Instant::now();
                }
                if rate {
                    last_rate_restart = Instant::now();
                }
                if resized {
                    resize = None;
                }
                if let Some(r) = running.take() {
                    r.child.stop();
                }
            }
        }
        if running.is_none() {
            match start_child(&input, &spec, want, encoder, target) {
                Ok(r) => {
                    if started_once {
                        ctl.stats.recreations.fetch_add(1, Ordering::Relaxed);
                    }
                    started_once = true;
                    ctl.stats.applied_bps.store(target, Ordering::Relaxed);
                    running = Some(r);
                }
                Err(e) => {
                    fails.push(Instant::now());
                    fails.retain(|t| t.elapsed() < FAIL_WINDOW);
                    if fails.len() >= MAX_FAILS {
                        end(SourceEnd::Error(e), None);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(300));
                    continue;
                }
            }
        }
        let Some(r) = running.as_mut() else { continue };
        match r.rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Ev::Au(au)) => {
                let key = crate::h264::is_idr(&au);
                if key {
                    ctl.take_keyframe_request();
                }
                let keepalive = !key && au.len() <= KEEPALIVE_MAX_BYTES;
                frame_id += 1;
                let data = if spec.frame_id_sei {
                    crate::h264::insert_sei(&au, &crate::h264::sei_nal(frame_id, ticks_100ns()))
                } else {
                    au
                };
                let s = &ctl.stats;
                if keepalive {
                    s.frames_keepalive.fetch_add(1, Ordering::Relaxed);
                } else {
                    s.frames_new.fetch_add(1, Ordering::Relaxed);
                }
                if key {
                    s.keyframes_out.fetch_add(1, Ordering::Relaxed);
                }
                s.frames_out.fetch_add(1, Ordering::Relaxed);
                let frame = EncodedFrame {
                    data: Bytes::from(data),
                    keyframe: key,
                    keepalive,
                    captured: Instant::now(),
                };
                match out.try_send(frame) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        s.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => break,
                }
            }
            Ok(Ev::Caps(w, h)) => {
                if let Input::Portal(s) = &input {
                    let k = *scale.get_or_insert_with(|| {
                        if portal_size.0 > 0 && w > 0 {
                            f64::from(portal_size.0) / f64::from(w)
                        } else {
                            1.0
                        }
                    });
                    s.set_stream_size(
                        (f64::from(w) * k).round() as u32,
                        (f64::from(h) * k).round() as u32,
                    );
                }
                if (w, h) != src && w > 0 && h > 0 {
                    src = (w, h);
                    resize = Some((Instant::now(), src));
                }
            }
            Ok(Ev::Eof) | Err(std_mpsc::RecvTimeoutError::Disconnected) => {
                let tail = r.child.stderr_tail();
                if let Some(r) = running.take() {
                    r.child.stop();
                }
                if let Input::Portal(s) = &input
                    && s.is_closed()
                {
                    end(SourceEnd::WindowClosed, None);
                    return;
                }
                fails.push(Instant::now());
                fails.retain(|t| t.elapsed() < FAIL_WINDOW);
                tracing::debug!(stderr = %tail, "the encoder child ended; restarting");
                if fails.len() >= MAX_FAILS {
                    end(
                        SourceEnd::Error(format!("the GStreamer pipeline failed: {tail}")),
                        None,
                    );
                    return;
                }
            }
            Err(std_mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    if let Some(r) = running.take() {
        r.child.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_has_no_shell_and_one_element_per_argument() {
        let a = pipeline_args(
            &["videotestsrc".into(), "name=src".into()],
            30,
            (640, 360),
            Encoder::X264,
            1500,
        );
        assert!(a.iter().any(|x| x == "x264enc"));
        assert!(a.iter().any(|x| x == "bitrate=1500"));
        assert!(a.iter().any(|x| x == "key-int-max=120"));
        assert!(a.iter().any(|x| x == "fd=4"));
        assert!(a.contains(
            &"video/x-raw,format=I420,width=640,height=360,pixel-aspect-ratio=1/1".to_owned()
        ));
        let v = pipeline_args(&[], 60, (2, 2), Encoder::Va, 100);
        assert!(v.iter().any(|x| x == "key-int-max=240"));
        assert!(v.iter().any(|x| x.contains("format=NV12")));
    }

    /// x264 output of `videotestsrc` through the same packetiser the source uses, parsed back
    /// with the source's own reader: every frame is one access unit, the first is an IDR.
    #[test]
    fn recorded_stream_parses_into_access_units() {
        let Some(gst) = gst_launch() else {
            eprintln!("gst-launch-1.0 missing: skipped");
            return;
        };
        let mut args: Vec<String> = ["-q", "videotestsrc", "num-buffers=60", "pattern=ball", "!"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.push("video/x-raw,width=320,height=240,framerate=30/1".into());
        let p = pipeline_args(&[], 30, (320, 240), Encoder::X264, 800);
        args.extend(p);
        let mut child = GstChild::spawn(&gst, &args, None, false).unwrap();
        let mut data = child.data.take().unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut data, &mut bytes).unwrap();
        let mut f = Rfc4571::default();
        let mut d = Depacketizer::default();
        let aus: Vec<Vec<u8>> = f.push(&bytes).iter().filter_map(|p| d.push(p)).collect();
        // 60 frames in; `videorate` may repeat the last one at end of stream.
        assert!(
            (60..=61).contains(&aus.len()),
            "{} {}",
            aus.len(),
            child.stderr_tail()
        );
        assert!(
            aus.iter()
                .all(|a| crate::h264::nal_types(a).iter().any(|t| matches!(t, 1 | 5))),
            "every access unit carries a slice"
        );
        assert!(crate::h264::is_idr(&aus[0]));
        let t = crate::h264::nal_types(&aus[0]);
        let first_slice = t.iter().position(|&x| x == 5).unwrap();
        assert!(
            t[..first_slice].contains(&7) && t[..first_slice].contains(&8),
            "SPS/PPS first: {t:?}"
        );
        assert!(
            aus[1..].iter().all(|a| !crate::h264::is_idr(a)),
            "GOP is 120"
        );
    }
}
