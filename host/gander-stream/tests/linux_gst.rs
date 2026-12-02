// SPDX-License-Identifier: Apache-2.0
//! The Linux source (ADR-0009 #6) through the real engine: a `gst-launch-1.0` child encoding
//! `videotestsrc` (instead of the portal's PipeWire node, which needs someone at the computer)
//! -> RTP over a pipe -> access units -> webrtc-rs -> the loopback viewer on 127.0.0.1. Frames,
//! the first IDR, PLI-driven IDRs (by restarting the child), pause and resume are checked. There
//! is no decoder on this machine (no FFmpeg), so pictures are counted, not decoded.
//!
//! The portal path is `portal_window_streams` (ignored: run it at the computer with
//! `cargo test -p gander-stream --test linux_gst -- --ignored --nocapture`, then pick any window
//! and allow sharing in the GNOME dialog).

#![cfg(target_os = "linux")]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gander_core::protocol::events::ClientEvent;
use gander_stream::control::ControlMessage;
use gander_stream::linux::child::{gst_launch, va_available};
use gander_stream::linux::{CaptureInput, EncoderChoice, GstSource};
use gander_stream::testing::ViewerOptions;
use gander_stream::{EndReason, SessionState, WindowTarget};

fn window() -> WindowTarget {
    WindowTarget {
        hwnd: 0,
        title: "videotestsrc".into(),
    }
}

fn source(encoder: EncoderChoice) -> Arc<GstSource> {
    Arc::new(GstSource {
        input: CaptureInput::TestPattern {
            width: 640,
            height: 360,
        },
        encoder,
    })
}

async fn run_case(encoder: EncoderChoice) {
    let mut h = harness(test_config(), source(encoder));
    let opts = ViewerOptions {
        auto_pli: false,
        ..ViewerOptions::default()
    };
    let (session, viewer) = connect(&mut h, window(), opts).await;
    let first = until(Duration::from_secs(5), || {
        viewer.stats.frames().iter().any(|f| f.idr)
    })
    .await;
    assert!(first.is_some(), "no IDR from the encoder child");
    tokio::time::sleep(Duration::from_secs(2)).await;
    let frames = viewer.stats.frames();
    println!(
        "{encoder:?}: {} frames, {} IDR in the first seconds; source {:?}",
        frames.len(),
        frames.iter().filter(|f| f.idr).count(),
        session.stats().source
    );
    assert!(frames.len() >= 30, "frames: {}", frames.len());

    // PLI -> the child restarts -> an IDR, at most one restart per second.
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let t = Instant::now();
        viewer.send_pli().await.expect("pli");
        let got = until(Duration::from_secs(3), || {
            viewer.stats.frames().iter().any(|f| f.at > t && f.idr)
        })
        .await;
        println!("PLI -> IDR after {got:?}");
        assert!(got.is_some(), "no IDR after PLI");
    }
    let st = session.stats();
    assert!(st.keyframe_requests.pli >= 2);
    assert!(st.recreations >= 1, "keyframes came from restarts: {st:?}");

    // Pause: nothing is encoded; resume brings frames (and an IDR) back.
    viewer
        .control_send(&ControlMessage::Pause)
        .await
        .expect("pause");
    assert!(
        wait_state(&session, Duration::from_secs(2), |s| matches!(
            s,
            SessionState::Paused(_)
        ))
        .await
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    let n = viewer.stats.frames().len();
    tokio::time::sleep(Duration::from_millis(700)).await;
    let during = viewer.stats.frames().len() - n;
    assert!(during <= 2, "frames while paused: {during}");
    let t = Instant::now();
    assert!(
        h.engine
            .handle_client_event(
                &device(),
                ClientEvent::StreamResume {
                    session: session.id().clone()
                }
            )
            .is_none()
    );
    let back = until(Duration::from_secs(3), || {
        viewer.stats.frames().iter().any(|f| f.at > t && f.idr)
    })
    .await;
    println!("resume -> IDR after {back:?}");
    assert!(back.is_some(), "no IDR after resume");
    session.stop(EndReason::ClientClosed);
    viewer.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn x264_child_streams_through_webrtc() {
    if gst_launch().is_none() {
        eprintln!("gst-launch-1.0 missing: skipped");
        return;
    }
    run_case(EncoderChoice::X264).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn vaapi_child_streams_through_webrtc() {
    if gst_launch().is_none() || !tokio::task::spawn_blocking(va_available).await.unwrap() {
        eprintln!("vah264enc not usable here: skipped");
        return;
    }
    run_case(EncoderChoice::Va).await;
}

/// Live: the portal dialog, then the real window through the engine for five seconds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "shows the portal dialog; needs someone at the computer"]
async fn portal_window_streams() {
    use gander_win::portal::{OpenOptions, PortalSession, registry};
    let s = tokio::task::spawn_blocking(|| {
        PortalSession::open(&OpenOptions {
            persist: false,
            ..OpenOptions::default()
        })
    })
    .await
    .unwrap()
    .expect("portal session");
    let w = registry::register(s, 0, "live".into());
    let mut h = harness(test_config(), Arc::new(GstSource::default()));
    let (session, viewer) = connect(
        &mut h,
        WindowTarget {
            hwnd: w.id as isize,
            title: "live".into(),
        },
        ViewerOptions::default(),
    )
    .await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let frames = viewer.stats.frames();
    println!(
        "portal: {} frames, {} IDR, stats {:?}",
        frames.len(),
        frames.iter().filter(|f| f.idr).count(),
        session.stats()
    );
    assert!(frames.iter().any(|f| f.idr));
    session.stop(EndReason::ClientClosed);
    registry::remove(w.id);
}
