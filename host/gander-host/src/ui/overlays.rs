// SPDX-License-Identifier: Apache-2.0
//! The overlays: the toast stack, the tray flyout and the viewing pill. Each is a free function
//! over `(egui::Context, state)` like the windows in [`super::windows`], which re-exports them so
//! the application, the screenshots and the tests keep one import.
//!
//! - [`toast_stack`]: the notifications that need buttons (pairing request, Stream prompts).
//! - [`tray_flyout`]: the tray flyout (spec 4.4). `tray-icon` only offers a native menu, so the
//!   flyout is a small borderless always-on-top egui window above the notification area.
//! - [`viewing_pill`]: the top-of-screen pill with Stop while a device streams.
//!
//! # Transparent windows
//!
//! All three windows are transparent (the application clears them to nothing,
//! `Session::clear_color`), so the corners are really round. The flyout and the toasts have a few
//! points of clear *gutter* round the card for its shadow and sit [`super::screen::MARGIN`] from the
//! screen's edge; the pill has none: its window is exactly the pill (a clear gutter is part of the
//! window and would swallow the clicks meant for what is under it, and the pill floats above
//! other applications' title bars), so it has an outline and no shadow. When a desktop cannot give
//! a transparent window the corners are the window's clear colour; eframe does not say whether it
//! got one. A window is sized from its content before it opens: [`flyout_size`] from the number
//! of connected devices, [`toast_stack_size`] and [`pill_size`] by measuring text with the
//! context's fonts. Tests keep each measure within a point of what is drawn.
//!
//! # Motion
//!
//! The flyout fades in over 160 ms while rising 8 points ([`reveal`], driven by the application
//! from the moment it opened) and a toast slides in from the edge over the same time. With motion
//! off (`[ui] reduce_motion` or the system setting) both just appear. Nothing here repaints while
//! idle: only the live dot of the pill breathes.

use std::time::{Duration, Instant};

use egui::text::LayoutJob;
use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Layout, Rect, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use super::controller::{HostStatus, StreamSessionView};
use super::format;
use super::glyphs::{self, Icon};
use super::model::{Page, UiData};
use super::motion::{self, COMPONENT};
use super::pages;
use super::theme::{self, Palette, pal, pal_ctx};
use super::toast::{Toast, ToastAction, ToastKind};
use super::widgets::{self, Btn, Dot, Kind};
use super::windows::{lower_first, status_line};

/// Runs `measure` against a throw-away context with the theme installed, so a size that depends
/// on text (a toast's body, the pill's name) can be known where there is no window yet (the
/// screenshots) or in a test.
pub fn headless<R>(mut measure: impl FnMut(&egui::Context) -> R) -> R {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut out = None;
    // Fonts are applied at the start of the first pass; the second one is the one that counts.
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| out = Some(measure(ctx)));
    }
    out.expect("two passes ran")
}

/// 0..=1: how far a 160 ms entrance that began `since` ago has come. 1 when motion is off; asks
/// for the next frame while it is still running.
pub fn reveal(ctx: &egui::Context, since: Instant) -> f32 {
    if !motion::enabled(ctx) {
        return 1.0;
    }
    let t = since.elapsed().as_secs_f32() / COMPONENT;
    if t < 1.0 {
        ctx.request_repaint();
    }
    motion::cubic_out(t)
}

/// A fixed-height block of `ui`: its rectangle is allocated at once and `add` lays out inside it
/// (shrunk by `pad_x` at the sides), so a window's height is the sum of its blocks' heights.
fn block<R>(
    ui: &mut Ui,
    height: f32,
    layout: Layout,
    pad_x: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(pad_x, 0.0)))
            .layout(layout),
    );
    add(&mut child)
}

/// The fill of a raised surface: `surface_1` in light, one tone lighter in dark (spec 3.4).
fn raised_fill(p: &Palette) -> Color32 {
    if p.dark { p.surface_2 } else { p.surface_1 }
}

// ---------------------------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------------------------

/// Width of the toast window: the card plus a clear gutter each side for its shadow.
pub const TOAST_WIDTH: f32 = 364.0;
/// Clear room round a toast for the e2 shadow (its extent is 10 points at the bottom).
const GUTTER: f32 = 12.0;
/// Gap between two toasts.
const TOAST_GAP: f32 = 8.0;
/// Padding inside a toast card.
const TOAST_PAD_X: f32 = 14.0;
const TOAST_PAD_TOP: f32 = 10.0;
const TOAST_PAD_BOTTOM: f32 = 14.0;
/// The header row ("Gander", "now", close), a button row.
const TOAST_HEADER: f32 = 22.0;
const TOAST_BUTTONS: f32 = 32.0;
/// How far a toast travels while it slides in.
const TOAST_SLIDE: f32 = 24.0;

fn toast_card_width() -> f32 {
    TOAST_WIDTH - 2.0 * GUTTER
}

/// Width available to the title and body text of a toast card.
fn toast_text_width() -> f32 {
    // Both side paddings and the 1 px hairline each side.
    toast_card_width() - 2.0 * TOAST_PAD_X - 2.0
}

/// The title's width: a stream-started toast puts the live dot before it.
fn toast_title_width(t: &Toast) -> f32 {
    let dot = if matches!(t.kind, ToastKind::StreamStarted) {
        20.0
    } else {
        0.0
    };
    toast_text_width() - dot
}

fn text_job(text: &str, font: FontId, color: Color32, line: f32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, wrap);
    for section in &mut job.sections {
        section.format.line_height = Some(line);
    }
    job
}

fn title_job(ctx: &egui::Context, t: &Toast, color: Color32) -> LayoutJob {
    text_job(
        &t.title,
        FontId::new(theme::HEADING, theme::semibold(ctx)),
        color,
        20.0,
        toast_title_width(t),
    )
}

fn body_job(t: &Toast, color: Color32) -> LayoutJob {
    text_job(
        &t.body,
        FontId::new(theme::BODY, FontFamily::Proportional),
        color,
        20.0,
        toast_text_width(),
    )
}

/// The muted mono line under a toast's text, when it has one ("Program: POWERPNT.EXE").
fn detail_job(t: &Toast, color: Color32) -> Option<LayoutJob> {
    t.detail.as_ref().map(|d| {
        text_job(
            d,
            FontId::new(theme::CAPTION, FontFamily::Monospace),
            color,
            16.0,
            toast_text_width(),
        )
    })
}

fn height_of(ctx: &egui::Context, job: LayoutJob) -> f32 {
    ctx.fonts_mut(|f| f.layout_job(job)).size().y
}

/// The height of one toast card, from its content: a title and a body that wrap, and a row of
/// buttons when it has any. Needs the context's fonts, so call it inside a frame.
pub fn toast_height(ctx: &egui::Context, t: &Toast) -> f32 {
    let mut h = TOAST_PAD_TOP + TOAST_HEADER + 4.0;
    h += height_of(ctx, title_job(ctx, t, Color32::WHITE));
    if !t.body.is_empty() {
        h += 2.0 + height_of(ctx, body_job(t, Color32::WHITE));
    }
    if let Some(job) = detail_job(t, Color32::WHITE) {
        h += 4.0 + height_of(ctx, job);
    }
    if !toast_buttons(t).is_empty() {
        h += 12.0 + TOAST_BUTTONS;
    }
    // The bottom padding and the two hairlines.
    h + TOAST_PAD_BOTTOM + 2.0
}

/// The height of the whole stack, gutters included.
pub fn toast_stack_height(ctx: &egui::Context, items: &[Toast]) -> f32 {
    let cards: f32 = items.iter().map(|t| toast_height(ctx, t)).sum();
    let gaps = TOAST_GAP * items.len().saturating_sub(1) as f32;
    cards + gaps + 2.0 * GUTTER
}

/// The toast window's size for `items`.
pub fn toast_stack_size(ctx: &egui::Context, items: &[Toast]) -> Vec2 {
    vec2(TOAST_WIDTH, toast_stack_height(ctx, items))
}

/// The toast window: one card per toast, each as tall as its content. Returns the buttons the
/// owner pressed.
pub fn toast_stack(ctx: &egui::Context, items: &[Toast]) -> Vec<(u64, ToastAction)> {
    let mut clicked = Vec::new();
    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(egui::Margin::same(GUTTER as i8)))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = TOAST_GAP;
            for t in items {
                let height = toast_height(ctx, t);
                let age = reveal(ctx, t.created);
                let (slot, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                let slot = slot.translate(vec2((1.0 - age) * TOAST_SLIDE, 0.0));
                let mut card = ui.new_child(UiBuilder::new().max_rect(slot).id_salt(t.id));
                card.set_opacity(age);
                toast_card(&mut card, t, &mut clicked);
            }
        });
    clicked
}

fn toast_card(ui: &mut Ui, t: &Toast, clicked: &mut Vec<(u64, ToastAction)>) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(raised_fill(p))
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .shadow(theme::shadow_e2(p))
        .inner_margin(egui::Margin {
            left: TOAST_PAD_X as i8,
            right: TOAST_PAD_X as i8,
            top: TOAST_PAD_TOP as i8,
            bottom: TOAST_PAD_BOTTOM as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            block(
                ui,
                TOAST_HEADER,
                Layout::left_to_right(Align::Center),
                0.0,
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    glyphs::lens(ui, 14.0);
                    ui.label(theme::label(ui, "Gander").color(p.text_3));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close = ui.add(
                            Btn::new("")
                                .icon(Icon::Close)
                                .kind(Kind::Ghost)
                                .height(22.0)
                                .min_width(26.0)
                                .name("Dismiss"),
                        );
                        if close.clicked() {
                            clicked.push((t.id, ToastAction::None));
                        }
                        ui.label(theme::label(ui, "now").color(p.text_3));
                    });
                },
            );
            ui.add_space(4.0);
            if matches!(t.kind, ToastKind::StreamStarted) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    widgets::live_dot(ui, p.live_text, 20.0);
                    ui.add(egui::Label::new(title_job(ui.ctx(), t, p.text_1)));
                });
            } else {
                ui.add(egui::Label::new(title_job(ui.ctx(), t, p.text_1)));
            }
            if !t.body.is_empty() {
                ui.add_space(2.0);
                ui.add(egui::Label::new(body_job(t, p.text_2)));
            }
            if let Some(job) = detail_job(t, p.text_2) {
                ui.add_space(4.0);
                ui.add(egui::Label::new(job));
            }
            let buttons = toast_buttons(t);
            if buttons.is_empty() {
                return;
            }
            ui.add_space(12.0);
            let gap = 8.0;
            let width =
                (ui.available_width() - gap * (buttons.len() - 1) as f32) / buttons.len() as f32;
            let (row, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), TOAST_BUTTONS), Sense::hover());
            for (i, (label, kind, action)) in buttons.into_iter().enumerate() {
                let x = row.left() + i as f32 * (width + gap);
                let cell = Rect::from_min_size(pos2(x, row.top()), vec2(width, TOAST_BUTTONS));
                let mut child = ui.new_child(UiBuilder::new().max_rect(cell));
                if child.add(Btn::new(label).kind(kind).full_width()).clicked() {
                    clicked.push((t.id, action));
                }
            }
        });
}

fn toast_buttons(t: &Toast) -> Vec<(&'static str, Kind, ToastAction)> {
    use super::controller::StreamPromptAnswer as A;
    match t.kind {
        ToastKind::StreamPrompt { id, approval: true } => vec![
            (
                "Allow once",
                Kind::Primary,
                ToastAction::Answer(id, A::AllowOnce),
            ),
            (
                "Always",
                Kind::Secondary,
                ToastAction::Answer(id, A::Always),
            ),
            ("Deny", Kind::Secondary, ToastAction::Answer(id, A::Deny)),
        ],
        ToastKind::StreamPrompt {
            id,
            approval: false,
        } => vec![
            (
                "Allow",
                Kind::Primary,
                ToastAction::Answer(id, A::AllowOnce),
            ),
            ("Deny", Kind::Secondary, ToastAction::Answer(id, A::Deny)),
        ],
        ToastKind::PairingRequest(_) => vec![(
            "Compare the code",
            Kind::Primary,
            ToastAction::OpenAddDevice,
        )],
        ToastKind::StreamStarted => vec![
            ("Stop stream", Kind::Danger, ToastAction::StopStream),
            ("Open Gander", Kind::Secondary, ToastAction::OpenDevices),
        ],
        ToastKind::DeviceConnected => {
            vec![("Open Gander", Kind::Secondary, ToastAction::OpenDevices)]
        }
        ToastKind::Notice => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// The tray flyout
// ---------------------------------------------------------------------------------------------

/// What the tray flyout asks the application to do.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FlyoutOut {
    /// Open the Gander window on this page.
    pub open: Option<Page>,
    /// Open Add a device.
    pub add_device: bool,
    /// Pause for 10 minutes, or resume.
    pub toggle_pause: bool,
    /// Disconnect everyone.
    pub kill: bool,
    /// Stop the stream.
    pub stop_stream: bool,
    /// Quit Gander.
    pub quit: bool,
}

/// Width of the flyout's card (spec 4.4).
pub const FLYOUT_WIDTH: f32 = 320.0;
/// Clear room round the flyout's card for its shadow (offset 8, blur 24: 20 points at the bottom).
const FLYOUT_GUTTER: f32 = 20.0;
/// How far the card rises while it fades in.
const FLYOUT_RISE: f32 = 8.0;
const FLYOUT_RADIUS: u8 = 10;

// Heights of the blocks, top to bottom; the card is their sum.
const FLY_HEADER: f32 = 96.0;
const FLY_LABEL: f32 = 32.0;
const FLY_ROW: f32 = 48.0;
const FLY_EMPTY: f32 = 40.0;
const FLY_MORE: f32 = 28.0;
const FLY_GAP: f32 = 8.0;
const FLY_ACTIONS: f32 = 118.0;
const FLY_FOOTER: f32 = 44.0;
/// Devices listed before "and N more".
const FLY_MAX_ROWS: usize = 4;

/// The height of the card that lists `connected` devices.
fn flyout_card_height(connected: usize) -> f32 {
    let list = if connected == 0 {
        FLY_EMPTY
    } else {
        let shown = connected.min(FLY_MAX_ROWS);
        let more = if connected > shown { FLY_MORE } else { 0.0 };
        shown as f32 * FLY_ROW + more
    };
    FLY_HEADER + 1.0 + FLY_LABEL + list + FLY_GAP + 1.0 + FLY_ACTIONS + FLY_FOOTER
}

/// The flyout window's size for a status: the card, which grows with the connected devices, and
/// its gutter.
pub fn flyout_size(status: &HostStatus) -> Vec2 {
    vec2(
        FLYOUT_WIDTH + 2.0 * FLYOUT_GUTTER,
        flyout_card_height(status.connected.len()) + 2.0 * FLYOUT_GUTTER,
    )
}

/// The shadow of the flyout's card: spec 3.4 e3, shortened to fit the gutter (egui has no
/// negative spread).
fn flyout_shadow(p: &Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: if p.dark {
            Color32::from_black_alpha(150)
        } else {
            Color32::from_rgba_unmultiplied(0x14, 0x20, 0x26, 52)
        },
    }
}

/// The tray flyout (spec 4.4): where Gander stands, who is connected, the quick actions and the
/// kill switch, in a 320 point card. `reveal` (0..=1, see [`reveal`]) fades it in while it rises.
pub fn tray_flyout(
    ctx: &egui::Context,
    data: &UiData,
    pause_minutes: u64,
    reveal: f32,
) -> FlyoutOut {
    let mut out = FlyoutOut::default();
    let p = pal_ctx(ctx);
    egui::CentralPanel::default()
        .frame(egui::Frame::new())
        .show(ctx, |ui| {
            ui.set_opacity(reveal);
            let card_h = flyout_card_height(data.status.connected.len());
            let rise = (1.0 - reveal) * FLYOUT_RISE;
            let rect = Rect::from_min_size(
                pos2(FLYOUT_GUTTER, FLYOUT_GUTTER + rise),
                vec2(FLYOUT_WIDTH, card_h),
            );
            paint_flyout_card(ui, p, rect);
            let mut card = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            card.spacing_mut().item_spacing = Vec2::ZERO;
            flyout_content(&mut card, data, pause_minutes, p, &mut out);
        });
    out
}

/// The card's shadow, fill, hairline and (dark) top highlight, and the footer bar.
fn paint_flyout_card(ui: &Ui, p: &Palette, rect: Rect) {
    let painter = ui.painter();
    let radius = CornerRadius::same(FLYOUT_RADIUS);
    painter.add(flyout_shadow(p).as_shape(rect, radius));
    painter.rect_filled(rect, radius, raised_fill(p));
    // The footer bar, a tone below the card.
    let footer =
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - FLY_FOOTER), rect.max).shrink(1.0);
    let bar = if p.dark {
        theme::mix(p.surface_2, p.bg, 0.55)
    } else {
        p.surface_2
    };
    painter.rect_filled(
        footer,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: FLYOUT_RADIUS - 1,
            se: FLYOUT_RADIUS - 1,
        },
        bar,
    );
    painter.hline(
        footer.x_range(),
        footer.top() - 0.5,
        Stroke::new(1.0_f32, p.line),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    if p.dark {
        // One light source above: a faint highlight along the top edge.
        painter.hline(
            rect.left() + 10.0..=rect.right() - 10.0,
            rect.top() + 1.5,
            Stroke::new(1.0_f32, Color32::from_white_alpha(15)),
        );
    }
}

fn flyout_content(
    ui: &mut Ui,
    data: &UiData,
    pause_minutes: u64,
    p: &Palette,
    out: &mut FlyoutOut,
) {
    let status = &data.status;
    let paused = status.paused_for.is_some();

    // Header: the Lens, the computer, a gear; under it where Gander stands.
    block(ui, FLY_HEADER, Layout::top_down(Align::Min), 16.0, |ui| {
        ui.add_space(14.0);
        block(ui, 32.0, Layout::left_to_right(Align::Center), 0.0, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let tile = glyphs::lens(ui, 32.0);
            if p.dark {
                // The Lens tile is as dark as the card: an edge keeps it from vanishing.
                ui.painter().rect_stroke(
                    tile.rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, p.outline.gamma_multiply(0.7)),
                    StrokeKind::Inside,
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(theme::heading(ui, "Gander").color(p.text_1));
                ui.add(
                    egui::Label::new(theme::label(ui, &status.host_name).color(p.text_3))
                        .truncate(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // The gear alone reads as a sun: it says what it is.
                let gear = Btn::new("Settings")
                    .icon(Icon::Gear)
                    .kind(Kind::Ghost)
                    .height(28.0);
                if ui.add(gear).clicked() {
                    out.open = Some(Page::Settings);
                }
            });
        });
        ui.add_space(10.0);
        let (dot, text) = status_line(data);
        // Someone looking is the one thing the flyout must always say (the pill and the kill switch
        // are for it): it wins over every blocker. Otherwise "Ready" only when nothing stands
        // between a device and this computer, and a problem gets the room to say what it is.
        let (dot, text) = match (dot, pages::home::blocker(data)) {
            (Dot::Live, _) => (dot, text),
            (_, Some(pages::home::Blocker::Firewall)) => {
                (Dot::Bad, pages::home::blocked_title(data).to_owned())
            }
            (Dot::Ok, None) => (dot, format!("Ready \u{b7} {}", lower_first(&text))),
            _ => (dot, text),
        };
        let chip = vec2(ui.available_width(), 28.0);
        let (rect, _) = ui.allocate_exact_size(chip, Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            if p.dark { p.surface_3 } else { p.surface_2 },
        );
        let mut inner = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        inner.spacing_mut().item_spacing.x = 8.0;
        widgets::status_dot(&mut inner, dot, 16.0);
        inner.add(egui::Label::new(theme::label(&inner, &text).color(p.text_1)).truncate());
    });
    hairline(ui, p);

    // Who is connected.
    let n = status.connected.len();
    block(
        ui,
        FLY_LABEL,
        Layout::left_to_right(Align::Center),
        16.0,
        |ui| {
            ui.label(theme::label(ui, "Connected now").color(p.text_2));
            if n > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::tabular(
                        ui,
                        &n.to_string(),
                        FontId::new(theme::LABEL, theme::medium(ui.ctx())),
                        p.text_3,
                    );
                });
            }
        },
    );
    if n == 0 {
        block(
            ui,
            FLY_EMPTY,
            Layout::left_to_right(Align::Center),
            16.0,
            |ui| {
                ui.label(theme::body(ui, "No device is connected.").color(p.text_2));
            },
        );
    }
    for d in status.connected.iter().take(FLY_MAX_ROWS) {
        device_row(ui, data, p, d, out);
    }
    if n > FLY_MAX_ROWS {
        block(
            ui,
            FLY_MORE,
            Layout::left_to_right(Align::Center),
            16.0,
            |ui| {
                ui.label(
                    theme::label(ui, format!("and {} more", n - FLY_MAX_ROWS)).color(p.text_3),
                );
            },
        );
    }
    ui.add_space(FLY_GAP);
    hairline(ui, p);

    // Quick actions and the kill switch, always in the same place.
    block(ui, FLY_ACTIONS, Layout::top_down(Align::Min), 12.0, |ui| {
        ui.add_space(12.0);
        let pause_label = if paused {
            "Resume now".to_owned()
        } else {
            format!("Pause {pause_minutes} min")
        };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        let half = (row.width() - 8.0) / 2.0;
        let cell = |i: f32| {
            Rect::from_min_size(
                pos2(row.left() + i * (half + 8.0), row.top()),
                vec2(half, 32.0),
            )
        };
        let mut left = ui.new_child(UiBuilder::new().max_rect(cell(0.0)));
        if left
            .add(Btn::new("Add a device").icon(Icon::Plus).full_width())
            .clicked()
        {
            out.add_device = true;
        }
        let mut right = ui.new_child(UiBuilder::new().max_rect(cell(1.0)));
        let pause = Btn::new(pause_label).icon(Icon::Pause).full_width();
        if right.add(pause).clicked() {
            out.toggle_pause = true;
        }
        ui.add_space(8.0);
        // Filled while someone is connected, an outline when nobody is: the same button in the
        // same place either way (it also closes pairing).
        let kind = if n > 0 {
            Kind::Danger
        } else {
            Kind::DangerOutline
        };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        let mut kill = ui.new_child(UiBuilder::new().max_rect(row));
        if kill
            .add(
                Btn::new("Disconnect everyone")
                    .kind(kind)
                    .icon(Icon::Power)
                    .full_width(),
            )
            .clicked()
        {
            out.kill = true;
        }
        ui.add_space(6.0);
        block(ui, 16.0, Layout::left_to_right(Align::Center), 0.0, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.label(theme::label(ui, "Ends every session and closes pairing").color(p.text_3));
            });
        });
    });

    // Footer: the one way into the window, and Quit.
    block(
        ui,
        FLY_FOOTER,
        Layout::left_to_right(Align::Center),
        8.0,
        |ui| {
            let open = Btn::new("Open Gander")
                .icon(Icon::Window)
                .kind(Kind::Ghost)
                .height(28.0);
            if ui.add(open).clicked() {
                out.open = Some(Page::Home);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let quit = Btn::new("Quit")
                    .kind(Kind::Ghost)
                    .height(28.0)
                    .name("Quit Gander");
                if ui.add(quit).clicked() {
                    out.quit = true;
                }
            });
        },
    );
}

fn hairline(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, p.line);
}

/// One connected device: a tile, its name, what it is doing and how it reaches this computer, and
/// Stop while it streams. A streaming row sits on `live_container`.
fn device_row(
    ui: &mut Ui,
    data: &UiData,
    p: &Palette,
    d: &super::controller::ConnectedDevice,
    out: &mut FlyoutOut,
) {
    let stream = data
        .status
        .stream
        .as_ref()
        .filter(|s| s.device_name == d.name);
    let path = data
        .network
        .peers
        .iter()
        .find(|pp| pp.device_name == d.name)
        .map(|pp| match pp.path {
            Some(gander_core::protocol::host::RelayState::Direct) => " \u{b7} direct",
            Some(_) => " \u{b7} relayed",
            None => "",
        })
        .unwrap_or("");
    let model = data
        .devices
        .iter()
        .find(|r| r.id == d.id)
        .map(|r| r.model.clone())
        .unwrap_or_default();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FLY_ROW), Sense::hover());
    if stream.is_some() {
        ui.painter().rect_filled(
            rect.shrink2(vec2(8.0, 2.0)),
            CornerRadius::same(8),
            p.live_container,
        );
    }
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(16.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 12.0;
    widgets::tile(&mut row, pages::shares::device_icon(&d.name, &model), 32.0);
    // The text block is exactly two lines tall, so the row centres it on the tile.
    let stop_room = if stream.is_some() { 12.0 + 52.0 } else { 0.0 };
    let text_w = (row.available_width() - stop_room).max(60.0);
    row.allocate_ui_with_layout(vec2(text_w, 36.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(theme::body_strong(ui, &d.name).color(p.text_1)).truncate());
        let (what, color) = match stream {
            // The row has Stop beside it; the route (direct, relayed) is for the browsing rows.
            Some(s) => (format!("Streaming {}", s.app_name), p.text_1),
            None => (format!("Browsing{path}"), p.text_2),
        };
        ui.add(egui::Label::new(theme::label(ui, what).color(color)).truncate());
    });
    if stream.is_some() {
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let stop = Btn::new("Stop")
                .kind(Kind::OnLive)
                .compact()
                .name("Stop stream");
            if ui.add(stop).clicked() {
                out.stop_stream = true;
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------
// The viewing pill
// ---------------------------------------------------------------------------------------------

/// Height of the pill, which is also the height of its window.
const PILL_HEIGHT: f32 = 36.0;
/// The widest the pill grows before its text is cut.
const PILL_MAX_WIDTH: f32 = 560.0;
const PILL_PAD_LEFT: f32 = 14.0;
const PILL_PAD_RIGHT: f32 = 4.0;
const PILL_STOP_WIDTH: f32 = 56.0;

/// "Pixel 9 is viewing PowerPoint".
fn pill_text(stream: &StreamSessionView) -> String {
    format!(
        "{} is viewing {}",
        stream.device_name,
        stream.viewing(&stream.app_name)
    )
}

/// The pill's own width: from the left edge, the dot, the sentence, a separator, room for the
/// elapsed time at its widest ("88:88", tabular), and Stop.
fn pill_width(ctx: &egui::Context, stream: &StreamSessionView) -> f32 {
    let font = FontId::new(theme::BODY, theme::medium(ctx));
    let text = ctx
        .fonts_mut(|f| f.layout_no_wrap(pill_text(stream), font.clone(), Color32::WHITE))
        .size()
        .x;
    let time = widgets::tabular_width(ctx, "88:88", &font);
    let w = PILL_PAD_LEFT
        + 12.0
        + 10.0
        + text
        // 8 either side of the 3 point separator dot.
        + 8.0
        + 3.0
        + 8.0
        + time
        + 10.0
        + PILL_STOP_WIDTH
        + PILL_PAD_RIGHT;
    w.min(PILL_MAX_WIDTH)
}

/// The pill window's size: exactly the pill, as wide as its sentence. No gutter: every point of
/// the window is the pill, so nothing around it takes a click.
pub fn pill_size(ctx: &egui::Context, stream: &StreamSessionView) -> Vec2 {
    vec2(pill_width(ctx, stream), PILL_HEIGHT)
}

/// The always-on-top pill: "Pixel 9 is viewing PowerPoint · 0:41" with Stop. It is the ink
/// capsule of the dark theme in both themes, because it floats above whatever is on screen; the
/// breathing orange dot is the only colour. It fills its window and has an outline instead of a
/// shadow. Returns whether Stop was clicked.
pub fn viewing_pill(
    ctx: &egui::Context,
    stream: &StreamSessionView,
    elapsed: Option<Duration>,
) -> bool {
    // The capsule is always dark ink.
    let p = &theme::DARK;
    let mut stop = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new())
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            let radius = CornerRadius::same((PILL_HEIGHT / 2.0) as u8);
            ui.painter().rect_filled(rect, radius, p.surface_2);
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0_f32, p.outline.gamma_multiply(0.6)),
                StrokeKind::Inside,
            );
            let mut row = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(rect.left() + PILL_PAD_LEFT, rect.top()),
                        pos2(rect.right() - PILL_PAD_RIGHT, rect.bottom()),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            row.spacing_mut().item_spacing.x = 10.0;
            widgets::live_dot(&mut row, p.live, PILL_HEIGHT);
            let font = FontId::new(theme::BODY, theme::medium(ctx));
            row.add(
                egui::Label::new(
                    egui::RichText::new(pill_text(stream))
                        .font(font.clone())
                        .color(p.text_1),
                )
                .truncate(),
            );
            if let Some(e) = elapsed {
                row.spacing_mut().item_spacing.x = 8.0;
                let (dot, _) = row.allocate_exact_size(vec2(3.0, PILL_HEIGHT), Sense::hover());
                row.painter().circle_filled(dot.center(), 1.5, p.text_3);
                widgets::tabular(&mut row, &format::countdown(e), font, p.text_2);
            }
            row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_stop(ui, p).clicked() {
                    stop = true;
                }
            });
        });
    stop
}

/// The pill's Stop: a 28 high capsule on a tone above the pill (it cannot be a [`Btn`], whose
/// corners are 8, inside a fully round capsule).
fn pill_stop(ui: &mut Ui, p: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(PILL_STOP_WIDTH, 28.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Stop stream"));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = motion::flag(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        motion::MICRO,
    );
    let press = response.is_pointer_button_down_on();
    let fill = theme::mix(
        theme::mix(p.surface_3, p.text_1, 0.06 + 0.08 * hover),
        p.bg,
        if press { 0.25 } else { 0.0 },
    );
    let radius = CornerRadius::same(14);
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Stop",
        FontId::new(theme::LABEL, theme::medium(ui.ctx())),
        p.text_1,
    );
    widgets::focus_ring(ui, &response, rect, radius);
    response
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::ui::controller::HostController as _;
    use crate::ui::demo::{Call, DemoController};
    use crate::ui::raster::{self, Backdrop};
    use crate::ui::toast::{NewToast, ToastQueue};

    fn stream() -> StreamSessionView {
        StreamSessionView {
            device_name: "Pixel 9".into(),
            file_name: "Q3 review deck.pptx".into(),
            app_name: "PowerPoint".into(),
            audio: false,
        }
    }

    fn toasts(extra: Vec<NewToast>) -> ToastQueue {
        let mut q = ToastQueue::new();
        let now = Instant::now();
        for t in extra {
            q.push(t, now);
        }
        q
    }

    fn new(kind: ToastKind, title: &str, body: &str) -> NewToast {
        NewToast {
            kind,
            title: title.into(),
            body: body.into(),
            action: ToastAction::None,
            detail: None,
        }
    }

    #[test]
    fn a_toast_is_as_tall_as_its_content_and_the_stack_fits_its_window() {
        let q = toasts(vec![
            new(ToastKind::Notice, "Listener paused", ""),
            new(
                ToastKind::PairingRequest("p".into()),
                "Pixel 9 wants to pair",
                "The code on it should read 411 430.",
            ),
            NewToast {
                // The approval prompt's own program line, visible and part of the height.
                detail: Some("Program: POWERPNT.EXE".into()),
                ..new(
                    ToastKind::StreamPrompt {
                        id: 1,
                        approval: true,
                    },
                    "Pixel 9 wants to open Q3 review deck.pptx in PowerPoint and has a very long name",
                    "It opens in PowerPoint, signed by Microsoft Corporation. Pixel 9 will see it \
                     and control it with the mouse and keyboard.",
                )
            },
        ]);
        let heights = headless(|ctx| {
            q.items()
                .iter()
                .map(|t| toast_height(ctx, t))
                .collect::<Vec<_>>()
        });
        // Content decides: no body and no buttons is short, a long body with three buttons tall.
        assert!(heights[0] < 80.0, "{heights:?}");
        assert!(heights[1] > heights[0] + 60.0, "{heights:?}");
        assert!(heights[2] > heights[1] + 20.0, "{heights:?}");
        // The window is the cards, the gaps and the gutters. The last card's last button ends one
        // bottom padding and a hairline above the bottom gutter: nothing clipped, nothing spare.
        let items = q.items().to_vec();
        let window = headless(|ctx| toast_stack_size(ctx, &items));
        assert_eq!(window.x, TOAST_WIDTH);
        let mut h = Harness::builder().with_size(window).build_ui(|ui| {
            let _ = toast_stack(ui.ctx(), &items);
        });
        theme::install(&h.ctx);
        h.run();
        // The program is a visible line (not a tooltip), above the buttons, inside its card.
        let program = h.get_by_label("Program: POWERPNT.EXE").rect();
        assert!(program.bottom() < h.get_by_label("Deny").rect().top());
        let deny = h.get_by_label("Deny").rect();
        let ends = window.y - GUTTER - TOAST_PAD_BOTTOM - 1.0;
        assert!(
            (deny.bottom() - ends).abs() <= 1.0,
            "the last button ends at {}, its card says {ends} (window {window:?})",
            deny.bottom()
        );
        // The first card starts under the top gutter and is not overlapped by the second.
        let dismiss: Vec<_> = h.get_all_by_label("Dismiss").map(|n| n.rect()).collect();
        assert_eq!(dismiss.len(), 3);
        assert!(dismiss[1].top() - dismiss[0].top() >= heights[0] + TOAST_GAP - 1.0);
    }

    #[test]
    fn toast_buttons_keep_their_labels_and_report_their_ids() {
        let q = toasts(vec![
            new(
                ToastKind::StreamPrompt {
                    id: 7,
                    approval: true,
                },
                "Pixel 9 wants to open a file",
                "Approve it.",
            ),
            new(
                ToastKind::PairingRequest("p".into()),
                "Pixel 9 wants to pair",
                "",
            ),
        ]);
        let items = q.items().to_vec();
        let mut h = Harness::builder()
            .with_size(vec2(TOAST_WIDTH, 400.0))
            .build_state(
                |ctx, got: &mut Vec<(u64, ToastAction)>| {
                    got.extend(toast_stack(ctx, &items));
                },
                Vec::new(),
            );
        theme::install(&h.ctx);
        h.run();
        for label in [
            "Allow once",
            "Always",
            "Deny",
            "Compare the code",
            "Dismiss",
        ] {
            h.get_all_by_label(label).next().expect(label);
        }
        h.get_by_label("Compare the code").click();
        h.run();
        assert!(
            h.state()
                .iter()
                .any(|(_, a)| *a == ToastAction::OpenAddDevice)
        );
    }

    fn flyout_harness(
        ctrl: Arc<DemoController>,
    ) -> Harness<'static, (Arc<DemoController>, FlyoutOut)> {
        let size = flyout_size(&ctrl.status());
        let mut h = Harness::builder().with_size(size).build_state(
            |ctx, (ctrl, out): &mut (Arc<DemoController>, FlyoutOut)| {
                let data = UiData::fetch(&**ctrl);
                let got = tray_flyout(ctx, &data, 10, 1.0);
                if got != FlyoutOut::default() {
                    *out = got;
                }
            },
            (ctrl, FlyoutOut::default()),
        );
        theme::install(&h.ctx);
        h.run();
        h
    }

    fn sample() -> Arc<DemoController> {
        Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()))
    }

    /// A firewall rule and Shields Up in the way, and nobody online.
    fn blocked() -> Arc<DemoController> {
        Arc::new(DemoController::sample_blocked_at(
            crate::ui::shot::fixed_now(),
        ))
    }

    #[test]
    fn the_flyout_opens_home_and_reaches_every_action() {
        let mut h = flyout_harness(sample());
        for label in [
            "Settings",
            "Add a device",
            "Pause 10 min",
            "Disconnect everyone",
            "Open Gander",
            "Quit Gander",
        ] {
            h.get_by_label(label);
        }
        h.get_by_label_contains("Pixel 9");
        h.get_by_label("Open Gander").click();
        h.run();
        assert_eq!(h.state().1.open, Some(Page::Home), "Home, not Shares");
        let mut h = flyout_harness(sample());
        h.get_by_label("Settings").click();
        h.run();
        assert_eq!(h.state().1.open, Some(Page::Settings));
        let mut h = flyout_harness(sample());
        h.get_by_label("Disconnect everyone").click();
        h.run();
        assert!(h.state().1.kill);
    }

    #[test]
    fn the_flyout_is_not_ready_while_a_firewall_rule_blocks_devices() {
        // A firewall rule is in the way and nobody is connected.
        let h = flyout_harness(blocked());
        h.get_by_label("Devices can't connect");
        assert!(h.query_by_label_contains("Ready").is_none());
        // With a device connected the same block is a maybe, in the same words as the sidebar.
        let ctrl = blocked();
        let mut status = ctrl.status();
        status
            .connected
            .push(crate::ui::controller::ConnectedDevice {
                id: gander_core::protocol::DeviceId::from(crate::ui::demo::PIXEL),
                name: "Pixel 9".into(),
            });
        ctrl.set_status(status);
        let h = flyout_harness(ctrl);
        h.get_by_label("Some devices may be blocked");
        // Nothing in the way: ready.
        let h = flyout_harness(sample());
        h.get_by_label_contains("Ready \u{b7} listening on Tailscale");
    }

    #[test]
    fn the_flyout_says_who_is_looking_whatever_else_is_wrong() {
        // A firewall problem; a stream on top of it must still be named first.
        let ctrl = blocked();
        ctrl.set_stream(Some(stream()));
        let h = flyout_harness(Arc::clone(&ctrl));
        h.get_by_label("Being viewed by Pixel 9");
        assert!(h.query_by_label("Devices can't connect").is_none());
        // And with no private network at all, or a paused listener: the same.
        ctrl.edit_network(|n| n.interface = None);
        let h = flyout_harness(Arc::clone(&ctrl));
        h.get_by_label("Being viewed by Pixel 9");
        let streaming_and_paused = blocked();
        streaming_and_paused.set_stream(Some(stream()));
        streaming_and_paused.pause_listener(Duration::from_secs(60));
        let h = flyout_harness(streaming_and_paused);
        h.get_by_label("Being viewed by Pixel 9");
    }

    #[test]
    fn a_streaming_device_has_its_own_stop_and_the_kill_switch_stays_put() {
        let ctrl = sample();
        ctrl.set_stream(Some(stream()));
        let mut h = flyout_harness(Arc::clone(&ctrl));
        h.get_by_label_contains("Streaming PowerPoint");
        h.get_by_label("Stop stream").click();
        h.run();
        assert!(h.state().1.stop_stream);
        assert!(
            ctrl.calls().iter().all(|c| *c != Call::StopStream),
            "the app decides"
        );
        // With nobody connected the kill switch is still there (and says so).
        let empty = Arc::new(DemoController::empty());
        let h = flyout_harness(empty);
        h.get_by_label("Disconnect everyone");
        h.get_by_label("No device is connected.");
    }

    #[test]
    fn the_flyout_is_exactly_as_tall_as_its_window_says() {
        for connected in [0usize, 1, 2, 6] {
            let ctrl = sample();
            let mut status = ctrl.status();
            let one = status.connected.first().cloned();
            status.connected = (0..connected)
                .map(|i| {
                    let mut d = one.clone().expect("the sample has a connected device");
                    d.name = format!("Device {i}");
                    d
                })
                .collect();
            let want = flyout_size(&status);
            let data = {
                let mut d = UiData::fetch(&*ctrl);
                d.status = status;
                d
            };
            let mut h = Harness::builder().with_size(want).build_ui(move |ui| {
                let _ = tray_flyout(ui.ctx(), &data, 10, 1.0);
            });
            theme::install(&h.ctx);
            h.run();
            // Quit sits centred in the footer: its bottom is 8 above the card's bottom.
            let quit = h.get_by_label("Quit Gander").rect();
            let ends = want.y - FLYOUT_GUTTER - 8.0;
            assert!(
                (quit.bottom() - ends).abs() <= 1.0,
                "{connected} devices: the footer button ends at {}, the window says {ends}",
                quit.bottom()
            );
            assert!(quit.right() <= want.x - FLYOUT_GUTTER, "{quit:?}");
        }
        assert_eq!(FLYOUT_WIDTH, 320.0);
    }

    #[test]
    fn the_pill_is_round_with_clear_corners_and_names_who_is_looking() {
        let s = stream();
        let size = headless(|ctx| pill_size(ctx, &s));
        assert!(size.x > 260.0 && size.x < 460.0, "{size:?}");
        let img = raster::render_over(
            (size.x.ceil() as u32, size.y.ceil() as u32),
            1.0,
            false,
            Backdrop::Transparent,
            |ctx| {
                let _ = viewing_pill(ctx, &s, Some(Duration::from_secs(41)));
            },
        );
        // The window is the pill, nothing around it: no gutter to swallow a click.
        assert_eq!(size.y, PILL_HEIGHT);
        // Its corners are the capsule's rounded ends: clear. Its middle and the middle of its
        // left end are solid ink.
        assert_eq!(img.pixel(0, 0)[3], 0);
        assert_eq!(img.pixel(1, 1)[3], 0, "the pill's corner");
        assert_eq!(img.pixel(size.x as u32 - 2, size.y as u32 - 2)[3], 0);
        assert_eq!(img.pixel(size.x as u32 / 2, size.y as u32 - 3)[3], 255);
        assert_eq!(img.pixel(3, size.y as u32 / 2)[3], 255);
    }

    #[test]
    fn the_pills_stop_ends_the_stream() {
        let s = stream();
        let mut h = Harness::builder().with_size(vec2(420.0, 60.0)).build_state(
            |ctx, stopped: &mut bool| {
                *stopped |= viewing_pill(ctx, &stream(), Some(Duration::from_secs(41)));
            },
            false,
        );
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Stop stream").click();
        h.run();
        assert!(*h.state());
        let _ = s;
    }

    #[test]
    fn a_reveal_runs_from_nothing_to_whole_and_is_instant_without_motion() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            // Motion is off until someone says so.
            assert_eq!(reveal(ctx, Instant::now()), 1.0);
            motion::set_enabled(ctx, true);
            let now = reveal(ctx, Instant::now());
            assert!(now < 0.2, "{now}");
            let later = reveal(ctx, Instant::now() - Duration::from_millis(400));
            assert_eq!(later, 1.0);
        });
    }
}
