// SPDX-License-Identifier: Apache-2.0
//! The components of the Slate & Signal host UI (docs/design/2026-12-19-slate-and-signal.md,
//! section 4.3): buttons, toggle, checkbox, dropdown, segmented control, status line, cards,
//! setting rows, infobars, the page header, empty states, a simple table, and the text helpers
//! `tabular` and `middle_ellipsis`. Every interactive one carries an accessible name, so Narrator
//! and the kittest tests find it by label, a 2 px `accent` focus ring ([`focus_ring`]) and a
//! pointer cursor; hover and press tween through [`motion`] (instant when motion is off).

use std::hash::Hash;

use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, WidgetText, WidgetType,
};

use super::glyphs::{self, Icon};
use super::motion::{self, MICRO};
use super::theme::{self, Palette, pal};

/// A 2 px `accent` ring, 2 px outside `rect`, while `response` has keyboard focus (egui gives
/// focus to a clickable widget only through Tab or an explicit request, never by a mouse click).
/// Call it from every interactive widget after painting it.
pub fn focus_ring(ui: &Ui, response: &Response, rect: egui::Rect, radius: impl Into<CornerRadius>) {
    if response.has_focus() {
        let p = pal(ui);
        ui.painter().rect_stroke(
            rect.expand(2.0),
            radius,
            Stroke::new(2.0_f32, p.accent),
            StrokeKind::Outside,
        );
    }
}

/// What a button looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Ink fill (the one command of a screen).
    Primary,
    /// `surface_1` with a hairline.
    Secondary,
    /// `surface_3` fill, no edge.
    Tonal,
    /// No fill, no edge.
    Ghost,
    /// Red fill (Disconnect everyone in the tray flyout).
    Danger,
    /// Red outline (Revoke, Disconnect everyone in the nav).
    DangerOutline,
    /// Ink text on the live orange (Stop on a live card).
    OnLive,
}

impl Kind {
    /// The old name of [`Kind::Secondary`].
    #[allow(non_upper_case_globals)]
    pub const Standard: Kind = Kind::Secondary;
}

/// A button. `Btn::new("Save").kind(Kind::Primary).icon(Icon::Plus)`.
#[derive(Debug, Clone)]
pub struct Btn {
    text: String,
    icon: Option<Icon>,
    kind: Kind,
    min_width: f32,
    height: f32,
    full_width: bool,
    name: Option<String>,
}

/// Height of a button (28 when [`Btn::compact`]).
const BTN_HEIGHT: f32 = 32.0;
const BTN_HEIGHT_COMPACT: f32 = 28.0;
/// Radius of every control (spec 3.3).
const CONTROL_RADIUS: u8 = 8;

impl Btn {
    /// A secondary button.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            kind: Kind::Secondary,
            min_width: 0.0,
            height: BTN_HEIGHT,
            full_width: false,
            name: None,
        }
    }

    /// Its look.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// An icon before the text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// At least this wide.
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }

    /// This tall (32 by default).
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// The compact size, 28 high.
    pub fn compact(mut self) -> Self {
        self.height = BTN_HEIGHT_COMPACT;
        self
    }

    /// As wide as the space it is in.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// The accessible name, when it should say more than the text ("Revoke Pixel 9").
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

/// The colours of a button: at rest, hovered and pressed, plus its edge and text.
struct Look {
    fill: Color32,
    hover: Color32,
    press: Color32,
    edge: Color32,
    edge_hover: Color32,
    text: Color32,
}

fn look(p: &Palette, kind: Kind) -> Look {
    // Solid fills move a little away from their rest tone: lighter when hovered, darker when
    // pressed (in the dark theme the ink is the light colour, so both go toward the dark one).
    let solid = |fill: Color32, text: Color32| {
        let lighter = if p.dark { p.on_primary } else { Color32::WHITE };
        let darker = if p.dark { p.on_primary } else { Color32::BLACK };
        Look {
            fill,
            hover: theme::mix(fill, lighter, 0.10),
            press: theme::mix(fill, darker, 0.18),
            edge: Color32::TRANSPARENT,
            edge_hover: Color32::TRANSPARENT,
            text,
        }
    };
    match kind {
        Kind::Primary => solid(p.primary, p.on_primary),
        Kind::Danger => solid(p.danger, p.on_primary),
        Kind::OnLive => Look {
            fill: p.live,
            hover: theme::mix(p.live, Color32::WHITE, 0.12),
            press: theme::mix(p.live, Color32::BLACK, 0.15),
            edge: Color32::TRANSPARENT,
            edge_hover: Color32::TRANSPARENT,
            text: p.on_live,
        },
        Kind::Secondary => Look {
            fill: p.surface_1,
            hover: p.surface_2,
            press: p.surface_3,
            edge: p.line,
            edge_hover: p.outline,
            text: p.text_1,
        },
        Kind::Tonal => Look {
            fill: p.surface_3,
            hover: theme::mix(p.surface_3, p.text_1, 0.07),
            press: theme::mix(p.surface_3, p.text_1, 0.14),
            edge: Color32::TRANSPARENT,
            edge_hover: Color32::TRANSPARENT,
            text: p.text_1,
        },
        Kind::Ghost => Look {
            fill: Color32::TRANSPARENT,
            hover: p.surface_3.gamma_multiply(0.6),
            press: p.surface_3,
            edge: Color32::TRANSPARENT,
            edge_hover: Color32::TRANSPARENT,
            text: p.text_1,
        },
        Kind::DangerOutline => Look {
            fill: Color32::TRANSPARENT,
            hover: p.danger_c,
            press: theme::mix(p.danger_c, p.danger, 0.15),
            edge: p.danger.gamma_multiply(0.55),
            edge_hover: p.danger,
            text: p.danger,
        },
    }
}

impl Widget for Btn {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = pal(ui);
        let lk = look(p, self.kind);
        let galley = WidgetText::from(theme::label(ui, &self.text)).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        );
        let icon_size = 16.0;
        let gap = if self.text.is_empty() { 0.0 } else { 6.0 };
        let icon_w = if self.icon.is_some() {
            icon_size + gap
        } else {
            0.0
        };
        let pad = if self.height <= BTN_HEIGHT_COMPACT {
            12.0
        } else {
            14.0
        };
        let mut width = (galley.size().x + icon_w + pad * 2.0).max(self.min_width);
        if self.full_width {
            width = width.max(ui.available_width());
        }
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, self.height), Sense::click());
        let enabled = ui.is_enabled();
        let label = self.name.clone().unwrap_or_else(|| self.text.clone());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label));
        let response = if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        if ui.is_rect_visible(rect) {
            let ctx = ui.ctx();
            let hover_t = motion::flag(
                ctx,
                response.id.with("hover"),
                enabled && response.hovered(),
                MICRO,
            );
            let press_t = motion::flag(
                ctx,
                response.id.with("press"),
                enabled && response.is_pointer_button_down_on(),
                MICRO,
            );
            let fill = theme::mix(theme::mix(lk.fill, lk.hover, hover_t), lk.press, press_t);
            let edge = theme::mix(lk.edge, lk.edge_hover, hover_t);
            let alpha = if enabled { 1.0 } else { 0.45 };
            let radius = CornerRadius::same(CONTROL_RADIUS);
            let painter = ui.painter();
            painter.rect(
                rect,
                radius,
                fill.gamma_multiply(alpha),
                Stroke::new(1.0_f32, edge.gamma_multiply(alpha)),
                StrokeKind::Inside,
            );
            focus_ring(ui, &response, rect, radius);
            let painter = ui.painter();
            let text_color = lk.text.gamma_multiply(alpha);
            let content_w = galley.size().x + icon_w;
            let mut x = rect.center().x - content_w / 2.0;
            if let Some(icon) = self.icon {
                let r = egui::Rect::from_center_size(
                    egui::pos2(x + icon_size / 2.0, rect.center().y),
                    Vec2::splat(icon_size),
                );
                glyphs::paint(painter, r, icon, text_color);
                x += icon_w;
            }
            let pos = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
            painter.galley(pos, galley, text_color);
        }
        response
    }
}

/// A toggle switch (36 x 20, in a 24 px high hit area). The knob slides in 100 ms. `label` is its
/// accessible name (the setting's title).
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (hit, response) = ui.allocate_exact_size(Vec2::new(36.0, 24.0), Sense::click());
    let mut response = response;
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, value, label));
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if ui.is_rect_visible(hit) {
        let p = pal(ui);
        let rect = egui::Rect::from_center_size(hit.center(), Vec2::new(36.0, 20.0));
        let t = motion::flag(ui.ctx(), response.id.with("knob"), value, MICRO);
        let radius = CornerRadius::same(10);
        let alpha = if enabled { 1.0 } else { 0.45 };
        let painter = ui.painter();
        // Track: an outlined slot that fills with ink as the knob arrives.
        painter.rect(
            rect,
            radius,
            theme::mix(Color32::TRANSPARENT, p.primary, t).gamma_multiply(alpha),
            Stroke::new(
                1.0_f32,
                theme::mix(p.outline, p.primary, t).gamma_multiply(alpha),
            ),
            StrokeKind::Inside,
        );
        let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
        painter.circle_filled(
            egui::pos2(x, rect.center().y),
            6.0,
            theme::mix(p.text_2, p.on_primary, t).gamma_multiply(alpha),
        );
        if enabled && response.hovered() {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0_f32, p.text_1.gamma_multiply(0.35)),
                StrokeKind::Outside,
            );
        }
        focus_ring(ui, &response, rect, radius);
    }
    response
}

/// A checkbox (16 x 16, radius 4, ink when ticked, in a 24 px hit area). `label` is its
/// accessible name.
pub fn check(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (hit, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let mut response = response;
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, value, label));
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if ui.is_rect_visible(hit) {
        let p = pal(ui);
        let b = egui::Rect::from_center_size(hit.center(), Vec2::splat(16.0));
        let alpha = if enabled { 1.0 } else { 0.35 };
        let t = motion::flag(ui.ctx(), response.id.with("tick"), value, MICRO);
        let hover = motion::flag(
            ui.ctx(),
            response.id.with("hover"),
            enabled && response.hovered(),
            MICRO,
        );
        let rest = theme::mix(p.surface_1, p.surface_2, hover);
        let radius = CornerRadius::same(4);
        let painter = ui.painter();
        painter.rect(
            b,
            radius,
            theme::mix(rest, p.primary, t).gamma_multiply(alpha),
            Stroke::new(
                1.0_f32,
                theme::mix(p.text_2, p.primary, t).gamma_multiply(alpha),
            ),
            StrokeKind::Inside,
        );
        if t > 0.01 {
            glyphs::paint(
                painter,
                b.shrink(2.0),
                Icon::Check,
                p.on_primary.gamma_multiply(alpha * t),
            );
        }
        focus_ring(ui, &response, b, radius);
    }
    response
}

/// The state a status line shows (colour plus shape plus word).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    /// Filled green dot.
    Ok,
    /// Hollow ring, muted.
    Off,
    /// Filled amber dot.
    Warn,
    /// Filled red dot.
    Bad,
    /// Orange dot with a breathing halo: something is looking.
    Live,
}

/// The colour of a status dot (the live dot paints its own halo).
fn dot_color(p: &Palette, dot: Dot) -> Color32 {
    match dot {
        Dot::Ok => p.success,
        Dot::Off => p.text_3,
        Dot::Warn => p.warning,
        Dot::Bad => p.danger,
        Dot::Live => p.live_text,
    }
}

/// The live dot at `center`: an orange dot whose halo breathes, the one repeating motion of the
/// host's windows. Call it only while live content is on screen, because it schedules its own
/// frames. `dot` is `live` on a neutral surface and `live_text` on `live_container`, where the
/// plain orange would fall under 3:1.
pub fn paint_live_dot(ui: &Ui, center: egui::Pos2, dot: Color32) {
    let b = motion::breathe(ui.ctx(), ui.id().with("live-dot"));
    ui.painter()
        .circle_filled(center, 5.0 + 2.0 * b, dot.gamma_multiply(0.14 + 0.22 * b));
    ui.painter().circle_filled(center, 4.0, dot);
}

/// The live dot in its own 12 px wide cell, `height` high (see [`paint_live_dot`] for the colour).
pub fn live_dot(ui: &mut Ui, color: Color32, height: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(12.0, height), Sense::hover());
    paint_live_dot(ui, rect.center(), color);
    response
}

/// A status dot in a 12 px wide cell `height` high: filled for ok, warn and bad, a hollow ring for
/// off, the breathing orange dot for live. Never colour alone: put words next to it.
pub fn status_dot(ui: &mut Ui, dot: Dot, height: f32) -> Response {
    let p = pal(ui);
    let color = dot_color(p, dot);
    if dot == Dot::Live {
        return live_dot(ui, p.live, height);
    }
    let (rect, response) = ui.allocate_exact_size(Vec2::new(12.0, height), Sense::hover());
    let c = rect.center();
    if dot == Dot::Off {
        ui.painter()
            .circle_stroke(c, 3.0, Stroke::new(2.0_f32, color));
    } else {
        ui.painter().circle_filled(c, 4.0, color);
    }
    response
}

/// A status line: dot and words. `size` is the text size.
pub fn status(ui: &mut Ui, dot: Dot, text: &str, size: f32) -> Response {
    let p = pal(ui);
    let color = dot_color(p, dot);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        status_dot(ui, dot, size + 4.0);
        let rt = if dot == Dot::Live {
            theme::semi(ui, text, size, color)
        } else {
            theme::text(text, size, color)
        };
        ui.label(rt);
    })
    .response
}

/// A card: `surface_1`, a hairline, radius 10, the e1 shadow in the light theme, full width.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, Margin::symmetric(16, 12), add)
}

/// A card with a chosen margin.
pub fn card_with<R>(ui: &mut Ui, margin: Margin, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface_1)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .shadow(theme::shadow_e1(p))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A section heading above a group of rows ("General", "Who can use this share"): 32 above (none
/// when it is the first thing in its container), 12 below. Both gaps are the whole distance to
/// the neighbour, the item spacing included.
pub fn section(ui: &mut Ui, text: &str) {
    let spacing = ui.spacing().item_spacing.y;
    if ui.cursor().top() > ui.max_rect().top() + 0.5 {
        ui.add_space(32.0 - spacing);
    }
    let p = pal(ui);
    ui.label(theme::heading(ui, text).color(p.text_1));
    ui.add_space(12.0 - spacing);
}

/// A settings card, 52 high: icon, title (body strong), description (`text_2`), and a control on
/// the right. Rows sit 8 apart (the item spacing). Returns the card's response.
pub fn setting_row(
    ui: &mut Ui,
    icon: Option<Icon>,
    title: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) -> Response {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface_1)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .shadow(theme::shadow_e1(p))
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // 52 in all: 34 here, 16 of margin and the two hairlines.
            ui.set_min_height(34.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                if let Some(icon) = icon {
                    glyphs::icon(ui, icon, 20.0, p.text_2);
                }
                trailing(
                    ui,
                    true,
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(theme::body_strong(ui, title).color(p.text_1));
                        if !desc.is_empty() {
                            ui.label(theme::text(desc, theme::LABEL, p.text_2));
                        }
                    },
                    control,
                );
            });
        })
        .response
}

/// The widest a setting's description grows, so a long sentence wraps at a readable measure
/// instead of running to the controls (spec rulebook 11: at most about 60 characters).
const SETTING_DESC_WIDTH: f32 = 460.0;

/// One row of a settings card (see [`group_card`]): an icon column that is always 20 px wide, so
/// the titles line up whether or not a row has an icon, then the title (body strong) with its
/// description (`text_2`, wrapped at a readable measure), and the control on the right. A hairline
/// above every row but the first. 48 high, 52 or more with a description. One card holds a whole
/// section; rows are separated by hairlines, not by gaps.
pub fn setting_line(
    ui: &mut Ui,
    first: bool,
    icon: Option<Icon>,
    title: &str,
    desc: &str,
    control: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    group_row_with(
        ui,
        first,
        desc.is_empty(),
        |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (cell, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                if let Some(icon) = icon {
                    glyphs::paint(ui.painter(), cell, icon, p.text_2);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_max_width(ui.available_width().min(SETTING_DESC_WIDTH));
                    ui.label(theme::body_strong(ui, title).color(p.text_1));
                    if !desc.is_empty() {
                        ui.add(
                            egui::Label::new(theme::label(ui, desc).color(p.text_2))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    }
                });
            });
        },
        control,
    );
}

/// A block of text on the left that wraps, and widgets on the right, side by side in the space
/// left. The right side's width is remembered from the previous frame (egui lays out in one pass),
/// so the left side wraps where the right side begins. `centre`: the right side is centred on the
/// left block's height, else top aligned.
pub fn trailing(
    ui: &mut Ui,
    centre: bool,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    let id = ui.id().with(("gander-trailing", ui.next_auto_id()));
    let right_w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
    let total = ui.available_width();
    let gap = if right_w > 0.0 { 12.0 } else { 0.0 };
    let left_w = (total - right_w - gap).max(60.0);
    let row = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let left_rect = ui
            .allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                left(ui);
            })
            .response
            .rect;
        let align = if centre { Align::Center } else { Align::Min };
        // The whole row, so the right side is measured at its natural width (it is laid out
        // right to left, so it only covers the left block when the row is too narrow).
        let room = egui::Rect::from_min_max(
            left_rect.left_top(),
            egui::pos2(
                left_rect.left() + total,
                left_rect.bottom().max(left_rect.top() + 30.0),
            ),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(room)
                .layout(Layout::right_to_left(align)),
        );
        right(&mut child);
        let used = child.min_rect();
        ui.advance_cursor_after_rect(used);
        used.width()
    });
    let measured = if row.inner > 0.5 { row.inner } else { 0.0 };
    if (measured - right_w).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, measured));
        ui.ctx().request_discard("trailing width changed");
    }
}

/// The colour family of an infobar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    /// `surface_1`, quiet icon.
    Neutral,
    /// Information: `accent_container`, teal icon.
    Info,
    /// Green.
    Ok,
    /// Amber.
    Warn,
    /// Red.
    Danger,
    /// Someone is looking: `live_container`, orange icon.
    Live,
}

/// An infobar: tinted fill, a hairline, an icon in the tone colour, a medium title and body text
/// in `text_1`. Either text may be empty.
pub fn infobar(ui: &mut Ui, bar: Bar, icon: Icon, title: &str, body: &str) {
    infobar_with(ui, bar, icon, title, body, |_| {});
}

/// [`infobar`] with buttons on the right.
pub fn infobar_with(
    ui: &mut Ui,
    bar: Bar,
    icon: Icon,
    title: &str,
    body: &str,
    buttons: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    let (fill, tint) = match bar {
        Bar::Neutral => (p.surface_1, p.text_2),
        Bar::Info => (p.accent_container, p.accent),
        Bar::Ok => (p.success_c, p.success),
        Bar::Warn => (p.warning_c, p.warning),
        Bar::Danger => (p.danger_c, p.danger),
        Bar::Live => (p.live_container, p.live_text),
    };
    let edge = if bar == Bar::Neutral {
        p.line
    } else {
        theme::mix(fill, tint, 0.22)
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, edge))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                glyphs::icon(ui, icon, 18.0, tint);
                trailing(
                    ui,
                    true,
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if !title.is_empty() {
                            ui.label(theme::body_strong(ui, title).color(p.text_1));
                        }
                        if !body.is_empty() {
                            ui.label(theme::body(ui, body).color(p.text_1));
                        }
                    },
                    buttons,
                );
            });
        });
}

/// The page header: a Display title, a one-line explanation in `text_2`, and the page's one
/// primary action on the right.
pub fn page_header(ui: &mut Ui, title: &str, sub: &str, right: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    trailing(
        ui,
        false,
        |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(theme::display(ui, title).color(p.text_1));
            if !sub.is_empty() {
                ui.label(theme::body(ui, sub).color(p.text_2));
            }
        },
        right,
    );
    ui.add_space(24.0 - ui.spacing().item_spacing.y);
}

/// A device's tile: a rounded square in `surface_3` with the icon.
pub fn tile(ui: &mut Ui, icon: Icon, size: f32) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same((size / 4.3) as u8), p.surface_3);
    glyphs::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), Vec2::splat(size * 0.46)),
        icon,
        p.text_2,
    );
}

/// An empty state: the Lens mark at 48 px, muted, a title (the sentence, Heading type: 14 px
/// semibold, `text_1`), and the one action (the closure adds it, usually a primary [`Btn`], and
/// may put a sentence of Body type, 13 px `text_2`, before it).
pub fn empty_state(ui: &mut Ui, sentence: &str, action: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        glyphs::lens_muted(ui, 48.0);
        ui.add_space(12.0);
        ui.add(
            egui::Label::new(theme::heading(ui, sentence).color(p.text_1))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
        ui.add_space(8.0);
        action(ui);
        ui.add_space(24.0);
    });
}

/// One column of a [`table_row`].
#[derive(Debug, Clone, Copy)]
pub struct Col {
    /// Width in points; the last column takes what is left.
    pub width: f32,
    /// Centred (checkbox columns) rather than left aligned.
    pub centred: bool,
}

/// A table row: `cell(i, ui)` draws column `i`; a hairline goes under the row. `tint` fills a
/// column's cell (the Stream column when on).
pub fn table_row(
    ui: &mut Ui,
    cols: &[Col],
    height: f32,
    tint: impl Fn(usize) -> Option<Color32>,
    mut cell: impl FnMut(usize, &mut Ui),
) {
    let p = pal(ui);
    let top = ui.cursor().top();
    let full = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut used = 0.0;
        for (i, c) in cols.iter().enumerate() {
            let w = if i + 1 == cols.len() {
                (full - used).max(20.0)
            } else {
                c.width
            };
            used += w;
            let layout = if c.centred {
                Layout::centered_and_justified(egui::Direction::LeftToRight)
            } else {
                Layout::left_to_right(Align::Center)
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
            if let Some(fill) = tint(i) {
                ui.painter().rect_filled(rect, 0, fill);
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                    .layout(layout),
            );
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            cell(i, &mut child);
        }
    });
    let y = top + height;
    let x = ui.min_rect().left();
    ui.painter()
        .hline(x..=x + full, y, Stroke::new(1.0_f32, p.line));
}

/// A table header row: Label text in `text_2`, with a stronger rule.
pub fn table_header(ui: &mut Ui, cols: &[Col], titles: &[&str]) {
    let p = pal(ui);
    let top = ui.cursor().top();
    let full = ui.available_width();
    table_row(
        ui,
        cols,
        30.0,
        |_| None,
        |i, ui| {
            if let Some(t) = titles.get(i) {
                ui.label(theme::label(ui, *t).color(p.text_2));
            }
        },
    );
    let x = ui.min_rect().left();
    ui.painter()
        .hline(x..=x + full, top + 30.0, Stroke::new(1.0_f32, p.outline));
}

/// A segmented control; returns whether the choice changed. A `surface_2` track with the chosen
/// option raised on it (tone, not colour).
pub fn segmented(ui: &mut Ui, selected: &mut usize, options: &[&str]) -> bool {
    let p = pal(ui);
    let mut changed = false;
    let frame = egui::Frame::new()
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .fill(p.surface_2)
        .inner_margin(Margin::same(2));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            for (i, o) in options.iter().enumerate() {
                let on = *selected == i;
                let galley = WidgetText::from(theme::label(ui, *o)).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Button,
                );
                let size = Vec2::new(galley.size().x + 24.0, 28.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *o));
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                if resp.clicked() && !on {
                    *selected = i;
                    changed = true;
                }
                let radius = CornerRadius::same(CONTROL_RADIUS - 2);
                let t = motion::flag(ui.ctx(), resp.id.with("on"), on, MICRO);
                let hover = motion::flag(
                    ui.ctx(),
                    resp.id.with("hover"),
                    resp.hovered() && !on,
                    MICRO,
                );
                let raised = if p.dark { p.surface_3 } else { p.surface_1 };
                let fill = theme::mix(
                    theme::mix(Color32::TRANSPARENT, p.surface_3.gamma_multiply(0.6), hover),
                    raised,
                    t,
                );
                let painter = ui.painter();
                painter.rect_filled(rect, radius, fill);
                let color = theme::mix(p.text_2, p.text_1, t);
                painter.galley(rect.center() - galley.size() / 2.0, galley, color);
                focus_ring(ui, &resp, rect, radius);
            }
        });
    });
    changed
}

/// A dropdown: a 32 px button showing the chosen option and a chevron; a click opens a menu (an
/// e2 surface, a check on the chosen row). Returns the button's response, marked changed when
/// `selected` moved. It reports as a combo box whose value is `selected_label`, so tests find it
/// with `get_by_value`. `id_salt` must be unique among the dropdowns of a window.
pub fn dropdown(
    ui: &mut Ui,
    id_salt: impl Hash,
    selected_label: &str,
    options: &[&str],
    selected: &mut usize,
) -> Response {
    let p = pal(ui);
    let width = ui.spacing().combo_width;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, BTN_HEIGHT), Sense::click());
    let id = ui.make_persistent_id(id_salt);
    // The popup keeps its open state under the button's own id.
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::new(WidgetType::ComboBox);
        info.enabled = enabled;
        info.current_text_value = Some(selected_label.to_owned());
        info
    });
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if ui.is_rect_visible(rect) {
        let hover = motion::flag(
            ui.ctx(),
            id.with("hover"),
            enabled && (response.hovered() || open),
            MICRO,
        );
        let radius = CornerRadius::same(CONTROL_RADIUS);
        let edge = if open { p.accent } else { p.outline };
        ui.painter().rect(
            rect,
            radius,
            theme::mix(p.surface_1, p.surface_2, hover),
            Stroke::new(1.0_f32, edge),
            StrokeKind::Inside,
        );
        let galley = WidgetText::from(theme::body(ui, selected_label)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width() - 12.0 - 8.0 - 16.0 - 8.0,
            egui::TextStyle::Button,
        );
        let painter = ui.painter();
        painter.galley(
            egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
            galley,
            p.text_1,
        );
        glyphs::paint(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.right() - 16.0, rect.center().y),
                Vec2::splat(14.0),
            ),
            Icon::ChevDown,
            p.text_2,
        );
        focus_ring(ui, &response, rect, radius);
    }
    let menu_frame = egui::Frame::new()
        .fill(if p.dark { p.surface_2 } else { p.surface_1 })
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .shadow(theme::shadow_e2(p))
        .inner_margin(Margin::same(4));
    let mut chosen = None;
    egui::Popup::menu(&response)
        .gap(4.0)
        .width(width)
        .frame(menu_frame)
        .show(|ui| {
            ui.set_min_width(width - 8.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, option) in options.iter().enumerate() {
                if dropdown_row(ui, option, i == *selected).clicked() {
                    chosen = Some(i);
                }
            }
        });
    let mut response = response;
    if let Some(i) = chosen.filter(|i| i != selected) {
        *selected = i;
        response.mark_changed();
    }
    response
}

/// One row of a dropdown menu: 32 px, the label, a check when chosen.
fn dropdown_row(ui: &mut Ui, text: &str, chosen: bool) -> Response {
    let p = pal(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, chosen, text));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let radius = CornerRadius::same(6);
    let painter = ui.painter();
    if resp.hovered() || resp.has_focus() {
        painter.rect_filled(rect, radius, p.surface_3.gamma_multiply(0.6));
    }
    let galley = WidgetText::from(if chosen {
        theme::body_strong(ui, text)
    } else {
        theme::body(ui, text)
    })
    .into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - 8.0 - 28.0,
        egui::TextStyle::Button,
    );
    let painter = ui.painter();
    painter.galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text_1,
    );
    if chosen {
        glyphs::paint(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.right() - 16.0, rect.center().y),
                Vec2::splat(14.0),
            ),
            Icon::Check,
            p.text_1,
        );
    }
    focus_ring(ui, &resp, rect, radius);
    resp
}

/// One entry of a [`more_menu`].
#[derive(Debug, Clone, Copy)]
pub struct MenuItem<'a> {
    /// What the row says ("Revoke...").
    pub text: &'a str,
    /// Its accessible name, when it should say more than the text ("Revoke Pixel 9").
    pub name: &'a str,
    /// A destructive entry: its text is `danger`.
    pub danger: bool,
}

/// A "More" button, a 28 px ghost square with the three-dot glyph, that opens a menu (an e2
/// surface like the dropdown's) of rarely used or destructive commands, so a card does not carry a
/// red button on every row. `name` is the button's accessible name ("More actions for Pixel 9").
/// Returns the index of the entry that was clicked this frame.
pub fn more_menu(ui: &mut Ui, name: &str, items: &[MenuItem<'_>]) -> Option<usize> {
    let p = pal(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BTN_HEIGHT_COMPACT), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if ui.is_rect_visible(rect) {
        let hover = motion::flag(
            ui.ctx(),
            response.id.with("hover"),
            enabled && (response.hovered() || open),
            MICRO,
        );
        let radius = CornerRadius::same(CONTROL_RADIUS);
        let painter = ui.painter();
        painter.rect_filled(rect, radius, p.surface_3.gamma_multiply(0.6 * hover));
        glyphs::paint(
            painter,
            egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
            Icon::More,
            theme::mix(p.text_2, p.text_1, hover),
        );
        focus_ring(ui, &response, rect, radius);
    }
    let menu_frame = egui::Frame::new()
        .fill(if p.dark { p.surface_2 } else { p.surface_1 })
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .shadow(theme::shadow_e2(p))
        .inner_margin(Margin::same(4));
    let mut chosen = None;
    egui::Popup::menu(&response)
        .gap(4.0)
        .align(egui::RectAlign::BOTTOM_END)
        .width(176.0)
        .frame(menu_frame)
        .show(|ui| {
            ui.set_min_width(168.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, item) in items.iter().enumerate() {
                if menu_row(ui, item).clicked() {
                    chosen = Some(i);
                }
            }
        });
    chosen
}

/// One row of a [`more_menu`]: 32 px, the text, `danger` for a destructive one.
fn menu_row(ui: &mut Ui, item: &MenuItem<'_>) -> Response {
    let p = pal(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, item.name));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let radius = CornerRadius::same(6);
    if resp.hovered() || resp.has_focus() {
        let wash = if item.danger {
            p.danger_c
        } else {
            p.surface_3.gamma_multiply(0.6)
        };
        ui.painter().rect_filled(rect, radius, wash);
    }
    let color = if item.danger { p.danger } else { p.text_1 };
    let galley = WidgetText::from(theme::body(ui, item.text).color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - 16.0,
        egui::TextStyle::Button,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    focus_ring(ui, &resp, rect, radius);
    resp
}

/// A small muted caption.
pub fn caption(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(theme::caption(ui, text).color(p.text_3));
}

/// A field label above an input ("Name devices see").
pub fn field_label(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(theme::label(ui, text).color(p.text_2));
}

/// A text box (32 px, `surface_2`, a `outline` edge that becomes the teal focus ring).
pub fn text_field<'t>(text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text).margin(Margin::symmetric(10, 6))
}

/// A read-only value in a field-shaped box (the shared folder's path).
pub fn value_box(ui: &mut Ui, text: RichText) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface_2)
        .stroke(Stroke::new(1.0_f32, p.outline))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(text).truncate());
        });
}

// ---- text helpers ----

/// Where each glyph of `text` goes when digits are tabular: every digit centred in a cell
/// `digit_cell` wide, everything else at its natural width (`width_of`). Returns the left edge of
/// each glyph with the width of the whole run. Pure, so it is unit tested without fonts.
pub fn tabular_run(
    text: &str,
    digit_cell: f32,
    mut width_of: impl FnMut(char) -> f32,
) -> (Vec<(char, f32)>, f32) {
    let mut x = 0.0;
    let mut glyphs = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let w = width_of(ch);
        if ch.is_ascii_digit() {
            glyphs.push((ch, x + (digit_cell - w) / 2.0));
            x += digit_cell;
        } else {
            glyphs.push((ch, x));
            x += w;
        }
    }
    (glyphs, x)
}

/// The width of the widest digit of `font`: the cell of a tabular run.
pub fn digit_cell(ctx: &egui::Context, font: &FontId) -> f32 {
    ctx.fonts_mut(|f| {
        ('0'..='9')
            .map(|d| f.glyph_width(font, d))
            .fold(0.0, f32::max)
    })
}

/// The width [`paint_tabular`] needs for `text`.
pub fn tabular_width(ctx: &egui::Context, text: &str, font: &FontId) -> f32 {
    let cell = digit_cell(ctx, font);
    ctx.fonts_mut(|f| tabular_run(text, cell, |c| f.glyph_width(font, c)).1)
}

/// Paints `text` with tabular figures (see [`tabular`]) so that its right edge is at
/// `right_center.x` and it is centred on `right_center.y`; for counts at the end of a row that is
/// painted rather than laid out.
pub fn paint_tabular(ui: &Ui, right_center: egui::Pos2, text: &str, font: FontId, color: Color32) {
    let ctx = ui.ctx();
    let cell = digit_cell(ctx, &font);
    let (glyph_x, width) = ctx.fonts_mut(|f| tabular_run(text, cell, |c| f.glyph_width(&font, c)));
    let left = right_center.x - width;
    let painter = ui.painter();
    for (ch, x) in glyph_x {
        painter.text(
            egui::pos2(left + x, right_center.y),
            egui::Align2::LEFT_CENTER,
            ch,
            font.clone(),
            color,
        );
    }
}

/// Text with tabular figures (Inter's digits are proportional and egui cannot switch on `tnum`):
/// each digit sits centred in a cell as wide as the widest digit, so sizes, counts, times and
/// codes do not jiggle as they change and line up in columns. Reads as `text` to assistive
/// technology.
pub fn tabular(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let cell = digit_cell(ui.ctx(), &font);
    let (glyph_x, width) = ui
        .ctx()
        .fonts_mut(|f| tabular_run(text, cell, |c| f.glyph_width(&font, c)));
    let height = ui.ctx().fonts_mut(|f| f.row_height(&font));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        for (ch, x) in glyph_x {
            painter.text(
                egui::pos2(rect.left() + x, rect.top()),
                egui::Align2::LEFT_TOP,
                ch,
                font.clone(),
                color,
            );
        }
    }
    response
}

/// `text` shortened to at most `max_chars` characters by replacing the middle with an ellipsis,
/// so both ends survive (a path keeps its drive and its file name). Short text is unchanged. The
/// tail gets the extra character when the budget is odd.
pub fn middle_ellipsis(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 1 {
        return "\u{2026}".to_owned();
    }
    let keep = max_chars - 1;
    let head = keep / 2;
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('\u{2026}');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// [`middle_ellipsis`] to fit `max_width` points in `font`: the longest middle-shortened form
/// that is no wider.
pub fn fit_middle(ctx: &egui::Context, text: &str, font: &FontId, max_width: f32) -> String {
    let width_of =
        |s: &str| ctx.fonts_mut(|f| s.chars().map(|c| f.glyph_width(font, c)).sum::<f32>());
    if width_of(text) <= max_width {
        return text.to_owned();
    }
    let (mut lo, mut hi) = (1usize, text.chars().count());
    // The widest candidate that fits: widths only grow with the character budget.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width_of(&middle_ellipsis(text, mid)) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    middle_ellipsis(text, lo)
}

// ---- page kit additions (H5) ----

/// A quiet destructive command: danger-coloured text on no fill with a `danger_c` wash on hover,
/// 28 px high. For Revoke and Stop sharing, where a red outline on every row would shout; the
/// confirmation that follows carries the red button. `name` is the accessible name ("Revoke
/// Pixel 9").
pub fn danger_link(ui: &mut Ui, text: &str, name: &str) -> Response {
    let p = pal(ui);
    let galley = WidgetText::from(theme::label(ui, text)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let size = Vec2::new(galley.size().x + 24.0, BTN_HEIGHT_COMPACT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if ui.is_rect_visible(rect) {
        let hover = motion::flag(
            ui.ctx(),
            response.id.with("hover"),
            enabled && response.hovered(),
            MICRO,
        );
        let press = motion::flag(
            ui.ctx(),
            response.id.with("press"),
            enabled && response.is_pointer_button_down_on(),
            MICRO,
        );
        let fill = theme::mix(
            theme::mix(Color32::TRANSPARENT, p.danger_c, hover),
            theme::mix(p.danger_c, p.danger, 0.15),
            press,
        );
        let radius = CornerRadius::same(CONTROL_RADIUS);
        let alpha = if enabled { 1.0 } else { 0.45 };
        let painter = ui.painter();
        painter.rect_filled(rect, radius, fill.gamma_multiply(alpha));
        painter.galley(
            rect.center() - galley.size() / 2.0,
            galley,
            p.danger.gamma_multiply(alpha),
        );
        focus_ring(ui, &response, rect, radius);
    }
    response
}

/// A row of a grid ([`Col`] widths, text left or centred): like [`table_row`] but `row_fill` tints
/// the whole row (a problem in the activity log) and `rule` says whether a hairline goes under it
/// (leave it off for the last row of a card). Rows touch: set `item_spacing.y` to 0 around them.
pub fn grid_row(
    ui: &mut Ui,
    cols: &[Col],
    height: f32,
    row_fill: Option<Color32>,
    rule: bool,
    tint: impl Fn(usize) -> Option<Color32>,
    mut cell: impl FnMut(usize, &mut Ui),
) {
    let p = pal(ui);
    let top = ui.cursor().top();
    let left = ui.cursor().left();
    let full = ui.available_width();
    if let Some(fill) = row_fill {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(left, top), Vec2::new(full, height)),
            0,
            fill,
        );
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut used = 0.0;
        for (i, c) in cols.iter().enumerate() {
            let w = if i + 1 == cols.len() {
                (full - used).max(20.0)
            } else {
                c.width
            };
            used += w;
            let layout = if c.centred {
                Layout::centered_and_justified(egui::Direction::LeftToRight)
            } else {
                Layout::left_to_right(Align::Center)
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
            if let Some(fill) = tint(i) {
                ui.painter().rect_filled(rect, 0, fill);
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                    .layout(layout),
            );
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            cell(i, &mut child);
        }
    });
    if rule {
        ui.painter().hline(
            left..=left + full,
            top + height,
            Stroke::new(1.0_f32, p.line),
        );
    }
}

/// [`text_field`] at its full 32 px with the text centred (egui sizes a text box to its text, 28
/// px here, which sits badly beside a 32 px button or segmented control).
pub fn field<'t>(text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    text_field(text)
        .min_size(Vec2::new(0.0, BTN_HEIGHT))
        .vertical_align(Align::Center)
}

/// What a [`group_row`] says under its title.
#[derive(Debug, Clone, Copy)]
pub enum Desc<'a> {
    /// Nothing.
    None,
    /// A sentence.
    Text(&'a str),
    /// A value in the mono caption (patterns, folder names).
    Mono(&'a str),
    /// A status line: a dot and its words.
    Status(Dot, &'a str),
}

/// A card for [`group_row`]s: no vertical padding of its own (the rows have it), 16 at the sides.
pub fn group_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, Margin::symmetric(16, 0), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui)
    })
}

/// One row of a grouped card: the title (body strong) with an optional description, a control on
/// the right, a hairline above every row but the first. 48 high, 52 with a description.
pub fn group_row(
    ui: &mut Ui,
    first: bool,
    title: &str,
    desc: Desc<'_>,
    control: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    let one_line = matches!(desc, Desc::None);
    group_row_with(
        ui,
        first,
        one_line,
        |ui| {
            ui.label(theme::body_strong(ui, title).color(p.text_1));
            match desc {
                Desc::None => {}
                Desc::Status(dot, text) => {
                    status(ui, dot, text, theme::LABEL);
                }
                Desc::Text(t) => {
                    ui.label(theme::label(ui, t).color(p.text_2));
                }
                Desc::Mono(t) => {
                    ui.add(
                        egui::Label::new(theme::mono_at(t, theme::CAPTION, p.text_3)).truncate(),
                    );
                }
            }
        },
        control,
    );
}

/// [`group_row`] with any content on the left. `one_line`: it is a single 20 px line, which is
/// centred in the row's 32 px (rows with more than one line grow instead).
pub fn group_row_with(
    ui: &mut Ui,
    first: bool,
    one_line: bool,
    left: impl FnOnce(&mut Ui),
    control: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    if !first {
        let r = ui.available_rect_before_wrap();
        ui.painter()
            .hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
    }
    egui::Frame::new()
        .inner_margin(Margin::symmetric(0, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(32.0);
            trailing(
                ui,
                true,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_min_height(32.0);
                    if one_line {
                        ui.add_space(6.0);
                    }
                    left(ui);
                },
                control,
            );
        });
}

#[cfg(test)]
mod tests {
    use egui::accesskit::{Role, Toggled};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    #[test]
    fn tabular_cells_make_every_number_the_same_width() {
        // Fake font: "1" and ":" are narrow, the widest digit is 8 wide.
        let w = |c: char| match c {
            '1' => 4.0,
            ':' => 3.0,
            ' ' => 3.0,
            _ => 8.0,
        };
        let (a, wa) = tabular_run("11:11", 8.0, w);
        let (b, wb) = tabular_run("08:80", 8.0, w);
        assert_eq!(wa, wb, "same character classes, same width");
        assert_eq!(wa, 8.0 * 4.0 + 3.0);
        // A narrow digit is centred in its cell, a wide one fills it.
        assert_eq!(a[0], ('1', 2.0));
        assert_eq!(b[0], ('0', 0.0));
        // The colon sits right after the second cell, never inside it.
        assert_eq!(a[2], (':', 16.0));
        // Digits advance by the cell, other glyphs by their own width.
        assert_eq!(a[3], ('1', 19.0 + 2.0));
        assert_eq!(tabular_run("", 8.0, w), (vec![], 0.0));
    }

    #[test]
    fn tabular_digits_of_the_real_font_are_one_width() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let font = FontId::new(13.0, egui::FontFamily::Proportional);
        let mut widths = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let cell = digit_cell(ctx, &font);
            for text in ["0000", "1111", "8888", "1:11"] {
                let (_, w) =
                    ctx.fonts_mut(|f| tabular_run(text, cell, |c| f.glyph_width(&font, c)));
                widths.push(w);
            }
            // Inter's own digits are not tabular: 1 is narrower than 0.
            let (one, zero) =
                ctx.fonts_mut(|f| (f.glyph_width(&font, '1'), f.glyph_width(&font, '0')));
            assert!(one < zero, "{one} < {zero}");
        });
        assert_eq!(widths[0], widths[1]);
        assert_eq!(widths[1], widths[2]);
        assert!(
            widths[3] < widths[0],
            "a colon is narrower than a digit cell"
        );
    }

    #[test]
    fn middle_ellipsis_keeps_both_ends() {
        assert_eq!(middle_ellipsis("short", 10), "short");
        assert_eq!(middle_ellipsis("abcdefghij", 10), "abcdefghij");
        assert_eq!(middle_ellipsis("abcdefghij", 7), "abc\u{2026}hij");
        // An even budget gives the extra character to the tail (the file name).
        assert_eq!(middle_ellipsis("abcdefghij", 6), "ab\u{2026}hij");
        assert_eq!(
            middle_ellipsis("/home/alice/Documents/Q3/review.pptx", 20),
            "/home/ali\u{2026}eview.pptx"
        );
        assert_eq!(middle_ellipsis("abcdefghij", 1), "\u{2026}");
        assert_eq!(middle_ellipsis("abcdefghij", 0), "\u{2026}");
        // Counts characters, not bytes.
        assert_eq!(
            middle_ellipsis("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}", 4),
            "\u{e9}\u{2026}\u{e9}\u{e9}"
        );
    }

    #[test]
    fn fit_middle_is_the_longest_form_that_fits() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let font = FontId::new(12.0, egui::FontFamily::Monospace);
        let path = "/data/d/Projects/2026/Quarterly review/Q3 review deck.pptx";
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            // Monospace 12 px is 7.2 px a character: 36 characters fit in 260 px.
            let fitted = fit_middle(ctx, path, &font, 260.0);
            assert_eq!(fitted.chars().count(), 36, "{fitted}");
            assert!(
                fitted.starts_with("/data/d/Pr") && fitted.ends_with("deck.pptx"),
                "{fitted}"
            );
            assert_eq!(fit_middle(ctx, "short.txt", &font, 260.0), "short.txt");
            // Never wider than asked, down to nothing.
            assert_eq!(fit_middle(ctx, path, &font, 1.0), "\u{2026}");
        });
    }

    fn harness(add: impl FnMut(&mut egui::Ui) + 'static) -> Harness<'static> {
        let mut add = add;
        let mut h = Harness::builder()
            .with_size(Vec2::new(420.0, 220.0))
            .build_ui(move |ui| {
                add(ui);
            });
        theme::install(&h.ctx);
        h.run();
        h
    }

    #[test]
    fn a_toggle_reports_its_state_and_flips_on_click() {
        let on = false;
        let mut h = Harness::builder()
            .with_size(Vec2::new(200.0, 60.0))
            .build_ui_state(
                |ui, on: &mut bool| {
                    toggle(ui, on, "Start with Windows");
                },
                on,
            );
        theme::install(&h.ctx);
        h.run();
        let node = h.get_by_label("Start with Windows");
        assert_eq!(node.accesskit_node().toggled(), Some(Toggled::False));
        node.click();
        h.run();
        let node = h.get_by_label("Start with Windows");
        assert_eq!(node.accesskit_node().toggled(), Some(Toggled::True));
        assert!(*h.state());
    }

    #[test]
    fn a_checkbox_flips_on_click() {
        let on = true;
        let mut h = Harness::builder()
            .with_size(Vec2::new(200.0, 60.0))
            .build_ui_state(
                |ui, on: &mut bool| {
                    check(ui, on, "Preview for Pixel 9");
                },
                on,
            );
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Preview for Pixel 9").click();
        h.run();
        assert!(!*h.state());
    }

    #[test]
    fn a_dropdown_shows_its_value_opens_and_chooses() {
        const OPTIONS: [&str; 3] = ["Use system setting", "Light", "Dark"];
        let chosen = 0usize;
        let mut h = Harness::builder()
            .with_size(Vec2::new(300.0, 260.0))
            .build_ui_state(
                |ui, chosen: &mut usize| {
                    let label = OPTIONS[*chosen];
                    dropdown(ui, "theme", label, &OPTIONS, chosen);
                },
                chosen,
            );
        theme::install(&h.ctx);
        h.run();
        // Its value is the chosen option and nothing else is listed yet.
        let combo = h.get_by_value("Use system setting");
        assert_eq!(combo.accesskit_node().role(), Role::ComboBox);
        assert!(h.query_by_label("Dark").is_none(), "the menu starts closed");
        combo.click();
        h.run();
        // Open: every option is a row, the chosen one reports as selected.
        for o in OPTIONS {
            assert!(h.query_by_label(o).is_some(), "{o} is listed");
        }
        h.get_by_label("Dark").click();
        h.run();
        assert_eq!(*h.state(), 2, "choosing a row changes the value");
        assert!(
            h.query_by_value("Dark").is_some(),
            "the button shows the new value"
        );
        assert!(
            h.query_by_label("Light").is_none(),
            "the menu closed after the choice"
        );
    }

    #[test]
    fn buttons_keep_their_labels_for_every_kind() {
        let h = harness(|ui| {
            for (i, kind) in [
                Kind::Primary,
                Kind::Secondary,
                Kind::Tonal,
                Kind::Ghost,
                Kind::Danger,
                Kind::DangerOutline,
                Kind::OnLive,
                Kind::Standard,
            ]
            .into_iter()
            .enumerate()
            {
                ui.add(Btn::new(format!("Button {i}")).kind(kind));
            }
            ui.add(Btn::new("Small").compact());
            ui.add(Btn::new("").icon(Icon::Close).name("Dismiss"));
        });
        for i in 0..8 {
            h.get_by_label(&format!("Button {i}"));
        }
        h.get_by_label("Small");
        h.get_by_label("Dismiss");
        assert_eq!(Kind::Standard, Kind::Secondary);
    }

    #[test]
    fn button_heights_are_32_and_28() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut sizes = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                sizes.push(ui.add(Btn::new("Save")).rect.height());
                sizes.push(ui.add(Btn::new("Save").compact()).rect.height());
                sizes.push(ui.add(Btn::new("Save").height(36.0)).rect.height());
            });
        });
        assert_eq!(sizes, [32.0, 28.0, 36.0]);
    }

    #[test]
    fn a_setting_row_is_52_high() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut heights = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                heights.push(
                    setting_row(ui, None, "Port", "", |ui| {
                        toggle(ui, &mut true, "Port");
                    })
                    .rect
                    .height(),
                );
                heights.push(
                    setting_row(
                        ui,
                        Some(Icon::Gear),
                        "Theme",
                        "Light, dark or the system's.",
                        |ui| {
                            ui.add(Btn::new("Change"));
                        },
                    )
                    .rect
                    .height(),
                );
            });
        });
        // A title alone is 52 high; a title with a description is a little taller, never less.
        assert!(
            heights.iter().step_by(2).all(|h| (h - 52.0).abs() < 0.6),
            "a one-line setting row is 52 high, got {heights:?}"
        );
        assert!(
            heights
                .iter()
                .skip(1)
                .step_by(2)
                .all(|h| (52.0..=56.0).contains(h)),
            "a two-line row stays close to 52, got {heights:?}"
        );
    }

    #[test]
    fn a_segmented_control_changes_on_click() {
        let sel = 0usize;
        let mut h = Harness::builder()
            .with_size(Vec2::new(320.0, 60.0))
            .build_ui_state(
                |ui, sel: &mut usize| {
                    segmented(ui, sel, &["All events", "Only problems"]);
                },
                sel,
            );
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Only problems").click();
        h.run();
        assert_eq!(*h.state(), 1);
    }

    #[test]
    fn the_first_section_has_no_space_above_and_later_ones_have_32() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut at = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                at.clear();
                let start = ui.cursor().top();
                section(ui, "First");
                at.push(ui.cursor().top() - start);
                let before = ui.cursor().top();
                section(ui, "Second");
                at.push(ui.cursor().top() - before);
            });
        });
        // A heading is a 20 px line; the label is followed by the 8 px item spacing, and the
        // space below tops that up to 12 (4 more). The first one has nothing above it.
        assert!((at[0] - (20.0 + 8.0 + 4.0)).abs() < 1.0, "{at:?}");
        // The second one has 32 above, counting the 8 the previous widget already left (24 more).
        assert!((at[1] - (24.0 + 20.0 + 8.0 + 4.0)).abs() < 1.0, "{at:?}");
    }
}
