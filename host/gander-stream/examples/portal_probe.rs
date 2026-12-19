// SPDX-License-Identifier: Apache-2.0
//! Linux Stream probe for the owner (ADR-0009 #6-#9). Run at the computer:
//!
//! ```text
//! cargo run -p gander-stream --example portal_probe            # versions, lock, idle, encoder
//! cargo run -p gander-stream --example portal_probe -- --share # + the GNOME dialog: pick a
//!                                                              #   window, allow remote control
//! cargo run -p gander-stream --example portal_probe -- --share --input
//!                                                              # + moves the pointer around the
//!                                                              #   window's centre (no clicks)
//! ```
//!
//! With `--share` it captures the picked window for five seconds through the production source
//! (`GstSource`: PipeWire -> GStreamer -> H.264 access units) and prints what came out. Nothing
//! is written to disk and no picture leaves the process.

#[cfg(target_os = "linux")]
fn main() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use gander_stream::WindowTarget;
    use gander_stream::linux::child::va_available;
    use gander_stream::linux::{EncoderChoice, GstSource};
    use gander_stream::source::{SourceControl, SourceSpec, VideoSource};
    use gander_win::portal::{OpenOptions, PortalSession, registry};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let share = args.iter().any(|a| a == "--share");
    let input = args.iter().any(|a| a == "--input");

    match PortalSession::probe() {
        Ok(p) => print!("{p}"),
        Err(e) => println!("portal probe failed: {e}"),
    }
    println!(
        "session state: {:?}",
        gander_win::session::query_session_state()
    );
    println!("idle: {:?}", gander_win::session::idle::idle_duration());
    println!(
        "encoder: {:?} (vah264enc usable: {})",
        EncoderChoice::Auto.resolve(),
        va_available()
    );
    if !share {
        println!("(add --share to open the dialog)");
        return;
    }
    println!(
        "Opening the share dialog on this computer: pick a window and allow remote control (60 s)..."
    );
    let session = match PortalSession::open(&OpenOptions {
        persist: false,
        ..OpenOptions::default()
    }) {
        Ok(s) => s,
        Err(e) => {
            println!("no session: {e}");
            return;
        }
    };
    println!(
        "stream {:?}, devices {}, clipboard {}",
        session.stream(),
        session.devices(),
        session.clipboard_enabled()
    );
    let id = registry::register(session.clone(), 0, "probe".into()).id;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async move {
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let ctl = Arc::new(SourceControl::new(2_000_000));
        let spec = SourceSpec {
            window: WindowTarget {
                hwnd: id as isize,
                title: "probe".into(),
            },
            viewport: (1080, 2280),
            fps: 30,
            initial_bps: 2_000_000,
            keepalive: Duration::from_millis(450),
            frame_id_sei: false,
        };
        let info = {
            let ctl = Arc::clone(&ctl);
            tokio::task::spawn_blocking(move || GstSource::default().start(&spec, ctl, tx))
                .await
                .expect("join")
        };
        println!("source: {info:?}");
        ctl.paused.store(false, std::sync::atomic::Ordering::Release);
        let t = Instant::now();
        let (mut n, mut idr, mut bytes) = (0u64, 0u64, 0usize);
        let mut first = None;
        while t.elapsed() < Duration::from_secs(5) {
            if input {
                let (w, h) = session.stream_size();
                let a = t.elapsed().as_secs_f64() * 2.0;
                let (x, y) = (
                    f64::from(w) / 2.0 + 40.0 * a.cos(),
                    f64::from(h) / 2.0 + 40.0 * a.sin(),
                );
                let _ = session.pointer_motion_absolute(x, y);
            }
            if t.elapsed() > Duration::from_secs(2) && t.elapsed() < Duration::from_millis(2100) {
                ctl.request_keyframe();
            }
            match tokio::time::timeout(Duration::from_millis(50), rx.recv()).await {
                Ok(Some(f)) => {
                    first.get_or_insert(t.elapsed());
                    n += 1;
                    bytes += f.data.len();
                    idr += u64::from(f.keyframe);
                }
                Ok(None) => break,
                Err(_) => {}
            }
        }
        ctl.stop.store(true, std::sync::atomic::Ordering::Release);
        println!(
            "5 s: {n} access units, {idr} IDR, {bytes} bytes, first after {first:?}; stream size now {:?}; end {:?}; recreations {}",
            session.stream_size(),
            ctl.end(),
            ctl.stats.recreations.load(std::sync::atomic::Ordering::Relaxed)
        );
    });
    registry::remove(id);
}

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("portal_probe is a Linux tool");
}

// `build.rs` exports the GPU-selection symbols from every example on Windows; this one uses
// nothing else from the crate there, so keep them linked for `/EXPORT`.
#[cfg(windows)]
#[used]
static GPU_EXPORTS: [&std::sync::atomic::AtomicU32; 2] = [
    &gander_stream::win::optimus::NvOptimusEnablement,
    &gander_stream::win::optimus::AmdPowerXpressRequestHighPerformance,
];
