// SPDX-License-Identifier: Apache-2.0
//! The Linux [`AudioSource`] (ADR-0009 #8): the PipeWire playback streams of the process tree
//! Gander started for the shared window, captured by a `gst-launch-1.0` child as 48 kHz S16
//! stereo and encoded with the same Opus framer as on Windows.
//!
//! # Which streams
//!
//! `pw-dump` lists the graph. A playback stream is a node with `media.class =
//! Stream/Output/Audio`; its owner is the PipeWire client it belongs to, whose process id is the
//! server's own `pipewire.sec.pid` (from the socket credentials; the client-declared
//! `application.process.id` only when the server did not record one). Only nodes whose owner is
//! the started process or one of its descendants (`/proc`) are captured. Never the system mix,
//! never a device, never a microphone:
//!
//! - every branch is `pipewiresrc target-object=<serial>` with `node.dont-fallback=true` and
//!   `node.dont-reconnect=true`, so a stream that goes away ends the branch instead of falling
//!   back to the default source (measured 2026-12-02: a missing target fails with "defined target
//!   not found");
//! - after each start the links into Gander's capture nodes are checked against the chosen nodes;
//!   anything else stops the capture.
//!
//! An application that hands the file to an instance that was already running (single-instance
//! apps) leaves no stream in the tree: that session has no audio (`unavailable` is not reported:
//! the tree may start playing later, so the source keeps looking every 2 s while active).
//!
//! While active and nothing is captured (silence, no stream yet), the packet clock is kept level
//! with silence ([`SilencePad`]), as on Windows.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use super::child::{GstChild, gst_launch, pw_dump};
use crate::audio::{
    AudioControl, AudioInfo, AudioPacket, AudioSource, AudioUnavailable, CHANNELS, OpusFramer,
    SilencePad, deliver,
};
use crate::source::WindowTarget;

/// How often the graph is re-read while active.
pub const RESCAN: Duration = Duration::from_secs(2);

/// The production [`AudioSource`] on Linux (module documentation).
#[derive(Debug, Clone, Default)]
pub struct PipeWireAudio;

/// One playback stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppStream {
    /// Node id.
    pub id: u64,
    /// `object.serial` (what `target-object` takes).
    pub serial: u64,
}

fn num(v: Option<&serde_json::Value>) -> Option<u64> {
    let v = v?;
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn props(o: &serde_json::Value) -> Option<&serde_json::Map<String, serde_json::Value>> {
    o.get("info")?.get("props")?.as_object()
}

fn of_type<'a>(
    dump: &'a serde_json::Value,
    t: &'a str,
) -> impl Iterator<Item = &'a serde_json::Value> {
    dump.as_array()
        .into_iter()
        .flatten()
        .filter(move |o| o.get("type").and_then(|x| x.as_str()) == Some(t))
}

/// The process id of every client (server-recorded first).
fn client_pids(dump: &serde_json::Value) -> std::collections::HashMap<u64, u32> {
    of_type(dump, "PipeWire:Interface:Client")
        .filter_map(|c| {
            let id = c.get("id")?.as_u64()?;
            let p = props(c)?;
            let pid =
                num(p.get("pipewire.sec.pid")).or_else(|| num(p.get("application.process.id")))?;
            Some((id, u32::try_from(pid).ok()?))
        })
        .collect()
}

/// The `media.class` nodes owned by a process in `pids`.
fn nodes_of(dump: &serde_json::Value, class: &str, pids: &BTreeSet<u32>) -> Vec<AppStream> {
    let clients = client_pids(dump);
    let mut v: Vec<AppStream> = of_type(dump, "PipeWire:Interface:Node")
        .filter_map(|n| {
            let p = props(n)?;
            if p.get("media.class")?.as_str()? != class {
                return None;
            }
            let owner = clients.get(&num(p.get("client.id"))?)?;
            pids.contains(owner).then_some(AppStream {
                id: n.get("id")?.as_u64()?,
                serial: num(p.get("object.serial"))?,
            })
        })
        .collect();
    v.sort();
    v
}

/// The playback streams of the processes in `pids` (module documentation).
pub fn app_streams(dump: &serde_json::Value, pids: &BTreeSet<u32>) -> Vec<AppStream> {
    nodes_of(dump, "Stream/Output/Audio", pids)
}

/// True when every link into a capture node of `capture_pid` comes from one of `allowed`.
pub fn links_ok(dump: &serde_json::Value, capture_pid: u32, allowed: &[AppStream]) -> bool {
    let ours: BTreeSet<u64> = nodes_of(dump, "Stream/Input/Audio", &BTreeSet::from([capture_pid]))
        .into_iter()
        .map(|s| s.id)
        .collect();
    let allowed: BTreeSet<u64> = allowed.iter().map(|s| s.id).collect();
    of_type(dump, "PipeWire:Interface:Link").all(|l| {
        let info = l.get("info");
        let input = num(info.and_then(|i| i.get("input-node-id")));
        let output = num(info.and_then(|i| i.get("output-node-id")));
        match (input, output) {
            (Some(i), Some(o)) if ours.contains(&i) => allowed.contains(&o),
            _ => true,
        }
    })
}

fn read_dump() -> Option<serde_json::Value> {
    let out = std::process::Command::new(pw_dump()?)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// The pipeline for `streams` (an `audiomixer` when there are several).
pub fn audio_args(streams: &[AppStream]) -> Vec<String> {
    let s = |x: &str| x.to_owned();
    let branch = |st: &AppStream| {
        vec![
            s("pipewiresrc"),
            format!("target-object={}", st.serial),
            s(
                "stream-properties=props,node.dont-fallback=true,node.dont-reconnect=true,media.role=Production",
            ),
            s("do-timestamp=true"),
            s("!"),
            s("audioconvert"),
            s("!"),
            s("audioresample"),
        ]
    };
    let tail = vec![
        s("!"),
        s("audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved"),
        s("!"),
        s("fdsink"),
        s("fd=4"),
        s("sync=false"),
    ];
    let mut a = vec![s("-q")];
    if let [one] = streams {
        a.extend(branch(one));
        a.extend(tail);
    } else {
        a.extend([s("audiomixer"), s("name=mix")]);
        a.extend(tail);
        for st in streams {
            a.extend(branch(st));
            a.extend([s("!"), s("queue"), s("!"), s("mix.")]);
        }
    }
    a
}

struct Capture {
    child: GstChild,
    rx: std_mpsc::Receiver<Vec<u8>>,
    streams: Vec<AppStream>,
    verified: bool,
}

fn start_capture(streams: &[AppStream]) -> Option<Capture> {
    let program = gst_launch()?;
    let mut child = GstChild::spawn(&program, &audio_args(streams), None, false).ok()?;
    let mut data = child.data.take()?;
    let (tx, rx) = std_mpsc::channel();
    std::thread::Builder::new()
        .name("gander-gst-audio-read".into())
        .spawn(move || {
            use std::io::Read as _;
            let mut buf = vec![0u8; 16 * 1024];
            while let Ok(n) = data.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some(Capture {
        child,
        rx,
        streams: streams.to_vec(),
        verified: false,
    })
}

impl AudioSource for PipeWireAudio {
    fn start(
        &self,
        window: &WindowTarget,
        ctl: Arc<AudioControl>,
        tx: mpsc::Sender<AudioPacket>,
    ) -> Result<AudioInfo, AudioUnavailable> {
        let w = u64::try_from(window.hwnd)
            .ok()
            .and_then(gander_win::portal::registry::get)
            .ok_or_else(|| AudioUnavailable("the shared window is gone".into()))?;
        let root = w.pid;
        if root == 0 {
            return Err(AudioUnavailable(
                "no process was started for this window".into(),
            ));
        }
        if root == std::process::id() {
            return Err(AudioUnavailable(
                "refusing to capture the host itself".into(),
            ));
        }
        if gst_launch().is_none() || pw_dump().is_none() {
            return Err(AudioUnavailable(
                "GStreamer or pw-dump is not installed".into(),
            ));
        }
        let framer = OpusFramer::new()?;
        std::thread::Builder::new()
            .name("gander-pw-audio".into())
            .spawn(move || run(root, ctl, tx, framer))
            .map_err(|e| AudioUnavailable(e.to_string()))?;
        Ok(AudioInfo {
            process_id: root,
            description: "PipeWire playback streams of the launched process tree".into(),
        })
    }
}

fn tree(root: u32) -> BTreeSet<u32> {
    let mut t =
        gander_core::launch::discovery::descendants(root, &gander_win::launch::process_parents());
    t.insert(root);
    t
}

fn run(root: u32, ctl: Arc<AudioControl>, tx: mpsc::Sender<AudioPacket>, mut framer: OpusFramer) {
    let mut cap: Option<Capture> = None;
    let mut pad: Option<SilencePad> = None;
    let mut scanned: Option<Instant> = None;
    let mut rest: Vec<u8> = Vec::new();
    while !ctl.is_stopped() && !tx.is_closed() {
        if !ctl.is_active() {
            if let Some(c) = cap.take() {
                c.child.stop();
            }
            pad = None;
            rest.clear();
            framer.reset();
            ctl.wait(Duration::from_millis(500));
            continue;
        }
        let p = pad.get_or_insert_with(|| {
            ctl.stats.starts.fetch_add(1, Ordering::Relaxed);
            scanned = None;
            SilencePad::new(Instant::now())
        });
        if scanned.is_none_or(|t| t.elapsed() >= RESCAN) {
            scanned = Some(Instant::now());
            if let Some(dump) = read_dump() {
                let streams = app_streams(&dump, &tree(root));
                if let Some(c) = cap.as_mut()
                    && !c.verified
                    && c.child.started.elapsed() >= Duration::from_millis(500)
                {
                    if links_ok(&dump, c.child.pid(), &c.streams) {
                        c.verified = true;
                    } else {
                        tracing::warn!("audio capture linked to an unexpected node: stopped");
                        if let Some(c) = cap.take() {
                            c.child.stop();
                        }
                    }
                }
                let changed = cap
                    .as_ref()
                    .map_or(!streams.is_empty(), |c| c.streams != streams);
                if changed {
                    if let Some(c) = cap.take() {
                        c.child.stop();
                    }
                    rest.clear();
                    if !streams.is_empty() {
                        cap = start_capture(&streams);
                    }
                }
            }
        }
        let mut got = false;
        if let Some(c) = cap.as_mut() {
            match c.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(bytes) => {
                    got = true;
                    rest.extend_from_slice(&bytes);
                    let whole = rest.len() / (2 * CHANNELS) * (2 * CHANNELS);
                    let pcm: Vec<f32> = rest[..whole]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
                        .collect();
                    rest.drain(..whole);
                    let frames = (pcm.len() / CHANNELS) as u64;
                    ctl.stats
                        .frames_captured
                        .fetch_add(frames, Ordering::Relaxed);
                    p.delivered(frames);
                    if !deliver(&ctl, &tx, framer.push(&pcm)) {
                        break;
                    }
                }
                Err(std_mpsc::RecvTimeoutError::Timeout) => {}
                Err(std_mpsc::RecvTimeoutError::Disconnected) => {
                    // The stream went away (dont-reconnect): look again at the next scan.
                    if let Some(c) = cap.take() {
                        c.child.stop();
                    }
                    scanned = None;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(20));
        }
        if !got {
            let n = p.pad(Instant::now());
            if n > 0 {
                ctl.stats.frames_padded.fetch_add(n, Ordering::Relaxed);
                if !deliver(&ctl, &tx, framer.push_silence(n as usize)) {
                    break;
                }
            }
        }
    }
    if let Some(c) = cap.take() {
        c.child.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dump() -> serde_json::Value {
        json!([
            {"id": 30, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": 100, "application.process.id": 1}}},
            {"id": 31, "type": "PipeWire:Interface:Client", "info": {"props": {"application.process.id": "200"}}},
            {"id": 32, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": 999}}},
            {"id": 33, "type": "PipeWire:Interface:Client", "info": {"props": {"pipewire.sec.pid": 4242}}},
            {"id": 40, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "client.id": 30, "object.serial": 140}}},
            {"id": 41, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "client.id": 31, "object.serial": "141"}}},
            {"id": 42, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "client.id": 32, "object.serial": 142}}},
            {"id": 43, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Source", "client.id": 30, "object.serial": 143}}},
            {"id": 50, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Input/Audio", "client.id": 33, "object.serial": 150}}},
            {"id": 60, "type": "PipeWire:Interface:Link", "info": {"output-node-id": 40, "input-node-id": 50}},
            {"id": 61, "type": "PipeWire:Interface:Link", "info": {"output-node-id": 42, "input-node-id": 1}}
        ])
    }

    #[test]
    fn only_the_trees_playback_streams_are_chosen() {
        let d = dump();
        // Client 30 declares pid 1 but the server recorded 100: the server wins.
        assert_eq!(
            app_streams(&d, &BTreeSet::from([100, 200])),
            vec![
                AppStream {
                    id: 40,
                    serial: 140
                },
                AppStream {
                    id: 41,
                    serial: 141
                }
            ]
        );
        assert!(app_streams(&d, &BTreeSet::from([1])).is_empty());
        assert!(app_streams(&d, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn links_into_the_capture_are_checked() {
        let d = dump();
        let ok = [AppStream {
            id: 40,
            serial: 140,
        }];
        assert!(links_ok(&d, 4242, &ok));
        assert!(!links_ok(
            &d,
            4242,
            &[AppStream {
                id: 41,
                serial: 141
            }]
        ));
    }

    #[test]
    fn pipelines_never_fall_back() {
        let one = audio_args(&[AppStream { id: 1, serial: 7 }]);
        assert!(one.contains(&"target-object=7".to_owned()));
        assert!(one.iter().any(|a| a.contains("node.dont-fallback=true")));
        assert!(!one.iter().any(|a| a == "audiomixer"));
        let two = audio_args(&[
            AppStream { id: 1, serial: 7 },
            AppStream { id: 2, serial: 8 },
        ]);
        assert_eq!(
            two.iter()
                .filter(|a| a.starts_with("target-object="))
                .count(),
            2
        );
        assert!(two.iter().any(|a| a == "audiomixer"));
    }

    #[test]
    fn this_machine_has_a_readable_graph() {
        if pw_dump().is_none() {
            eprintln!("pw-dump missing: skipped");
            return;
        }
        let Some(d) = read_dump() else {
            eprintln!("no PipeWire session: skipped");
            return;
        };
        // Our own test process plays nothing.
        assert!(app_streams(&d, &BTreeSet::from([std::process::id()])).is_empty());
    }
}
