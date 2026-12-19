// SPDX-License-Identifier: Apache-2.0
//! The window chrome of the Gander and Add a device windows (docs/design/2026-12-19-slate-and-signal.md,
//! section 4.1): the operating system's title bar is off (`with_decorations(false)`) and this module
//! draws a 40 px one on `bg`, so the app owns the whole window.
//!
//! - [`title_bar`]: the Lens mark, "Gander" and the computer's name on the left; Minimise,
//!   Maximise or Restore, and Close (46 x 40 hit areas; Close turns `danger` on hover) on the
//!   right. The empty part of the bar drags the window, and a double click toggles maximise.
//! - [`resize_edges`]: a 5 px band round the window (10 px at the corners) that shows the resize
//!   cursors and starts a native resize, because an undecorated window has no frame to grab. Not
//!   while the window is maximised or full screen.
//!
//! - [`window_border`]: a 1 px `line` edge round the window, on every OS. An undecorated window
//!   has no frame of its own, so without it a window on a window of the same tone has no edge.
//! - [`polish_native_window`]: on Windows only, the rounded corners and the shadow the system
//!   gives a decorated window (see its docs; compile-only on Linux, to be verified on Windows 11).
//!
//! Every button keeps an accessible name ("Minimise", "Maximise", "Restore", "Close") and the
//! shared 2 px focus ring.

use egui::{
    Context, CursorIcon, Id, PointerButton, Rect, ResizeDirection, Sense, Vec2, ViewportCommand,
    WidgetInfo, WidgetType, pos2,
};

use super::glyphs::{self, Icon};
use super::motion::{self, MICRO};
use super::theme::{self, pal_ctx};
use super::widgets::focus_ring;

/// Height of the title bar.
pub const TITLE_BAR_HEIGHT: f32 = 40.0;
/// Width of one window button.
pub const BUTTON_WIDTH: f32 = 46.0;
/// Thickness of the resize band along an edge.
pub const RESIZE_BAND: f32 = 5.0;
/// Side of the resize square at a corner.
pub const RESIZE_CORNER: f32 = 10.0;

/// The title bar of a resizable window: Minimise, Maximise (Restore) and Close.
pub fn title_bar(ctx: &Context, title: &str, host: Option<&str>) {
    bar(ctx, title, host, true);
}

/// The title bar of a dialog (Add a device): Minimise and Close only, since a pairing window
/// gains nothing from filling the screen.
pub fn dialog_title_bar(ctx: &Context, title: &str, host: Option<&str>) {
    bar(ctx, title, host, false);
}

fn bar(ctx: &Context, title: &str, host: Option<&str>, maximise: bool) {
    let p = pal_ctx(ctx);
    let maximised = is_maximised(ctx);
    egui::TopBottomPanel::top("gander-title-bar")
        .exact_height(TITLE_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = ui.max_rect();
            // The background goes first: the buttons are added after it and win the hit test.
            let drag = ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag());
            if drag.drag_started_by(PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag.double_clicked() && maximise {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximised));
            }

            // Left: Lens, the app's name, the computer's name.
            let mut left = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(bar.left() + 16.0, bar.top()),
                        pos2(bar.right() - 3.0 * BUTTON_WIDTH, bar.bottom()),
                    ))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            left.spacing_mut().item_spacing.x = 8.0;
            glyphs::lens(&mut left, 16.0);
            left.label(theme::heading(&left, title).color(p.text_1));
            if let Some(host) = host.filter(|h| !h.is_empty()) {
                left.add(
                    egui::Label::new(theme::label(&left, host).color(p.text_3))
                        .truncate()
                        .selectable(false),
                );
            }

            // Right: Minimise, Maximise or Restore, Close, flush with the window's edge.
            let mut x = bar.right();
            let mut button = |ui: &mut egui::Ui, icon: Icon, label: &str, danger: bool| {
                x -= BUTTON_WIDTH;
                let rect =
                    Rect::from_min_size(pos2(x, bar.top()), Vec2::new(BUTTON_WIDTH, bar.height()));
                window_button(ui, rect, icon, label, danger)
            };
            if button(ui, Icon::Close, "Close", true).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            if maximise {
                let (icon, label) = if maximised {
                    (Icon::Restore, "Restore")
                } else {
                    (Icon::Maximise, "Maximise")
                };
                if button(ui, icon, label, false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximised));
                }
            }
            if button(ui, Icon::Minimise, "Minimise", false).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        });
}

/// One 46 x 40 window button: a glyph on a cell that fills on hover (red for Close).
fn window_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    label: &str,
    danger: bool,
) -> egui::Response {
    let p = pal_ctx(ui.ctx());
    let id = ui.id().with(("window-button", label));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hover = motion::flag(ui.ctx(), id.with("hover"), response.hovered(), MICRO);
        let press = motion::flag(
            ui.ctx(),
            id.with("press"),
            response.is_pointer_button_down_on(),
            MICRO,
        );
        let (fill, glyph) = if danger {
            let fill = theme::mix(
                egui::Color32::TRANSPARENT,
                theme::mix(p.danger, egui::Color32::BLACK, 0.15 * press),
                hover,
            );
            (fill, theme::mix(p.text_2, p.on_primary, hover))
        } else {
            let fill = theme::mix(
                egui::Color32::TRANSPARENT,
                theme::mix(p.surface_3.gamma_multiply(0.6), p.surface_3, press),
                hover,
            );
            (fill, theme::mix(p.text_2, p.text_1, hover))
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0, fill);
        glyphs::paint(
            painter,
            Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
            icon,
            glyph,
        );
        focus_ring(ui, &response, rect.shrink(4.0), 6);
    }
    response
}

fn is_maximised(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn is_full_screen(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

/// A 1 px `line` border round the window's edge, drawn above everything else (it never takes the
/// pointer). Not while the window is maximised or full screen: then its edge is the screen's.
pub fn window_border(ctx: &Context) {
    if is_maximised(ctx) || is_full_screen(ctx) {
        return;
    }
    let p = pal_ctx(ctx);
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::new("gander-window-border"),
    ))
    .rect_stroke(
        ctx.content_rect(),
        0,
        egui::Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
}

/// Gives the undecorated window titled exactly `title` what the system gives a decorated one,
/// on Windows 11: rounded corners (`DWMWA_WINDOW_CORNER_PREFERENCE` set to `DWMWCP_ROUND`) and a
/// shadow (`DwmExtendFrameIntoClientArea` with a 1 px margin, which is how winit's own
/// `set_undecorated_shadow` does it). Call it every frame the window is drawn: it finds the
/// window among this thread's top-level windows by its title (eframe does not hand out the handle
/// of a child viewport), and acts once per window, so a window opened again in a later session is
/// polished again. Failures are ignored: Windows 10 has no corner preference and keeps square
/// corners. Snap Layouts on the Maximise button need `WM_NCHITTEST` and are not done.
///
/// **Compile-only on Linux: verify on Windows 11** (round corners, a shadow on all sides, no
/// visible 1 px seam at the top edge, resize and drag unchanged).
#[cfg(windows)]
pub fn polish_native_window(title: &str) {
    use std::sync::Mutex;

    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
        DwmSetWindowAttribute,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetWindowTextW};

    /// The windows already polished (handles, as integers so the list can be shared).
    static DONE: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    struct Search {
        title: Vec<u16>,
        found: Option<HWND>,
    }

    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: `lparam` is the address of the `Search` that `polish_native_window` keeps alive
        // on its stack for the whole `EnumThreadWindows` call, and nothing else uses it meanwhile.
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut text = [0_u16; 64];
        // SAFETY: the buffer is live and its length is passed, so the call writes inside it.
        let n = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) };
        if n > 0 && text[..n as usize] == search.title[..] {
            search.found = Some(hwnd);
            return 0; // stop
        }
        1 // go on
    }

    let mut search = Search {
        title: title.encode_utf16().collect(),
        found: None,
    };
    // SAFETY: the callback only reads what `lparam` points at, which outlives the call.
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(each),
            (&raw mut search) as LPARAM,
        );
    }
    let Some(hwnd) = search.found else {
        return;
    };
    let key = hwnd as isize;
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if done.contains(&key) {
        return;
    }
    // Handles are recycled once windows close, so only the last few are remembered.
    if done.len() >= 16 {
        done.remove(0);
    }
    done.push(key);
    let corners: i32 = DWMWCP_ROUND;
    let margins = MARGINS {
        cxLeftWidth: 1,
        cxRightWidth: 1,
        cyTopHeight: 1,
        cyBottomHeight: 1,
    };
    // SAFETY: `hwnd` is a live window of this thread; the attribute value is a live `i32` whose
    // size is passed; `margins` is a live `MARGINS`. Both calls only fail by returning an HRESULT.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corners).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &raw const margins);
    }
}

/// Other systems already draw what a window needs: nothing to do.
#[cfg(not(windows))]
pub fn polish_native_window(_title: &str) {}

/// The eight resize regions of a window of `screen`'s size, corners last so they win where they
/// overlap an edge: the direction, the rectangle and the cursor to show.
pub fn edge_rects(screen: Rect) -> [(ResizeDirection, Rect, CursorIcon); 8] {
    let band = RESIZE_BAND;
    let c = RESIZE_CORNER;
    let (l, t, r, b) = (screen.left(), screen.top(), screen.right(), screen.bottom());
    [
        (
            ResizeDirection::North,
            Rect::from_min_max(pos2(l + c, t), pos2(r - c, t + band)),
            CursorIcon::ResizeNorth,
        ),
        (
            ResizeDirection::South,
            Rect::from_min_max(pos2(l + c, b - band), pos2(r - c, b)),
            CursorIcon::ResizeSouth,
        ),
        (
            ResizeDirection::West,
            Rect::from_min_max(pos2(l, t + c), pos2(l + band, b - c)),
            CursorIcon::ResizeWest,
        ),
        (
            ResizeDirection::East,
            Rect::from_min_max(pos2(r - band, t + c), pos2(r, b - c)),
            CursorIcon::ResizeEast,
        ),
        (
            ResizeDirection::NorthWest,
            Rect::from_min_max(pos2(l, t), pos2(l + c, t + c)),
            CursorIcon::ResizeNorthWest,
        ),
        (
            ResizeDirection::NorthEast,
            Rect::from_min_max(pos2(r - c, t), pos2(r, t + c)),
            CursorIcon::ResizeNorthEast,
        ),
        (
            ResizeDirection::SouthWest,
            Rect::from_min_max(pos2(l, b - c), pos2(l + c, b)),
            CursorIcon::ResizeSouthWest,
        ),
        (
            ResizeDirection::SouthEast,
            Rect::from_min_max(pos2(r - c, b - c), pos2(r, b)),
            CursorIcon::ResizeSouthEast,
        ),
    ]
}

/// Resize handles along the window's edges (see the module docs). Call it once per frame, after
/// the panels, so the handles sit above them.
pub fn resize_edges(ctx: &Context) {
    if is_maximised(ctx) || is_full_screen(ctx) {
        return;
    }
    for (direction, rect, cursor) in edge_rects(ctx.content_rect()) {
        egui::Area::new(Id::new(("gander-resize", direction as u8)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .interactable(true)
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(rect.size(), Sense::drag());
                let response = response.on_hover_cursor(cursor);
                if response.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    /// The commands the last step sent to the root viewport.
    fn commands(h: &Harness<'_, ()>) -> Vec<ViewportCommand> {
        h.output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    fn harness(maximised: bool, dialog: bool) -> Harness<'static, ()> {
        let mut h = Harness::builder()
            .with_size(Vec2::new(600.0, 200.0))
            // Frames 20 ms apart, so two clicks in a row are a double click (egui's limit is 0.3 s).
            .with_step_dt(0.02)
            .build_state(
                move |ctx, ()| {
                    if dialog {
                        dialog_title_bar(ctx, "Gander", Some("STUDIO-PC"));
                    } else {
                        title_bar(ctx, "Gander", Some("STUDIO-PC"));
                    }
                    egui::CentralPanel::default().show(ctx, |_| {});
                    resize_edges(ctx);
                },
                (),
            );
        theme::install(&h.ctx);
        if maximised {
            h.input_mut()
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .maximized = Some(true);
        }
        h.run();
        h
    }

    #[test]
    fn close_and_minimise_push_the_viewport_commands() {
        let mut h = harness(false, false);
        h.get_by_label("Close").click();
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::Close));
        h.get_by_label("Minimise").click();
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::Minimized(true)));
        h.get_by_label("Maximise").click();
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::Maximized(true)));
    }

    #[test]
    fn a_maximised_window_offers_restore() {
        let mut h = harness(true, false);
        assert!(h.query_by_label("Maximise").is_none());
        h.get_by_label("Restore").click();
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::Maximized(false)));
    }

    #[test]
    fn a_dialog_has_no_maximise_button() {
        let h = harness(false, true);
        assert!(h.query_by_label("Maximise").is_none());
        h.get_by_label("Minimise");
        h.get_by_label("Close");
    }

    #[test]
    fn the_bar_shows_the_app_and_the_computer() {
        let h = harness(false, false);
        h.get_by_label("Gander");
        h.get_by_label("STUDIO-PC");
    }

    #[test]
    fn dragging_the_empty_bar_starts_a_window_drag_and_a_double_click_maximises() {
        let mut h = harness(false, false);
        // Empty bar: between the host name and the buttons.
        let at = pos2(300.0, 20.0);
        h.hover_at(at);
        h.drag_at(at);
        h.hover_at(pos2(320.0, 24.0));
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::StartDrag));
        h.drop_at(pos2(320.0, 24.0));
        h.step();
        let mut h = harness(false, false);
        h.hover_at(at);
        for _ in 0..2 {
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        // The last frame is the second release, the one that completes the double click.
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::Maximized(true)));
    }

    #[test]
    fn the_edges_start_native_resizes_and_stay_off_when_maximised() {
        let mut h = harness(false, false);
        // The left edge, halfway down.
        let at = pos2(2.0, 100.0);
        h.hover_at(at);
        h.drag_at(at);
        h.step();
        assert!(
            commands(&h).contains(&ViewportCommand::BeginResize(ResizeDirection::West)),
            "{:?}",
            commands(&h)
        );
        // The bottom right corner wins over both edges that meet there.
        let mut h = harness(false, false);
        let at = pos2(597.0, 197.0);
        h.hover_at(at);
        h.drag_at(at);
        h.step();
        assert!(commands(&h).contains(&ViewportCommand::BeginResize(ResizeDirection::SouthEast)));
        // Maximised: no handles at all.
        let mut h = harness(true, false);
        let at = pos2(2.0, 100.0);
        h.hover_at(at);
        h.drag_at(at);
        h.step();
        assert!(
            !commands(&h)
                .iter()
                .any(|c| matches!(c, ViewportCommand::BeginResize(_)))
        );
    }

    #[test]
    fn the_regions_cover_the_border_and_nothing_inside_it() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(600.0, 200.0));
        let regions = edge_rects(screen);
        let hit = |p| regions.iter().filter(|(_, r, _)| r.contains(p)).count();
        // Inside the band, on the corners, and the middle of every side.
        for p in [
            pos2(300.0, 1.0),
            pos2(300.0, 198.0),
            pos2(1.0, 100.0),
            pos2(598.0, 100.0),
            pos2(1.0, 1.0),
            pos2(598.0, 198.0),
        ] {
            assert!(hit(p) >= 1, "{p:?} is not covered");
        }
        // The middle of the window and just beyond the band belong to the content.
        for p in [pos2(300.0, 100.0), pos2(300.0, 6.0), pos2(7.0, 100.0)] {
            assert_eq!(hit(p), 0, "{p:?} should not be a handle");
        }
        // Each direction once, and no handle thicker than the band outside the corners.
        let mut dirs: Vec<_> = regions.iter().map(|(d, _, _)| *d as u8).collect();
        dirs.sort_unstable();
        dirs.dedup();
        assert_eq!(dirs.len(), 8);
        assert!(
            regions
                .iter()
                .all(|(_, r, _)| r.width().min(r.height()) <= RESIZE_CORNER
                    && r.width().max(r.height()) >= RESIZE_BAND)
        );
    }
}
