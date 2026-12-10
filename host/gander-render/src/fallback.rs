// SPDX-License-Identifier: Apache-2.0
//! `image` crate decoding for formats WIC lacks on this machine. Bounded by explicit decoder
//! limits on top of the worker's job-object memory cap.

use std::fs::File;
use std::io::Cursor;

use gander_core::tiles::Pyramid;
use gander_win::render::job::TILE_OUT_OF_RANGE_MSG;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};

use crate::{Failure, MAX_SOURCE_PIXELS, Rendered, Target, read_all};

/// Allocation limit for the `image` crate decoder.
const MAX_ALLOC: u64 = 384 * 1024 * 1024;

/// Decodes `file` with the `image` crate into a `size` box.
pub fn decode_file(file: &File, size: u32) -> Rendered<RgbaImage> {
    decode_file_target(file, Target::Box(size))
}

/// Decodes `file` with the `image` crate.
pub fn decode_file_target(file: &File, target: Target) -> Rendered<RgbaImage> {
    let bytes = read_all(file)?;
    decode_bytes(&bytes, target)
}

/// Dimensions (after orientation) of an image the `image` crate can read, without decoding the
/// pixels.
pub fn frame_size_file(file: &File) -> Rendered<(u32, u32)> {
    let bytes = read_all(file)?;
    frame_size_bytes(&bytes, None)
}

/// Dimensions (after orientation) of an in-memory image without decoding the pixels;
/// `orientation` overrides the image's own EXIF orientation when given.
pub fn frame_size_bytes(bytes: &[u8], orientation: Option<u16>) -> Rendered<(u32, u32)> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(Failure::decode)?;
    if reader.format().is_none() {
        return Err(Failure::unsupported("unknown image format"));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(map_err)?;
    let (w, h) = decoder.dimensions();
    let exif = match orientation {
        Some(o) => o,
        None => u16::from(decoder.orientation().map_err(map_err)?.to_exif()),
    };
    let swapped = (5..=8).contains(&exif);
    Ok(if swapped { (h, w) } else { (w, h) })
}

/// Decodes in-memory bytes with the `image` crate, applying EXIF orientation.
pub fn decode_bytes(bytes: &[u8], target: Target) -> Rendered<RgbaImage> {
    decode_bytes_oriented(bytes, target, None)
}

/// [`decode_bytes`] with `orientation` overriding the image's own EXIF orientation when given
/// (a RAW container keeps the orientation of its embedded JPEG in its own IFD0).
pub fn decode_bytes_oriented(
    bytes: &[u8],
    target: Target,
    orientation: Option<u16>,
) -> Rendered<RgbaImage> {
    let img = decode_oriented(bytes, orientation)?;
    let (tw, th) = target.fit(img.width(), img.height());
    Ok(if (tw, th) == (img.width(), img.height()) {
        img.into_rgba8()
    } else {
        // Scaled in the decoded layout (RGB for a photo), converted to RGBA only when small: a
        // 50 MP JPEG then needs its 150 MB of RGB once, not that plus 200 MB of RGBA.
        img.thumbnail_exact(tw, th).into_rgba8()
    })
}

/// Deep-zoom tile `(level, x, y)` of the image behind `file`. The `image` crate has no region
/// decode, so the whole image is decoded (within the decoder limits) and the tile cut from it:
/// only for formats WIC cannot read.
pub fn tile_file(file: &File, level: u32, x: u32, y: u32) -> Rendered<RgbaImage> {
    let bytes = read_all(file)?;
    tile_bytes(&bytes, None, level, x, y)
}

/// [`tile_file`] for an in-memory image; `orientation` as in [`decode_bytes_oriented`].
pub fn tile_bytes(
    bytes: &[u8],
    orientation: Option<u16>,
    level: u32,
    x: u32,
    y: u32,
) -> Rendered<RgbaImage> {
    let img = decode_oriented(bytes, orientation)?;
    let pyramid = Pyramid::new(img.width(), img.height())
        .ok_or_else(|| Failure::unsupported("image too large to tile"))?;
    let tile = pyramid
        .tile(level, x, y)
        .ok_or_else(|| Failure::decode(TILE_OUT_OF_RANGE_MSG))?;
    // Cut and scaled in the decoded layout; only the tile becomes RGBA.
    let area = img.crop_imm(tile.src_x, tile.src_y, tile.src_width, tile.src_height);
    Ok(
        if (area.width(), area.height()) == (tile.width, tile.height) {
            area.into_rgba8()
        } else {
            area.thumbnail_exact(tile.width, tile.height).into_rgba8()
        },
    )
}

/// The decoded image (in its own pixel layout) with its EXIF orientation (or `orientation`, when
/// given) applied.
fn decode_oriented(bytes: &[u8], orientation: Option<u16>) -> Rendered<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(Failure::decode)?;
    if reader.format().is_none() {
        return Err(Failure::unsupported("unknown image format"));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    limits.max_image_width = Some(65_535);
    limits.max_image_height = Some(65_535);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(map_err)?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_SOURCE_PIXELS {
        return Err(Failure::Decode(format!(
            "declared {w}x{h} exceeds the pixel limit"
        )));
    }
    let orientation = match orientation {
        Some(o) => u8::try_from(o)
            .ok()
            .and_then(Orientation::from_exif)
            .unwrap_or(Orientation::NoTransforms),
        None => decoder.orientation().map_err(map_err)?,
    };
    let mut img = DynamicImage::from_decoder(decoder).map_err(map_err)?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn map_err(e: image::ImageError) -> Failure {
    match e {
        image::ImageError::Unsupported(u) => Failure::unsupported(u),
        other => Failure::decode(other),
    }
}
