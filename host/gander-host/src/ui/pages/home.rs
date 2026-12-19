// SPDX-License-Identifier: Apache-2.0
//! The Home page (docs/design/2026-12-19-slate-and-signal.md, section 4.2): what is happening
//! now, what is left to set up, and the latest activity, on one calm page.
//!
//! - **Hero.** While a device streams it is the live card ("Pixel 9 is viewing Q3 review
//!   deck.pptx", the app, the elapsed time, Stop); otherwise a status heading: "Gander is ready",
//!   "Not reachable yet" with the reason and the fix, or "Paused".
//! - **Setup checklist** while a step is open (a private network, a shared folder, a paired
//!   device, start at sign-in), each step with one action; once all are done a "You're set up"
//!   row with Dismiss. The dismissal lives in [`State`] and is not saved.
//! - **Overview tiles** (shares, devices, last activity), each opening its page, and the five
//!   latest events.
//! - The update row (consent, "Update available") sits under the hero, see [`super::updates`].
//!
//! The page decides nothing about the host: the checklist reads the same polled data as the other
//! pages, and every action is a call on the controller or a request in the [`super::Outbox`].

use egui::{Align, CornerRadius, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Vec2, pos2};

use super::Cx;
use crate::audit::{AuditEvent, Outcome};
use crate::ui::controller::StreamSessionView;
use crate::ui::format;
use crate::ui::glyphs::{self, Icon};
use crate::ui::model::{Page, UiData};
use crate::ui::motion::{self, MICRO};
use crate::ui::theme::{self, Palette, pal};
use crate::ui::widgets::{self, Bar, Btn, Dot, Kind};

/// What Home remembers.
#[derive(Debug, Default)]
pub struct State {
    /// "You're set up" was dismissed (not saved: it comes back after a restart).
    pub setup_dismissed: bool,
}

/// How many events "Recent activity" lists.
pub const RECENT_EVENTS: usize = 5;

/// The four things Gander needs before a phone can use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// A private network interface was found.
    Network,
    /// At least one folder is shared.
    Share,
    /// At least one device is paired (and not revoked).
    Pair,
    /// Gander starts when the owner signs in.
    Autostart,
}

/// One row of the setup checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Which step.
    pub kind: StepKind,
    /// Its title.
    pub title: &'static str,
    /// Whether it is done.
    pub done: bool,
    /// One line: what is true now (done) or what to do (open).
    pub desc: String,
    /// The label of its one action.
    pub action: &'static str,
}

/// The checklist for the polled data. Pure, so the order and the wording are unit tested.
pub fn setup_steps(data: &UiData) -> [Step; 4] {
    let net = &data.network;
    let network = net.interface.is_some();
    let adapter = match net.adapter {
        gander_core::protocol::host::TrustAdapterKind::Tailscale => "Tailscale",
        gander_core::protocol::host::TrustAdapterKind::Generic => "your private network",
    };
    let shares = data.shares.len();
    let active: Vec<&str> = data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_none())
        .map(|d| d.name.as_str())
        .collect();
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            one.to_owned()
        } else {
            many.to_owned()
        }
    };
    [
        Step {
            kind: StepKind::Network,
            title: "Private network",
            done: network,
            desc: if network {
                format!("Listening on {adapter}.")
            } else {
                "None found. Start Tailscale or another private network, then check again."
                    .to_owned()
            },
            action: "Open Network",
        },
        Step {
            kind: StepKind::Share,
            title: "Share a folder",
            done: shares > 0,
            desc: if shares > 0 {
                format!("{shares} {} shared.", plural(shares, "folder", "folders"))
            } else {
                "Choose the folders your devices may browse. Nothing is shared by default."
                    .to_owned()
            },
            action: "Open Shares",
        },
        Step {
            kind: StepKind::Pair,
            title: "Pair a device",
            done: !active.is_empty(),
            desc: match active.as_slice() {
                [] => "Scan a code from the Gander app on your phone or tablet.".to_owned(),
                [one] => format!("{one} is paired."),
                many => format!("{} devices are paired.", many.len()),
            },
            action: "Add a device",
        },
        Step {
            kind: StepKind::Autostart,
            title: "Start at sign-in",
            done: data.settings.autostart.enabled,
            desc: if data.settings.autostart.enabled {
                "Gander starts when you sign in.".to_owned()
            } else {
                "So your files stay reachable after a restart.".to_owned()
            },
            action: "Turn on",
        },
    ]
}

/// Draws the Home page.
pub fn show(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            hero(ui, cx);
            problems(ui, cx);
            if super::updates::home_row(ui, cx) {
                ui.add_space(8.0);
            }
            setup(ui, st, cx);
            // A host with nothing in it has nothing to summarise: the checklist is the page.
            let d = cx.data;
            if !(d.shares.is_empty() && d.devices.is_empty() && d.activity.is_empty()) {
                overview(ui, cx);
                recent(ui, cx);
            }
            ui.add_space(16.0);
        });
}

// ---- hero ----

fn hero(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    if let Some(stream) = cx.data.status.stream.clone() {
        live_hero(ui, cx, &stream);
        ui.add_space(16.0);
        return;
    }
    let p = pal(ui);
    let net = &cx.data.network;
    let incomplete = setup_steps(cx.data).iter().any(|s| !s.done);
    let (dot, title, sub) = if let Some(left) = cx.data.status.paused_for {
        (
            Dot::Off,
            "Paused",
            format!(
                "No device can connect for another {}. Resume it from the banner above or the tray.",
                format::countdown(left)
            ),
        )
    } else if net.interface.is_none() {
        (
            Dot::Warn,
            "Not reachable yet",
            // The checklist below carries the one action (Open Network).
            "Gander only listens on a private network such as Tailscale, and none was found. \
             Start it, then check again."
                .to_owned(),
        )
    } else if incomplete {
        (
            Dot::Ok,
            "Gander is ready",
            "Finish the steps below, then open Gander on your phone.".to_owned(),
        )
    } else {
        (
            Dot::Ok,
            "Gander is ready",
            "Devices on your private network can reach the folders you share.".to_owned(),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::status_dot(ui, dot, 34.0);
        ui.label(theme::display(ui, title).color(p.text_1));
    });
    ui.add_space(2.0);
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(580.0));
        ui.add(egui::Label::new(theme::body(ui, sub).color(p.text_2)).wrap());
    });
    ui.add_space(16.0);
}

fn live_hero(ui: &mut egui::Ui, cx: &mut Cx<'_>, s: &StreamSessionView) {
    let p = pal(ui);
    let edge = theme::mix(p.live_container, p.live, 0.35);
    egui::Frame::new()
        .fill(p.live_container)
        .stroke(Stroke::new(1.0_f32, edge))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::trailing(
                ui,
                true,
                |ui| {
                    // Lines 20 high, not the 32 of a control row.
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        widgets::live_dot(ui, p.live_text, 24.0);
                        ui.add(
                            egui::Label::new(
                                theme::title(
                                    ui,
                                    format!("{} is viewing {}", s.device_name, s.file_name),
                                )
                                .color(p.text_1),
                            )
                            .wrap(),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add_space(22.0);
                        let what = format!("Stream in {}", s.viewing(&s.app_name));
                        ui.label(theme::body(ui, what).color(p.text_1));
                        if let Some(e) = cx.data.stream_elapsed {
                            ui.label(theme::body(ui, "\u{b7}").color(p.text_2));
                            widgets::tabular(
                                ui,
                                &format::countdown(e),
                                egui::FontId::new(theme::BODY, theme::medium(ui.ctx())),
                                p.text_1,
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        ui.label(
                            theme::label(ui, "It can click and type in that window.")
                                .color(p.text_2),
                        );
                    });
                },
                |ui| {
                    if ui.add(Btn::new("Stop stream").kind(Kind::OnLive)).clicked() {
                        cx.ctrl.stop_stream();
                    }
                },
            );
        });
}

/// A warning under the hero when the self-check found something that stops devices connecting.
fn problems(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let check = &cx.data.network.self_check;
    if !check.has_problems() {
        return;
    }
    let mut what = Vec::new();
    if check.shields_up == Some(true) {
        what.push("Tailscale is set to block incoming connections.");
    }
    if !check.blocking_rules.is_empty() {
        what.push("A firewall rule blocks Gander.");
    }
    widgets::infobar_with(
        ui,
        Bar::Warn,
        Icon::Warn,
        "Devices may not be able to connect",
        &what.join(" "),
        |ui| {
            if ui.add(Btn::new("See details")).clicked() {
                cx.out.open_page = Some(Page::Network);
            }
        },
    );
    ui.add_space(8.0);
}

// ---- setup ----

/// A section heading with something on its right, in one 32 px row so the two share a centre line:
/// 32 above the heading (none at the top of the page), 12 below.
fn section_header(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    let spacing = ui.spacing().item_spacing.y;
    // The row is 32 high and the heading 20, so 6 of the gaps are already inside the row.
    if ui.cursor().top() > ui.max_rect().top() + 0.5 {
        ui.add_space(32.0 - spacing - 6.0);
    }
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(theme::heading(ui, title).color(p.text_1));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
}

fn setup(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    let steps = setup_steps(cx.data);
    let done = steps.iter().filter(|s| s.done).count();
    let p = pal(ui);
    if done == steps.len() {
        if st.setup_dismissed {
            return;
        }
        widgets::infobar_with(
            ui,
            Bar::Ok,
            Icon::OkCircle,
            "You're set up",
            "Gander is reachable, a folder is shared, a device is paired and Gander starts with you.",
            |ui| {
                if ui
                    .add(
                        Btn::new("Dismiss")
                            .kind(Kind::Ghost)
                            .name("Dismiss the setup summary"),
                    )
                    .clicked()
                {
                    st.setup_dismissed = true;
                }
            },
        );
        return;
    }
    let count = format!("{done} of {} done", steps.len());
    section_header(ui, "Get set up", |ui| {
        widgets::tabular(
            ui,
            &count,
            egui::FontId::new(theme::LABEL, theme::medium(ui.ctx())),
            p.text_2,
        );
    });
    widgets::card_with(ui, Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let last = steps.len() - 1;
        for (i, step) in steps.iter().enumerate() {
            ui.push_id(i, |ui| step_row(ui, step, i < last, cx));
        }
    });
}

fn step_row(ui: &mut egui::Ui, step: &Step, rule_below: bool, cx: &mut Cx<'_>) {
    let p = pal(ui);
    egui::Frame::new()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(36.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                check_mark(ui, p, step);
                widgets::trailing(
                    ui,
                    true,
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let title = theme::body_strong(ui, step.title);
                        ui.label(title.color(if step.done { p.text_2 } else { p.text_1 }));
                        ui.add(
                            egui::Label::new(theme::label(ui, &step.desc).color(if step.done {
                                p.text_3
                            } else {
                                p.text_2
                            }))
                            .wrap(),
                        );
                    },
                    |ui| {
                        // Two "Turn on" buttons can share a page (the update question has one): say
                        // which switch this one is.
                        let name = match step.kind {
                            StepKind::Autostart => "Turn on start at sign-in",
                            _ => step.action,
                        };
                        if !step.done
                            && ui.add(Btn::new(step.action).compact().name(name)).clicked()
                        {
                            act(step.kind, cx);
                        }
                    },
                );
            });
        });
    if rule_below {
        let y = ui.cursor().top() - ui.spacing().item_spacing.y;
        let x = ui.min_rect().x_range();
        // Inset like the content, not edge to edge.
        let inset = x.min + 16.0..=x.max - 16.0;
        ui.painter().hline(inset, y, Stroke::new(1.0_f32, p.line));
    }
}

fn act(kind: StepKind, cx: &mut Cx<'_>) {
    match kind {
        StepKind::Network => cx.out.open_page = Some(Page::Network),
        StepKind::Share => cx.out.open_page = Some(Page::Shares),
        StepKind::Pair => cx.out.open_add_device = true,
        StepKind::Autostart => {
            // A refusal (no task scheduler, no autostart directory) is shown on Settings, where
            // the switch and its caveat live.
            if cx.ctrl.set_autostart(true).is_err() {
                cx.out.open_page = Some(Page::Settings);
            }
        }
    }
}

/// The state mark of a step: a green disc with a tick, or an empty ring. It reads as "<title>:
/// done" or "<title>: not done" to assistive technology.
fn check_mark(ui: &mut egui::Ui, p: &Palette, step: &Step) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    let label = format!(
        "{}: {}",
        step.title,
        if step.done { "done" } else { "not done" }
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label.clone()));
    let painter = ui.painter();
    if step.done {
        painter.circle_filled(rect.center(), 10.0, p.success);
        glyphs::paint(
            painter,
            Rect::from_center_size(rect.center(), Vec2::splat(12.0)),
            Icon::Check,
            p.on_primary,
        );
    } else {
        painter.circle_stroke(rect.center(), 9.25, Stroke::new(1.5_f32, p.outline));
    }
}

// ---- overview ----

fn overview(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let p = pal(ui);
    let data = cx.data;
    let active: Vec<_> = data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_none())
        .collect();
    let online = data.status.connected.len();

    let shares_sub = match data.shares.as_slice() {
        [] => "Nothing shared yet".to_owned(),
        shares => {
            let names: Vec<&str> = shares.iter().map(|s| s.name.as_str()).collect();
            names.join(", ")
        }
    };
    let devices_sub = match data.status.connected.as_slice() {
        [] if active.is_empty() => "No device paired yet".to_owned(),
        [] => "None connected now".to_owned(),
        [one] => format!("{} is connected", one.name),
        many => format!("{} are connected", many.len()),
    };
    let last = data.activity.last();
    let (when, last_sub) = match last {
        Some(e) => (
            format::ago(data.now, e.ts, data.offset),
            activity_title(e, &data.devices),
        ),
        None => ("None yet".to_owned(), "Nothing has happened yet".to_owned()),
    };

    section_header(ui, "Overview", |_| {});
    let gap = 16.0;
    let width = (ui.available_width() - 2.0 * gap) / 3.0;
    let tiles = [
        Tile {
            id: "shares",
            open: "Open Shares",
            label: "Shares",
            value: data.shares.len().to_string(),
            unit: String::new(),
            sub: shares_sub,
            page: Page::Shares,
        },
        Tile {
            id: "devices",
            open: "Open Devices",
            label: "Devices",
            value: online.to_string(),
            unit: format!("of {} online", active.len()),
            sub: devices_sub,
            page: Page::Devices,
        },
        Tile {
            id: "activity",
            open: "Open Activity",
            label: "Last activity",
            value: when,
            unit: String::new(),
            sub: last_sub,
            page: Page::Activity,
        },
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for t in &tiles {
            if tile(ui, p, width, t).clicked() {
                cx.out.open_page = Some(t.page);
            }
        }
    });
}

struct Tile {
    id: &'static str,
    open: &'static str,
    label: &'static str,
    value: String,
    unit: String,
    sub: String,
    page: Page,
}

/// One overview tile: a label, a big value, a unit, a caption, and a chevron that says it opens
/// something. The whole tile is the button.
fn tile(ui: &mut egui::Ui, p: &Palette, width: f32, t: &Tile) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 100.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t.open));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let ctx = ui.ctx();
    let hover = motion::flag(
        ctx,
        response.id.with(("hover", t.id)),
        response.hovered(),
        MICRO,
    );
    let radius = CornerRadius::same(10);
    let painter = ui.painter();
    painter.add(theme::shadow_e1(p).as_shape(rect, radius));
    painter.rect(
        rect,
        radius,
        theme::mix(p.surface_1, p.surface_2, hover),
        Stroke::new(1.0_f32, theme::mix(p.line, p.outline, 0.5 * hover)),
        StrokeKind::Inside,
    );
    widgets::focus_ring(ui, &response, rect, radius);
    let painter = ui.painter();
    let left = rect.left() + 16.0;
    let right = rect.right() - 16.0;
    // Label and chevron.
    painter.text(
        pos2(left, rect.top() + 18.0),
        egui::Align2::LEFT_CENTER,
        t.label,
        egui::FontId::new(theme::LABEL, theme::medium(ctx)),
        p.text_2,
    );
    glyphs::paint(
        painter,
        Rect::from_center_size(pos2(right - 6.0, rect.top() + 18.0), Vec2::splat(14.0)),
        Icon::ChevRight,
        theme::mix(p.text_3, p.text_1, hover),
    );
    // The value, with its unit after it on the same baseline.
    let big = if t.value.chars().count() > 9 {
        theme::TITLE
    } else {
        theme::DISPLAY
    };
    let value = painter.layout_no_wrap(
        t.value.clone(),
        egui::FontId::new(big, theme::semibold(ctx)),
        p.text_1,
    );
    let value_pos = pos2(left, rect.top() + 56.0 - value.size().y / 2.0);
    let value_w = value.size().x;
    painter.galley(value_pos, value, p.text_1);
    if !t.unit.is_empty() {
        let unit = painter.layout_no_wrap(
            t.unit.clone(),
            egui::FontId::new(theme::BODY, egui::FontFamily::Proportional),
            p.text_2,
        );
        let pos = pos2(
            left + value_w + 6.0,
            rect.top() + 56.0 + 8.0 - unit.size().y,
        );
        painter.galley(pos, unit, p.text_2);
    }
    // The caption, cut to the tile.
    let sub = widgets::fit_middle(
        ctx,
        &t.sub,
        &egui::FontId::new(theme::CAPTION, theme::medium(ctx)),
        right - left,
    );
    painter.text(
        pos2(left, rect.bottom() - 16.0),
        egui::Align2::LEFT_CENTER,
        sub,
        egui::FontId::new(theme::CAPTION, theme::medium(ctx)),
        p.text_3,
    );
    response
}

// ---- recent activity ----

/// "Pixel 9 · File access": who and what, for a tile caption and a row.
fn activity_title(e: &AuditEvent, devices: &[crate::ui::controller::DeviceRow]) -> String {
    let what = format::event_label(&e.event);
    match e
        .device_id
        .as_ref()
        .and_then(|id| devices.iter().find(|d| &d.id == id))
    {
        Some(d) => format!("{what} \u{b7} {}", d.name),
        None => what,
    }
}

fn recent(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let p = pal(ui);
    let data = cx.data;
    if data.activity.is_empty() {
        return;
    }
    section_header(ui, "Recent activity", |ui| {
        if ui
            .add(
                Btn::new("See all")
                    .kind(Kind::Ghost)
                    .compact()
                    .name("See all activity"),
            )
            .clicked()
        {
            cx.out.open_page = Some(Page::Activity);
        }
    });
    let rows: Vec<&AuditEvent> = data.activity.iter().rev().take(RECENT_EVENTS).collect();
    widgets::card_with(ui, Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let last = rows.len() - 1;
        for (i, e) in rows.iter().enumerate() {
            ui.push_id(i, |ui| event_row(ui, p, data, e, i < last));
        }
    });
}

fn event_row(ui: &mut egui::Ui, p: &Palette, data: &UiData, e: &AuditEvent, rule_below: bool) {
    const HEIGHT: f32 = 36.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), HEIGHT), Sense::hover());
    let pad = 16.0;
    let time_w = 68.0;
    let body_w = ((rect.width() - 2.0 * pad - time_w) * 0.5).max(120.0);
    let cell = |ui: &mut egui::Ui, from: f32, to: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
        let r = Rect::from_min_max(pos2(from, rect.top()), pos2(to, rect.bottom()));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        add(&mut child);
    };
    let x0 = rect.left() + pad;
    // Time, as tabular figures so the column lines up.
    cell(ui, x0, x0 + time_w, &mut |ui| {
        widgets::tabular(
            ui,
            &format::clock(e.ts, data.offset),
            egui::FontId::new(theme::LABEL, theme::medium(ui.ctx())),
            p.text_3,
        );
    });
    // What happened and to whom; a problem carries its own icon.
    let x1 = x0 + time_w;
    cell(ui, x1, x1 + body_w, &mut |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        match e.outcome {
            Outcome::Error | Outcome::Refused => {
                glyphs::icon(ui, Icon::Error, 14.0, p.danger);
            }
            Outcome::Warning => {
                glyphs::icon(ui, Icon::Warn, 14.0, p.warning);
            }
            Outcome::Ok => {}
        }
        ui.add(
            egui::Label::new(theme::body(ui, activity_title(e, &data.devices)).color(p.text_1))
                .truncate(),
        );
    });
    // The detail.
    let x2 = x1 + body_w + 8.0;
    cell(ui, x2, rect.right() - pad, &mut |ui| {
        ui.add(
            egui::Label::new(theme::label(ui, format::detail_summary(&e.detail)).color(p.text_3))
                .truncate(),
        );
    });
    if rule_below {
        ui.painter().hline(
            rect.left() + pad..=rect.right() - pad,
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, p.line),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::ui::controller::{FolderPicker, HostController as _};
    use crate::ui::demo::{Call, DemoController};
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    struct Fx {
        ctrl: Arc<DemoController>,
        out: Outbox,
        state: State,
        elapsed: Option<std::time::Duration>,
    }

    fn harness(ctrl: Arc<DemoController>) -> Harness<'static, Fx> {
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::builder()
            .with_size(egui::vec2(760.0, 1100.0))
            .build_ui_state(
                move |ui, fx: &mut Fx| {
                    let mut data = UiData::fetch(&*fx.ctrl);
                    data.stream_elapsed = fx.elapsed;
                    let mut cx = Cx {
                        data: &data,
                        ctrl: &*fx.ctrl,
                        picker: &picker,
                        out: &mut fx.out,
                    };
                    show(ui, &mut fx.state, &mut cx);
                },
                Fx {
                    ctrl,
                    out: Outbox::default(),
                    state: State::default(),
                    elapsed: None,
                },
            );
        crate::ui::theme::install(&h.ctx);
        h.run();
        h
    }

    fn sample() -> Arc<DemoController> {
        Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()))
    }

    #[test]
    fn a_new_host_starts_the_checklist_with_the_network_done() {
        let data = UiData::fetch(&DemoController::empty());
        let steps = setup_steps(&data);
        assert_eq!(
            steps.iter().map(|s| s.title).collect::<Vec<_>>(),
            [
                "Private network",
                "Share a folder",
                "Pair a device",
                "Start at sign-in"
            ]
        );
        assert_eq!(
            steps.iter().map(|s| s.done).collect::<Vec<_>>(),
            [true, false, false, false]
        );
        assert_eq!(steps[0].desc, "Listening on Tailscale.");
        let data = UiData::fetch(&DemoController::sample());
        assert!(setup_steps(&data).iter().all(|s| s.done));
        assert_eq!(setup_steps(&data)[1].desc, "3 folders shared.");
    }

    #[test]
    fn the_checklist_names_what_is_open_and_each_step_has_one_action() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(Arc::clone(&ctrl));
        h.get_by_label("Get set up");
        h.get_by_label("1 of 4 done");
        for title in [
            "Private network",
            "Share a folder",
            "Pair a device",
            "Start at sign-in",
        ] {
            h.get_by_label(title);
        }
        h.get_by_label("Private network: done");
        h.get_by_label("Pair a device: not done");
        // The done step has no button; the open ones do.
        assert!(h.query_by_label("Open Network").is_none());
        h.get_by_label("Open Shares").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Shares));
        h.get_by_label("Add a device").click();
        h.run();
        assert!(h.state().out.open_add_device);
        h.get_by_label("Turn on start at sign-in").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::SetAutostart(true)]);
        // Turning it on completed that step.
        h.get_by_label("2 of 4 done");
    }

    #[test]
    fn a_finished_checklist_says_so_and_can_be_dismissed() {
        let mut h = harness(sample());
        assert!(h.query_by_label("Get set up").is_none());
        h.get_by_label("You're set up");
        h.get_by_label("Dismiss the setup summary").click();
        h.run();
        assert!(h.query_by_label("You're set up").is_none());
        assert!(h.state().state.setup_dismissed);
    }

    #[test]
    fn a_ready_host_says_so_and_a_host_without_a_network_says_why() {
        let ctrl = sample();
        let mut h = harness(Arc::clone(&ctrl));
        h.get_by_label("Gander is ready");
        assert!(h.query_by_label("Not reachable yet").is_none());
        // A firewall rule or Tailscale Shields Up is a warning, not an outage.
        h.get_by_label("Devices may not be able to connect");
        ctrl.edit_network(|n| n.interface = None);
        h.run();
        h.get_by_label("Not reachable yet");
        h.get_by_label_contains("none was found");
        // The fix is the checklist's first step, with exactly one button for it.
        h.get_by_label("Private network: not done");
        h.get_by_label("Open Network").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Network));
    }

    #[test]
    fn a_paused_host_is_not_called_ready() {
        let ctrl = sample();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let h = harness(ctrl);
        h.get_by_label("Paused");
        h.get_by_label_contains("9:52");
    }

    #[test]
    fn a_live_session_is_the_hero_and_stop_ends_it() {
        let ctrl = sample();
        ctrl.set_stream(Some(crate::ui::controller::StreamSessionView {
            device_name: "Pixel 9".into(),
            file_name: "Q3 review deck.pptx".into(),
            app_name: "PowerPoint".into(),
            audio: false,
        }));
        let mut h = harness(Arc::clone(&ctrl));
        h.state_mut().elapsed = Some(std::time::Duration::from_secs(252));
        h.run();
        h.get_by_label("Pixel 9 is viewing Q3 review deck.pptx");
        h.get_by_label("Stream in PowerPoint");
        h.get_by_label("4:12");
        h.get_by_label("It can click and type in that window.");
        assert!(h.query_by_label("Gander is ready").is_none());
        h.get_by_label("Stop stream").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::StopStream]);
        h.get_by_label("Gander is ready");
    }

    #[test]
    fn the_tiles_summarise_and_open_their_pages() {
        let mut h = harness(sample());
        h.get_by_label("Open Shares");
        h.get_by_label("Open Devices");
        h.get_by_label("Open Activity");
        h.get_by_label("Open Devices").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Devices));
    }

    #[test]
    fn recent_activity_lists_the_latest_five_newest_first_and_links_to_all() {
        let mut h = harness(sample());
        h.get_by_label("Recent activity");
        // The sample log has six events; the oldest ("Add a device opened") is left out.
        assert!(h.query_by_label_contains("Add a device opened").is_none());
        assert!(h.query_by_label_contains("Device node changed").is_some());
        assert!(h.query_by_label_contains("Request refused").is_some());
        h.get_by_label("See all activity").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Activity));
    }

    #[test]
    fn a_host_with_nothing_in_it_shows_only_the_checklist() {
        let h = harness(Arc::new(DemoController::empty()));
        h.get_by_label("Get set up");
        for gone in ["Overview", "Recent activity"] {
            assert!(h.query_by_label(gone).is_none(), "{gone}");
        }
        assert!(h.query_by_label("Open Devices").is_none());
        assert!(h.query_by_label("Open Activity").is_none());
    }

    #[test]
    fn a_host_with_shares_but_no_events_shows_the_tiles_and_no_activity_list() {
        let ctrl = sample();
        ctrl.edit_activity(Vec::new);
        let h = harness(ctrl);
        h.get_by_label("Overview");
        h.get_by_label("Open Activity");
        assert!(h.query_by_label("Recent activity").is_none());
    }
}
