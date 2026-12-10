// SPDX-License-Identifier: Apache-2.0
//! Linux video posters and audio cover art through GStreamer (`crate::shell` is this module on
//! Linux; the Windows shell thumbnail handlers have no direct equivalent).
//!
//! - Video: `gst-video-thumbnailer` (gst-thumbnailers, the freedesktop thumbnailer GNOME uses),
//!   which seeks to a representative frame; when it is not installed, `gst-launch-1.0` decodes
//!   the first frame (`filesrc ! decodebin ! videoconvert ! videoscale ! pngenc snapshot=true`).
//! - Audio: `gst-audio-thumbnailer` (embedded cover art); none when it is not installed.
//!
//! The converters read the worker's own read-only descriptor (`/proc/self/fd/3`: demuxers must
//! seek, so stdin will not do), write PNG to stdout and run inside the worker's containment (see
//! [`crate::tools`]). Missing tools or plugins are "unsupported", as a missing shell handler is on
//! Windows. The generic shell fallback (any registered thumbnail provider) has no Linux
//! counterpart: those files are "unsupported".

use std::fs::File;

use image::RgbaImage;

use crate::tools::{self, FILE_FD, Input};
use crate::{Failure, Rendered, wic};

/// Largest PNG accepted from a thumbnailer.
const MAX_PNG_BYTES: usize = 64 * 1024 * 1024;

/// The file as the converter sees it.
fn input_uri() -> String {
    format!("file:///proc/self/fd/{FILE_FD}")
}

/// A poster frame of the video behind `file`, longest side at most `size`.
pub fn thumb(_file: &File, size: u32) -> Rendered<RgbaImage> {
    let size = size.clamp(16, 4096);
    let args = [
        "--input-uri".to_owned(),
        input_uri(),
        "--output".to_owned(),
        "/dev/stdout".to_owned(),
        "--size".to_owned(),
        size.to_string(),
    ];
    match png_from("gst-video-thumbnailer", &args) {
        Err(Failure::Unsupported(_)) => first_frame(),
        other => other,
    }
    .and_then(|png| wic::decode_bytes(&png, size, Some(1)))
}

/// The cover art embedded in the audio file behind `file`, longest side at most `size`.
pub fn audio_cover(_file: &File, size: u32) -> Rendered<RgbaImage> {
    let size = size.clamp(16, 4096);
    let args = [
        "--input-uri".to_owned(),
        input_uri(),
        "--output".to_owned(),
        "/dev/stdout".to_owned(),
        "--size".to_owned(),
        size.to_string(),
    ];
    png_from("gst-audio-thumbnailer", &args).and_then(|png| wic::decode_bytes(&png, size, Some(1)))
}

/// The first decoded frame at its own size (no thumbnailer installed); the caller scales it.
fn first_frame() -> Rendered<Vec<u8>> {
    let pipeline = format!(
        "filesrc location=/proc/self/fd/{FILE_FD} ! decodebin ! videoconvert ! videoscale ! \
         video/x-raw,format=RGB,pixel-aspect-ratio=1/1 ! pngenc snapshot=true ! fdsink fd=1"
    );
    let args: Vec<String> = std::iter::once("-q".to_owned())
        .chain(pipeline.split_whitespace().map(str::to_owned))
        .collect();
    png_from("gst-launch-1.0", &args)
}

/// Runs a converter and returns the PNG it wrote to stdout.
fn png_from(program: &str, args: &[String]) -> Rendered<Vec<u8>> {
    let out = tools::run(program, args, Input::FileFd, MAX_PNG_BYTES)?;
    if out.overflow {
        return Err(Failure::decode("poster image too large"));
    }
    if out.status.success() && tools::is_png(&out.stdout) {
        return Ok(out.stdout);
    }
    let lower = out.stderr.to_ascii_lowercase();
    if lower.contains("no suitable plugin")
        || lower.contains("missing plugin")
        || lower.contains("no decoder")
        || lower.contains("no element")
        || lower.contains("no video")
        || lower.contains("no cover")
        || lower.contains("no image")
    {
        Err(Failure::unsupported(format!("{program}: no poster")))
    } else if out.stdout.is_empty() {
        // The thumbnailers exit non-zero without output for files they cannot read.
        Err(Failure::Decode(format!(
            "{program} failed ({})",
            out.status
        )))
    } else {
        Err(Failure::decode(format!("{program} produced no image")))
    }
}
