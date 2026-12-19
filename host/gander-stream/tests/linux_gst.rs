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

// The suite is Linux only, but this test executable is still built on Windows, where
// `build.rs` exports the GPU-selection symbols from every test: the static below keeps them
// linked so `/EXPORT` finds them.
#[cfg(target_os = "linux")]
mod common;
#[cfg(target_os = "linux")]
#[path = "linux_gst/suite.rs"]
mod suite;

#[cfg(windows)]
#[used]
static GPU_EXPORTS: [&std::sync::atomic::AtomicU32; 2] = [
    &gander_stream::win::optimus::NvOptimusEnablement,
    &gander_stream::win::optimus::AmdPowerXpressRequestHighPerformance,
];
