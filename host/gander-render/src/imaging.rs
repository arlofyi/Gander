// SPDX-License-Identifier: Apache-2.0
//! Linux image decoding: the [`crate::wic`] interface on top of the `image` crate (PNG, JPEG, GIF,
//! BMP, TIFF, WebP), so the RAW, PDF and Office renderers call the same functions on both
//! platforms (`crate::wic` is this module on Linux).
//!
//! Same rules as the Windows path: first frame, EXIF orientation applied (or the container's
//! orientation, for a RAW file's embedded JPEG), the pixel limit checked against the declared
//! size before decoding ([`crate::MAX_SOURCE_PIXELS`]), the decoder's allocation limit, no
//! metadata in the output. Differences, measured against WIC: no ICC to sRGB conversion (the
//! `image` crate has no colour management), no reduced-size JPEG decode (a large photo is decoded
//! in full within the limits, then scaled), and no HEIC/AVIF/JXL (no decoder without new C
//! libraries: those files are "unsupported", as on a Windows machine without the codec packs).

use std::fs::File;

use image::RgbaImage;

use crate::{Rendered, Target, fallback};

/// Decodes the file into a `size` box.
pub fn decode_file(file: &File, size: u32) -> Rendered<RgbaImage> {
    fallback::decode_file(file, size)
}

/// Decodes the file with an explicit output sizing rule.
pub fn decode_file_target(file: &File, target: Target) -> Rendered<RgbaImage> {
    fallback::decode_file_target(file, target)
}

/// Dimensions (after EXIF orientation) of the image, without decoding the pixels.
pub fn frame_size_file(file: &File) -> Rendered<(u32, u32)> {
    fallback::frame_size_file(file)
}

/// Dimensions (after orientation) of an in-memory image; `orientation` overrides its own.
pub fn frame_size_bytes(bytes: &[u8], orientation: Option<u16>) -> Rendered<(u32, u32)> {
    fallback::frame_size_bytes(bytes, orientation)
}

/// Decodes an in-memory image (embedded RAW preview, Office thumbnail, rendered PDF page) into a
/// `size` box; `orientation` overrides the image's own EXIF orientation when given.
pub fn decode_bytes(bytes: &[u8], size: u32, orientation: Option<u16>) -> Rendered<RgbaImage> {
    fallback::decode_bytes_oriented(bytes, Target::Box(size), orientation)
}

/// [`decode_bytes`] with an explicit output sizing rule.
pub fn decode_bytes_target(
    bytes: &[u8],
    target: Target,
    orientation: Option<u16>,
) -> Rendered<RgbaImage> {
    fallback::decode_bytes_oriented(bytes, target, orientation)
}

/// Deep-zoom tile of the image behind `file` (decoded in full, then cut).
pub fn tile_file(file: &File, level: u32, x: u32, y: u32) -> Rendered<RgbaImage> {
    fallback::tile_file(file, level, x, y)
}

/// [`tile_file`] for an in-memory image; `orientation` as in [`decode_bytes`].
pub fn tile_bytes(
    bytes: &[u8],
    orientation: Option<u16>,
    level: u32,
    x: u32,
    y: u32,
) -> Rendered<RgbaImage> {
    fallback::tile_bytes(bytes, orientation, level, x, y)
}
