// SPDX-License-Identifier: Apache-2.0
//! Linux PDF thumbnails, preview pages, tiles and metadata through poppler's command-line tools
//! (`pdfinfo` and `pdftoppm`, package poppler-utils). `crate::pdf` is this module on Linux, so the
//! functions and their results match the Windows renderer (`Windows.Data.Pdf`).
//!
//! The document goes to the tool on stdin (the worker has no path); the page comes back as PNG on
//! stdout and is decoded by the `image` crate. Sizes are kept in the Windows unit, device
//! independent pixels (1/96 inch): `pdfinfo` reports points (1/72 inch), and a page rotated by
//! 90 or 270 degrees swaps its sides, as `PdfPage.Size` does. A password-protected document is
//! "unsupported"; anything the parser rejects is a decoder error; a page past the end is
//! [`PAGE_OUT_OF_RANGE_MSG`].

use std::fs::File;

use gander_core::tiles::{MAX_TILE_PAGES, Pyramid, TILE_SIZE, pdf_top_size};
use gander_win::render::job::{PAGE_OUT_OF_RANGE_MSG, PreviewMeta, TILE_OUT_OF_RANGE_MSG};
use image::RgbaImage;

use crate::tools::{self, Input};
use crate::{Failure, Rendered, Target, cap_pixels, fit, read_all, wic};

/// Tallest page image a preview may render (pixels), as on Windows.
const MAX_PAGE_HEIGHT: u32 = 8192;

/// Largest PNG accepted from `pdftoppm` (a 16 MP page is far below this even uncompressed).
const MAX_PNG_BYTES: usize = 96 * 1024 * 1024;

/// Largest `pdfinfo` report read (512 pages of size and rotation lines fit easily).
const MAX_INFO_BYTES: usize = 256 * 1024;

/// Device independent pixels per PDF point.
const DIP_PER_PT: f64 = 96.0 / 72.0;

/// Thumbnail of page 1.
pub fn thumb(file: &File, size: u32) -> Rendered<RgbaImage> {
    let bytes = read_all(file)?;
    let doc = Doc::open(&bytes, 1, 1)?;
    let (pw, ph) = doc.page_size(1)?;
    let (tw, th) = target_size(pw, ph, Target::Box(size));
    let png = render(&bytes, 1, (tw, th), None)?;
    wic::decode_bytes(&png, size, Some(1))
}

/// Preview page `page` (1-based) rendered `width` pixels wide.
pub fn page(file: &File, page: u32, width: u32) -> Rendered<RgbaImage> {
    let bytes = read_all(file)?;
    let doc = Doc::open(&bytes, page.max(1), page.max(1))?;
    if page == 0 || page > doc.pages {
        return Err(Failure::decode(PAGE_OUT_OF_RANGE_MSG));
    }
    let (pw, ph) = doc.page_size(page)?;
    let (tw, th) = target_size(pw, ph, Target::Width(width));
    let png = render(&bytes, page, (tw, th), None)?;
    let img = wic::decode_bytes(&png, 16_384, Some(1))?;
    Ok(if img.dimensions() == (tw, th) {
        img
    } else {
        image::imageops::resize(&img, tw, th, image::imageops::FilterType::Lanczos3)
    })
}

/// Page count and page 1 size (device independent pixels), plus the tile sizes.
pub fn info(file: &File) -> Rendered<PreviewMeta> {
    let bytes = read_all(file)?;
    let doc = Doc::open(&bytes, 1, MAX_TILE_PAGES as u32)?;
    let (w, h) = doc.page_size(1)?;
    let mut tile_pages = Vec::new();
    for &(pw, ph) in doc.sizes.iter().take(MAX_TILE_PAGES) {
        match pdf_top_size(pw, ph) {
            Some(top) => tile_pages.push(top),
            None => break,
        }
    }
    Ok(PreviewMeta {
        pages: Some(doc.pages),
        width: Some(w.max(1.0).round() as u32),
        height: Some(h.max(1.0).round() as u32),
        tile_pages,
    })
}

/// Deep-zoom tile `(level, x, y)` of page `page` (1-based). The page is rendered at the level's
/// size and only the tile's area is rasterised (`pdftoppm -x -y -W -H`).
pub fn tile(file: &File, page: u32, level: u32, x: u32, y: u32) -> Rendered<RgbaImage> {
    let bytes = read_all(file)?;
    let doc = Doc::open(&bytes, page.max(1), page.max(1))?;
    if page == 0 || page > doc.pages {
        return Err(Failure::decode(PAGE_OUT_OF_RANGE_MSG));
    }
    let (pw, ph) = doc.page_size(page)?;
    let (top_w, top_h) =
        pdf_top_size(pw, ph).ok_or_else(|| Failure::unsupported("page has no usable size"))?;
    let pyramid =
        Pyramid::new(top_w, top_h).ok_or_else(|| Failure::unsupported("page too large to tile"))?;
    let tile = pyramid
        .tile(level, x, y)
        .ok_or_else(|| Failure::decode(TILE_OUT_OF_RANGE_MSG))?;
    let (lw, lh) = pyramid
        .level_size(level)
        .ok_or_else(|| Failure::decode(TILE_OUT_OF_RANGE_MSG))?;
    let crop = Crop {
        x: x * TILE_SIZE,
        y: y * TILE_SIZE,
        width: tile.width,
        height: tile.height,
    };
    let png = render(&bytes, page, (lw, lh), Some(crop))?;
    let img = wic::decode_bytes(&png, 16_384, Some(1))?;
    Ok(if img.dimensions() == (tile.width, tile.height) {
        img
    } else {
        image::imageops::resize(
            &img,
            tile.width,
            tile.height,
            image::imageops::FilterType::Lanczos3,
        )
    })
}

/// What `pdfinfo` says about a document.
#[derive(Debug, Clone, PartialEq)]
struct Doc {
    /// Page count.
    pages: u32,
    /// First page `sizes` describes (1-based).
    first: u32,
    /// Size of pages `first..` (as many as were asked for and exist) in device independent
    /// pixels, rotation applied; stops at the first page it could not read.
    sizes: Vec<(f64, f64)>,
}

impl Doc {
    /// The page count and the sizes of pages `first..=last` (clamped to the document).
    fn open(bytes: &[u8], first: u32, last: u32) -> Rendered<Self> {
        if !bytes[..bytes.len().min(1024)]
            .windows(4)
            .any(|w| w == b"%PDF")
        {
            return Err(Failure::decode("not a PDF"));
        }
        let args = [
            "-f".to_owned(),
            first.to_string(),
            "-l".to_owned(),
            last.max(first).to_string(),
            "-".to_owned(),
        ];
        let out = tools::run("pdfinfo", &args, Input::Stdin(bytes), MAX_INFO_BYTES)?;
        if !out.status.success() {
            // `-f` past the last page is refused ("Wrong page range"): out of range.
            if out.stderr.contains("Wrong page range") {
                return Err(Failure::decode(PAGE_OUT_OF_RANGE_MSG));
            }
            return Err(classify_error(&out.stderr, "pdfinfo"));
        }
        let doc = parse_info(&String::from_utf8_lossy(&out.stdout), first)
            .ok_or_else(|| Failure::decode("PDF: no pages"))?;
        Ok(doc)
    }

    /// Size of page `page` (1-based); pages past the measured ones are refused.
    fn page_size(&self, page: u32) -> Rendered<(f64, f64)> {
        if page == 0 || page > self.pages || page < self.first {
            return Err(Failure::decode(PAGE_OUT_OF_RANGE_MSG));
        }
        self.sizes
            .get((page - self.first) as usize)
            .copied()
            .ok_or_else(|| Failure::decode(PAGE_OUT_OF_RANGE_MSG))
    }
}

/// A poppler failure: a password is "unsupported", anything else a decoder error.
fn classify_error(stderr: &str, tool: &str) -> Failure {
    if stderr.to_ascii_lowercase().contains("password") {
        Failure::unsupported("password-protected PDF")
    } else {
        // The first line only: poppler names the problem there (never file contents).
        let first = stderr.lines().next().unwrap_or("").trim();
        Failure::Decode(format!("PDF ({tool}): {first}"))
    }
}

/// Parses `pdfinfo -f <first> -l N` output (with `LC_ALL=C`).
fn parse_info(text: &str, first: u32) -> Option<Doc> {
    let mut pages = None;
    let mut sizes: Vec<(f64, f64)> = Vec::new();
    let mut rots: Vec<u32> = Vec::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("Pages:") {
            pages = v.trim().parse::<u32>().ok();
        } else if let Some(rest) = line.strip_prefix("Page ") {
            // "Page    3 size:  609.714 x 789.041 pts" or "Page    3 rot:   90"
            let rest = rest.trim_start();
            let (num, tail) = rest.split_once(' ')?;
            let index = num.parse::<usize>().ok()?.checked_sub(first as usize)?;
            let tail = tail.trim_start();
            if let Some(dims) = tail.strip_prefix("size:") {
                let mut it = dims.split_whitespace();
                let w = it.next()?.parse::<f64>().ok()?;
                let _x = it.next()?;
                let h = it.next()?.parse::<f64>().ok()?;
                if index == sizes.len() && w.is_finite() && h.is_finite() {
                    sizes.push((w, h));
                }
            } else if let Some(r) = tail.strip_prefix("rot:")
                && index == rots.len()
            {
                rots.push(r.trim().parse::<u32>().unwrap_or(0));
            }
        }
    }
    let pages = pages.filter(|&p| p > 0)?;
    let sizes = sizes
        .into_iter()
        .enumerate()
        .map(|(i, (w, h))| {
            let (w, h) = (w * DIP_PER_PT, h * DIP_PER_PT);
            if rots.get(i).is_some_and(|r| r % 180 == 90) {
                (h, w)
            } else {
                (w, h)
            }
        })
        .collect();
    Some(Doc {
        pages,
        first,
        sizes,
    })
}

/// Pixel size to render a page of `pw` x `ph` device independent pixels at for `target` (the
/// same rules as the Windows renderer).
fn target_size(pw: f64, ph: f64, target: Target) -> (u32, u32) {
    let (pw, ph) = (pw.max(1.0), ph.max(1.0));
    match target {
        // Thumbnails render at the target box even for small pages.
        Target::Box(size) => {
            let (iw, ih) = (pw as u32, ph as u32);
            if iw.max(ih) < size {
                let scale = f64::from(size) / f64::from(iw.max(ih).max(1));
                (
                    ((f64::from(iw) * scale) as u32).max(1),
                    ((f64::from(ih) * scale) as u32).max(1),
                )
            } else {
                fit(iw, ih, size)
            }
        }
        // Preview pages render at exactly the requested width, bounded in height and pixels.
        Target::Width(width) => {
            let height = ((f64::from(width) * ph / pw).round() as u32).max(1);
            let (w, h) = cap_pixels(width, height);
            if h > MAX_PAGE_HEIGHT {
                let scale = f64::from(MAX_PAGE_HEIGHT) / f64::from(h);
                (((f64::from(w) * scale) as u32).max(1), MAX_PAGE_HEIGHT)
            } else {
                (w, h)
            }
        }
    }
}

/// The part of the rendered page to rasterise, in its pixels.
#[derive(Debug, Clone, Copy)]
struct Crop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// `pdftoppm` arguments for page `page` scaled to exactly `(w, h)`.
fn render_args(page: u32, (w, h): (u32, u32), crop: Option<Crop>) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-f".into(),
        page.to_string(),
        "-l".into(),
        page.to_string(),
        "-scale-to-x".into(),
        w.to_string(),
        "-scale-to-y".into(),
        h.to_string(),
    ];
    if let Some(c) = crop {
        for (flag, v) in [("-x", c.x), ("-y", c.y), ("-W", c.width), ("-H", c.height)] {
            args.push(flag.into());
            args.push(v.to_string());
        }
    }
    args.extend(["-png".into(), "-".into()]);
    args
}

/// Renders one page to PNG bytes.
fn render(bytes: &[u8], page: u32, size: (u32, u32), crop: Option<Crop>) -> Rendered<Vec<u8>> {
    let out = tools::run(
        "pdftoppm",
        &render_args(page, size, crop),
        Input::Stdin(bytes),
        MAX_PNG_BYTES,
    )?;
    if !out.status.success() {
        return Err(classify_error(&out.stderr, "pdftoppm"));
    }
    if out.overflow {
        return Err(Failure::decode("PDF page image too large"));
    }
    if !tools::is_png(&out.stdout) {
        return Err(Failure::decode("pdftoppm produced no image"));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "Title:           \nPages:           3\nEncrypted:       no\n\
        Page    1 size:  612 x 792 pts (letter)\nPage    1 rot:   0\n\
        Page    2 size:  612 x 792 pts (letter)\nPage    2 rot:   90\n\
        Page    3 size:  100.5 x 50 pts\nPage    3 rot:   0\nFile size:       0 bytes\n";

    #[test]
    fn pdfinfo_output_is_parsed_into_dips_with_rotation() {
        let doc = parse_info(INFO, 1).unwrap();
        assert_eq!(doc.pages, 3);
        assert_eq!(doc.sizes.len(), 3);
        assert_eq!(doc.sizes[0], (816.0, 1056.0));
        assert_eq!(doc.sizes[1], (1056.0, 816.0));
        assert!((doc.sizes[2].0 - 134.0).abs() < 1e-9);
        assert!(parse_info("Pages: 0\n", 1).is_none());
        assert!(parse_info("garbage", 1).is_none());
        // A range that starts later (a page past the first 512).
        let late = parse_info(
            "Pages: 900\nPage  700 size: 612 x 792 pts\nPage  700 rot: 0\n",
            700,
        )
        .unwrap();
        assert_eq!(late.page_size(700).unwrap(), (816.0, 1056.0));
        assert!(late.page_size(1).is_err());
        assert!(late.page_size(901).is_err());
    }

    #[test]
    fn target_sizes_follow_the_windows_rules() {
        // Letter at 1080 wide: exact width, aspect kept.
        assert_eq!(
            target_size(816.0, 1056.0, Target::Width(1080)),
            (1080, 1398)
        );
        // A small page fills the thumbnail box.
        assert_eq!(target_size(100.0, 50.0, Target::Box(256)), (256, 128));
        assert_eq!(target_size(816.0, 1056.0, Target::Box(256)), (198, 256));
        // Very tall pages are bounded.
        let (w, h) = target_size(100.0, 100_000.0, Target::Width(2048));
        assert!(h <= MAX_PAGE_HEIGHT && w >= 1);
    }

    #[test]
    fn render_arguments_select_one_page_and_an_optional_crop() {
        let a = render_args(3, (1080, 1398), None);
        assert_eq!(
            a,
            [
                "-f",
                "3",
                "-l",
                "3",
                "-scale-to-x",
                "1080",
                "-scale-to-y",
                "1398",
                "-png",
                "-"
            ]
        );
        let a = render_args(
            1,
            (2480, 3508),
            Some(Crop {
                x: 512,
                y: 1024,
                width: 512,
                height: 300,
            }),
        );
        assert!(a.windows(2).any(|w| w == ["-x", "512"]));
        assert!(a.windows(2).any(|w| w == ["-H", "300"]));
        assert_eq!(a.last().unwrap(), "-");
    }

    #[test]
    fn password_errors_are_unsupported() {
        assert!(matches!(
            classify_error("Command Line Error: Incorrect password\n", "pdfinfo"),
            Failure::Unsupported(_)
        ));
        assert!(matches!(
            classify_error(
                "Syntax Error: Couldn't find trailer dictionary\n",
                "pdfinfo"
            ),
            Failure::Decode(_)
        ));
    }
}
