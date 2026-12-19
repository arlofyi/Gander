// SPDX-License-Identifier: Apache-2.0
//! The Home page (docs/design/2026-12-19-slate-and-signal.md, section 4.2): what is happening
//! now, what is left to set up, and the latest activity, on one calm page.
//!
//! - **Hero.** While a device streams it is the live card ("Pixel 9 is viewing Q3 review
//!   deck.pptx", the app, the elapsed time, Stop); otherwise a status heading that tells the
//!   truth: "Paused", "Not reachable yet" (no private network), "Devices can't connect" (the
//!   self-check found a firewall rule or Tailscale Shields Up that stops devices connecting; a
//!   definite block, so it is in the error tone everywhere) or,
//!   only when nothing blocks a connection, "Gander is ready". The one problem card, if any, is
//!   the first thing under it.
//! - **Setup checklist** while a step is open (a private network, a shared folder, a paired
//!   device, start at sign-in), each step with one action.
//! - **Overview tiles** (shares, devices, last activity), each opening its page, and the five
//!   latest events as sentences ("Pixel 9 downloaded Q3 review deck.pptx", "from Documents").
//! - At the bottom, quiet: the update row (consent, "Update available", see [`super::updates`])
//!   and, when everything is done and nothing blocks a connection, one line "You're set up" that
//!   can be dismissed ([`State`], not saved). A failed install is the exception and is shown under
//!   the hero.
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

/// What keeps a device from connecting right now, most important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// The listener is paused.
    Paused,
    /// No private network was found: nothing is listening for devices.
    NoNetwork,
    /// The self-check found a firewall rule or Tailscale Shields Up in the way.
    Firewall,
}

/// What a firewall rule or Shields Up means for devices, in a few words. "Devices can't connect"
/// is only true while nobody is connected; with a device connected right now it cannot be (the
/// rule may not cover how that one arrives), so it says "Some devices may be blocked". Both are
/// the error tone, and the card with the cause and Network's fix are the same.
pub fn blocked_title(data: &UiData) -> &'static str {
    if data.status.connected.is_empty() {
        "Devices can't connect"
    } else {
        "Some devices may be blocked"
    }
}

/// The first thing that stops devices connecting, or `None` when nothing does.
pub fn blocker(data: &UiData) -> Option<Blocker> {
    if data.status.paused_for.is_some() {
        Some(Blocker::Paused)
    } else if data.network.interface.is_none() {
        Some(Blocker::NoNetwork)
    } else if data.network.self_check.has_problems() {
        Some(Blocker::Firewall)
    } else {
        None
    }
}

/// Draws the Home page.
pub fn show(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    // The height the page may use before it scrolls, and (below) how much of it is used so far:
    // measured from where the content began, so scrolling does not change it.
    let view_height = ui.available_height();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let origin = ui.cursor().top();
            ui.spacing_mut().item_spacing.y = 8.0;
            hero(ui, cx);
            problems(ui, cx);
            // An install that failed is the one update thing that asks for attention here.
            let urgent = super::updates::needs_action(cx);
            if urgent && super::updates::home_row(ui, cx) {
                ui.add_space(8.0);
            }
            setup(ui, cx);
            // A host with nothing in it has nothing to summarise: the checklist is the page.
            let d = cx.data;
            if !(d.shares.is_empty() && d.devices.is_empty() && d.activity.is_empty()) {
                overview(ui, cx);
                // What is still to come under the events: the update question, the closing line.
                let after = 16.0
                    + if cx.data.updates.wants_consent() || cx.data.updates.announced().is_some() {
                        UPDATE_ROW
                    } else {
                        0.0
                    };
                let left = view_height - (ui.cursor().top() - origin) - after;
                recent(ui, cx, recent_rows(left));
            }
            // Quiet things last: the update question, then the "set up" line.
            if !urgent && super::updates::home_row(ui, cx) {
                ui.add_space(8.0);
            }
            setup_done(ui, st, cx);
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
    let (dot, title, sub) = match blocker(cx.data) {
        // The one place that says "Paused", with its countdown and the way out.
        Some(Blocker::Paused) => (
            Dot::Off,
            "Paused",
            format!(
                "No device can connect and pairing is closed. Listening again in {}.",
                format::countdown(cx.data.status.paused_for.unwrap_or_default())
            ),
        ),
        // The checklist below says what is missing and carries the one action (Open Network).
        Some(Blocker::NoNetwork) => (Dot::Bad, "Not reachable yet", String::new()),
        // The card under this carries the cause and the way to Network. A firewall rule or
        // Shields Up is a definite block, not a maybe: the error tone, here and in the sidebar,
        // the flyout and Network.
        Some(Blocker::Firewall) => (Dot::Bad, blocked_title(cx.data), String::new()),
        // "Ready" is earned: a private network, a shared folder and a paired device. Starting at
        // sign-in is a comfort, listed below, that does not stop anything working.
        None if !can_be_used(cx.data) => (
            Dot::Off,
            "Finish setting up",
            "Finish the steps below, then open Gander on your phone.".to_owned(),
        ),
        None => (
            Dot::Ok,
            "Gander is ready",
            "Devices on your private network can reach the folders you share.".to_owned(),
        ),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::status_dot(ui, dot, 34.0);
        ui.label(theme::display(ui, title).color(p.text_1));
        if blocker(cx.data) == Some(Blocker::Paused) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(Btn::new("Resume now").kind(Kind::Primary)).clicked() {
                    cx.ctrl.resume_listener();
                }
            });
        }
    });
    if !sub.is_empty() {
        ui.add_space(2.0);
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(580.0));
            ui.add(egui::Label::new(theme::body(ui, sub).color(p.text_2)).wrap());
        });
    }
    ui.add_space(16.0);
}

/// Whether a device could use this computer now: a private network, a shared folder and a paired
/// device. The fourth setup step, starting at sign-in, does not count.
pub fn can_be_used(data: &UiData) -> bool {
    let steps = setup_steps(data);
    steps[..3].iter().all(|s| s.done)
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

/// A card under the hero when the self-check found something that stops devices connecting (the
/// error tone: it is a definite block). Only for that: with no private network the heading and
/// the checklist already say what is wrong, and a paused listener says "Paused" and nothing else.
fn problems(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    if blocker(cx.data) != Some(Blocker::Firewall) {
        return;
    }
    let check = &cx.data.network.self_check;
    let mut what = Vec::new();
    if check.shields_up == Some(true) {
        what.push("Tailscale is set to block incoming connections.");
    }
    if !check.blocking_rules.is_empty() {
        what.push("A firewall rule blocks Gander.");
    }
    widgets::infobar_with(
        ui,
        Bar::Danger,
        Icon::Error,
        "Something on this computer is blocking Gander",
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

/// The checklist, while a step is open. Nothing when all four are done (see [`setup_done`]).
fn setup(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let steps = setup_steps(cx.data);
    let done = steps.iter().filter(|s| s.done).count();
    let p = pal(ui);
    if done == steps.len() {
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
    // The next thing to do is the page's one filled button (unless a paused listener already has
    // Resume now there).
    let next = if blocker(cx.data) == Some(Blocker::Paused) {
        None
    } else {
        steps.iter().position(|s| !s.done)
    };
    widgets::card_with(ui, Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let last = steps.len() - 1;
        for (i, step) in steps.iter().enumerate() {
            ui.push_id(i, |ui| step_row(ui, step, i < last, next == Some(i), cx));
        }
    });
}

/// "You're set up": one quiet line, shown only when all four steps are done AND nothing blocks a
/// connection (a paused listener, a firewall rule: then the page says what is wrong instead), and
/// until it is dismissed.
fn setup_done(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    if st.setup_dismissed
        || blocker(cx.data).is_some()
        || setup_steps(cx.data).iter().any(|s| !s.done)
    {
        return;
    }
    let p = pal(ui);
    ui.add_space(8.0);
    widgets::trailing(
        ui,
        true,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                glyphs::icon(ui, Icon::OkCircle, 16.0, p.success);
                ui.label(theme::body_strong(ui, "You're set up").color(p.text_1));
                ui.add(
                    egui::Label::new(
                        theme::label(
                            ui,
                            "Network, a shared folder, a paired device and start at sign-in.",
                        )
                        .color(p.text_3),
                    )
                    .truncate(),
                );
            });
        },
        |ui| {
            if ui
                .add(
                    Btn::new("Dismiss")
                        .kind(Kind::Ghost)
                        .compact()
                        .name("Dismiss the setup summary"),
                )
                .clicked()
            {
                st.setup_dismissed = true;
            }
        },
    );
}

fn step_row(ui: &mut egui::Ui, step: &Step, rule_below: bool, primary: bool, cx: &mut Cx<'_>) {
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
                        let kind = if primary {
                            Kind::Primary
                        } else {
                            Kind::Secondary
                        };
                        if !step.done
                            && ui
                                .add(Btn::new(step.action).kind(kind).compact().name(name))
                                .clicked()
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
            event_line(e, &data.devices).what,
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
            phrase: false,
        },
        Tile {
            id: "devices",
            open: "Open Devices",
            label: "Devices",
            value: online.to_string(),
            unit: format!("of {} online", active.len()),
            sub: devices_sub,
            page: Page::Devices,
            phrase: false,
        },
        Tile {
            id: "activity",
            open: "Open Activity",
            label: "Last activity",
            value: when,
            unit: String::new(),
            sub: last_sub,
            page: Page::Activity,
            phrase: true,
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
    /// The value is a phrase, not a count ("1 min ago"): set smaller so the counts lead.
    phrase: bool,
}

/// Height of an overview tile: the label, the value, and a caption of one line.
const TILE_HEIGHT: f32 = 96.0;

/// One overview tile: a label, a big value, a unit, a caption (one line, cut with an ellipsis: it
/// must not wrap, or the tiles stop being a row of equals), and a chevron that says it opens
/// something. The whole tile is the button.
fn tile(ui: &mut egui::Ui, p: &Palette, width: f32, t: &Tile) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, TILE_HEIGHT), Sense::click());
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
    let big = if t.phrase || t.value.chars().count() > 9 {
        theme::TITLE
    } else {
        theme::DISPLAY
    };
    let value = painter.layout_no_wrap(
        t.value.clone(),
        egui::FontId::new(big, theme::semibold(ctx)),
        p.text_1,
    );
    let value_pos = pos2(left, rect.top() + 52.0 - value.size().y / 2.0);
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
            rect.top() + 52.0 + 8.0 - unit.size().y,
        );
        painter.galley(pos, unit, p.text_2);
    }
    // The caption, one line, cut to the tile.
    let font = egui::FontId::new(theme::CAPTION, theme::medium(ctx));
    let sub = fit_end(ctx, &t.sub, &font, right - left);
    ui.painter().text(
        pos2(left, rect.bottom() - 16.0),
        egui::Align2::LEFT_CENTER,
        sub,
        font,
        p.text_3,
    );
    response
}

// ---- recent activity ----

/// One event in plain words: a sentence, and a muted remainder ("Pixel 9 downloaded Q3 review
/// deck.pptx", "from Documents"). Never `key value` pairs or node ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventLine {
    /// The sentence, in `text_1`.
    pub what: String,
    /// Where or why, muted; may be empty.
    pub muted: String,
}

/// The last part of a path, either separator: `/clients/acme/Q3.pptx` is `Q3.pptx`. Empty for the
/// root.
fn leaf(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
}

/// Turns an audit event into an [`EventLine`], using the device's name when it is known.
pub fn event_line(e: &AuditEvent, devices: &[crate::ui::controller::DeviceRow]) -> EventLine {
    let text = |key: &str| {
        e.detail
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
    };
    let who = e
        .device_id
        .as_ref()
        .and_then(|id| devices.iter().find(|d| &d.id == id))
        .map(|d| d.name.clone());
    let device = || who.clone().unwrap_or_else(|| "A device".to_owned());
    let line = |what: String, muted: &str| EventLine {
        what,
        muted: muted.to_owned(),
    };
    let share = text("share");
    let file = text("path").map(leaf).filter(|f| !f.is_empty());
    let in_share = |prefix: &str| share.map(|s| format!("{prefix} {s}")).unwrap_or_default();
    match e.event.as_str() {
        "access" if matches!(e.outcome, Outcome::Refused | Outcome::Error) => {
            let thing = file.or(share).unwrap_or("a file");
            let why = text("reason").map(format::plain_reason).unwrap_or_default();
            line(format!("{} was refused {thing}", device()), &why)
        }
        "access" => {
            let (verb, thing) = match text("action") {
                Some("fetch") => ("downloaded", file.unwrap_or("a file")),
                Some("hash") => ("checked", file.unwrap_or("a file")),
                Some("stream") => ("streamed", file.unwrap_or("a file")),
                Some("preview" | "thumbnail") => ("previewed", file.unwrap_or("a file")),
                Some("list") => ("browsed", file.or(share).unwrap_or("a folder")),
                _ => ("opened", file.or(share).unwrap_or("a file")),
            };
            let prefix = if verb == "browsed" { "in" } else { "from" };
            // A listing of the share's top has no file name: the share is the thing, nothing more.
            let muted = if file.is_none() && verb == "browsed" {
                String::new()
            } else {
                in_share(prefix)
            };
            line(format!("{} {verb} {thing}", device()), &muted)
        }
        // Whose Tailscale account it was is a technical record (Activity shows it on hover).
        "pair.approved" => line(
            format!(
                "{} was paired",
                text("name").map_or_else(device, str::to_owned)
            ),
            "",
        ),
        // Only the owner, at this computer, opens Add a device.
        "pair.window_opened" => line("You opened Add a device".into(), ""),
        "pair.window_closed" => line(
            "Add a device was closed".into(),
            &text("reason").map(format::plain_reason).unwrap_or_default(),
        ),
        "pair.denied" => line("A pairing request was denied".into(), ""),
        "pair.expired" => line("A pairing request timed out".into(), ""),
        "pair.collected" => line(format!("{} finished pairing", device()), ""),
        "pair.abandoned" => line("An approved device never finished pairing".into(), ""),
        "device.revoked" => line(format!("{} was revoked", device()), ""),
        "device.purged" => line("Old revoked devices were removed".into(), ""),
        "token.rotated" => line(format!("{} renewed its token", device()), ""),
        "auth.refused" => line(
            "A request was refused".into(),
            &text("reason").map(format::plain_reason).unwrap_or_default(),
        ),
        "identity.mismatch" => line(
            format!("{} came from an unexpected network identity", device()),
            "",
        ),
        // The same token, arriving from a different device than it paired from. The node's own
        // name is a technical detail: Activity shows it on hover.
        "identity.node_changed" => line(
            format!("{} connected from a different device", device()),
            "",
        ),
        "kill_switch" => line("Everyone was disconnected".into(), ""),
        "listener.paused" => {
            let minutes = e
                .detail
                .get("seconds")
                .and_then(|v| v.as_u64())
                .map(|s| format!("for {} min", s.div_ceil(60)))
                .unwrap_or_default();
            line("Listening was paused".into(), &minutes)
        }
        "listener.resumed" => line("Listening resumed".into(), ""),
        "listener.changed" => line("The network listeners changed".into(), ""),
        "shares.changed" => line("Shared folders were changed".into(), ""),
        "settings.changed" => line(
            "A setting was changed".into(),
            text("setting").unwrap_or(""),
        ),
        "cache.purged" => line("The preview cache was emptied".into(), ""),
        "stream.started" => line(
            format!(
                "{} started viewing {}",
                device(),
                text("app").unwrap_or("a window")
            ),
            file.unwrap_or(""),
        ),
        "stream.ended" => line(format!("{} stopped viewing", device()), ""),
        "stream.refused" => line(format!("{} was refused a stream", device()), ""),
        other => line(format::event_label(other), ""),
    }
}

/// Height of the slim update row (a hairline, a two-line title and explanation, padding).
const UPDATE_ROW: f32 = 58.0;
/// Height of a section heading (its gap above, the 32 px row and the gap below) and of one event.
const SECTION_HEADER: f32 = 66.0;
const EVENT_ROW: f32 = 32.0;
/// The fewest events "Recent activity" lists: below this it would not read as a list.
const MIN_EVENTS: usize = 3;

/// How many events fit in `left` points of the page: all [`RECENT_EVENTS`] when there is room,
/// fewer (never under [`MIN_EVENTS`]) when something above them, a banner or a paused heading, has
/// used it, so that the question under the list is not pushed below the fold at 1040 x 700.
fn recent_rows(left: f32) -> usize {
    let fit = ((left - SECTION_HEADER) / EVENT_ROW).floor();
    (fit.max(0.0) as usize).clamp(MIN_EVENTS, RECENT_EVENTS)
}

fn recent(ui: &mut egui::Ui, cx: &mut Cx<'_>, rows: usize) {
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
    let rows: Vec<&AuditEvent> = data.activity.iter().rev().take(rows).collect();
    widgets::card_with(ui, Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let last = rows.len() - 1;
        for (i, e) in rows.iter().enumerate() {
            ui.push_id(i, |ui| {
                event_row(ui, p, data, e, i < last, None);
            });
        }
    });
}

/// One event as a 36 px row: the time as `14:29` (tabular, so the column lines up), a problem's
/// icon, the sentence and, muted behind it, where or why. Shared with the Activity page.
/// `tint` fills the row (a problem in the log); the hairline under it is left off for the last.
/// The row's response is for the caller's tooltip.
pub(crate) fn event_row(
    ui: &mut egui::Ui,
    p: &Palette,
    data: &UiData,
    e: &AuditEvent,
    rule_below: bool,
    tint: Option<egui::Color32>,
) -> egui::Response {
    // The spec's desktop list row.
    const HEIGHT: f32 = 32.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), HEIGHT), Sense::hover());
    if let Some(fill) = tint {
        ui.painter().rect_filled(rect, 0, fill);
    }
    let pad = 16.0;
    let time_w = 48.0;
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
    // The time as "14:29", tabular so the column lines up; the seconds are in the hover details.
    cell(ui, x0, x0 + time_w, &mut |ui| {
        widgets::tabular(
            ui,
            &clock_hm(e.ts, data.offset),
            egui::FontId::new(theme::LABEL, theme::medium(ui.ctx())),
            p.text_3,
        );
    });
    // What happened, in words, with where or why behind it, muted. A problem carries its icon.
    let x1 = x0 + time_w + 8.0;
    cell(ui, x1, rect.right() - pad, &mut |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        match e.outcome {
            Outcome::Error | Outcome::Refused => {
                glyphs::icon(ui, Icon::Error, 14.0, p.danger);
            }
            Outcome::Warning => {
                glyphs::icon(ui, Icon::Warn, 14.0, p.warning);
            }
            Outcome::Ok => {}
        }
        let line = event_line(e, &data.devices);
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &line.what,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(theme::BODY, egui::FontFamily::Proportional),
                color: p.text_1,
                ..Default::default()
            },
        );
        if !line.muted.is_empty() {
            job.append(
                &line.muted,
                8.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(theme::LABEL, theme::medium(ui.ctx())),
                    color: p.text_3,
                    ..Default::default()
                },
            );
        }
        ui.add(egui::Label::new(job).truncate());
    });
    if rule_below {
        ui.painter().hline(
            rect.left() + pad..=rect.right() - pad,
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, p.line),
        );
    }
    response
}

/// `text` cut to fit `max_width` in `font`, with an ellipsis at the end: a sentence loses its
/// tail, unlike a path (see [`widgets::fit_middle`]), which keeps both ends.
fn fit_end(ctx: &egui::Context, text: &str, font: &egui::FontId, max_width: f32) -> String {
    let width_of =
        |s: &str| ctx.fonts_mut(|f| s.chars().map(|c| f.glyph_width(font, c)).sum::<f32>());
    if width_of(text) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    // The most characters that still fit with the ellipsis behind them.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if width_of(&candidate) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let head: String = chars[..lo].iter().collect();
    format!("{}\u{2026}", head.trim_end())
}

/// `14:29`: hours and minutes in the owner's time zone.
fn clock_hm(ts: gander_core::protocol::Timestamp, offset: time::UtcOffset) -> String {
    let t = ts.to_offset(offset);
    format!("{:02}:{:02}", t.hour(), t.minute())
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
                    // Times are shown in the owner's zone; the tests live in UTC.
                    data.offset = time::UtcOffset::UTC;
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

    /// The sample host with a firewall rule and Shields Up in the way, and nobody online.
    fn blocked() -> Arc<DemoController> {
        Arc::new(DemoController::sample_blocked_at(
            crate::ui::shot::fixed_now(),
        ))
    }

    /// The sample host: nothing blocks a connection.
    fn healthy() -> Arc<DemoController> {
        sample()
    }

    /// The top of the widget labelled `label`.
    fn top(h: &Harness<'_, Fx>, label: &str) -> f32 {
        h.get_by_label(label).rect().top()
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
    fn a_finished_checklist_is_one_quiet_line_that_can_be_dismissed() {
        let mut h = harness(healthy());
        assert!(h.query_by_label("Get set up").is_none());
        let line = h.get_by_label("You're set up").rect();
        // One line, not a card: about a control row high, and below the activity list.
        assert!(line.height() < 24.0, "{line:?}");
        assert!(line.top() > top(&h, "Recent activity"));
        h.get_by_label("Dismiss the setup summary").click();
        h.run();
        assert!(h.query_by_label("You're set up").is_none());
        assert!(h.state().state.setup_dismissed);
    }

    #[test]
    fn set_up_is_not_claimed_while_something_blocks_a_connection() {
        // A firewall rule is in the way.
        let h = harness(blocked());
        assert!(h.query_by_label("You're set up").is_none());
        // Nor while the listener is paused.
        let ctrl = healthy();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let h = harness(ctrl);
        assert!(h.query_by_label("You're set up").is_none());
        // Nor while a step is open.
        let h = harness(Arc::new(DemoController::empty()));
        assert!(h.query_by_label("You're set up").is_none());
    }

    #[test]
    fn a_host_with_nothing_in_its_way_is_ready_and_one_without_a_network_says_why() {
        let ctrl = healthy();
        let mut h = harness(Arc::clone(&ctrl));
        h.get_by_label("Gander is ready");
        for not in ["Not reachable yet", "Devices can't connect"] {
            assert!(h.query_by_label(not).is_none(), "{not}");
        }
        assert!(
            h.query_by_label("Something on this computer is blocking Gander")
                .is_none()
        );
        ctrl.edit_network(|n| n.interface = None);
        h.run();
        h.get_by_label("Not reachable yet");
        // The problem is said once: no second sentence under the heading, and no firewall card
        // beside a computer that is not on a private network at all.
        assert!(
            h.query_by_label_contains("Gander only listens on a private network")
                .is_none()
        );
        assert!(h.query_by_label("Gander is ready").is_none());
        h.get_by_label_contains("None found.");
        // The fix is the checklist's first step, with exactly one button for it.
        h.get_by_label("Private network: not done");
        h.get_by_label("Open Network").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Network));
    }

    #[test]
    fn no_private_network_hides_the_firewall_card_even_when_the_check_found_a_rule() {
        // A firewall rule was found; without a network that is moot.
        let ctrl = blocked();
        ctrl.edit_network(|n| n.interface = None);
        let h = harness(ctrl);
        h.get_by_label("Not reachable yet");
        assert!(
            h.query_by_label("Something on this computer is blocking Gander")
                .is_none()
        );
        assert!(h.query_by_label("See details").is_none());
    }

    #[test]
    fn with_a_device_connected_the_block_is_a_maybe_in_the_same_tone() {
        // "Devices can't connect" is provably wrong while one is connected.
        let ctrl = blocked();
        let mut status = ctrl.status();
        status
            .connected
            .push(crate::ui::controller::ConnectedDevice {
                id: gander_core::protocol::DeviceId::from(crate::ui::demo::PIXEL),
                name: "Pixel 9".into(),
            });
        ctrl.set_status(status);
        let h = harness(ctrl);
        h.get_by_label("Some devices may be blocked");
        assert!(h.query_by_label("Devices can't connect").is_none());
        // The cause and the way to the fix stay.
        h.get_by_label("Something on this computer is blocking Gander");
        h.get_by_label("See details");
        // And with nobody connected it is the plain statement.
        let h = harness(blocked());
        h.get_by_label("Devices can't connect");
        assert!(h.query_by_label("Some devices may be blocked").is_none());
    }

    #[test]
    fn a_firewall_problem_is_the_heading_and_its_card_is_the_first_thing_under_it() {
        // A firewall rule stops devices connecting, and nobody is connected.
        let mut h = harness(blocked());
        h.get_by_label("Devices can't connect");
        assert!(
            h.query_by_label("Gander is ready").is_none(),
            "never 'ready' beside a warning that devices cannot connect"
        );
        let heading = top(&h, "Devices can't connect");
        let card = top(&h, "Something on this computer is blocking Gander");
        assert!(card > heading, "the card is under the heading");
        // Nothing sits between them: everything else on the page is below the card.
        for later in ["Overview", "Recent activity"] {
            assert!(top(&h, later) > card, "{later} is below the card");
        }
        h.get_by_label("See details").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Network));
    }

    #[test]
    fn at_most_one_problem_card_and_the_update_question_is_a_quiet_row_below_the_overview() {
        let ctrl = sample();
        ctrl.set_updates(crate::update::UpdateView {
            supported: true,
            consent: None,
            ..crate::update::UpdateView::unsupported()
        });
        let h = harness(ctrl);
        let question = top(&h, crate::ui::pages::updates::CONSENT_TITLE);
        // Below the overview and the recent events, not above them.
        assert!(question > top(&h, "Open Activity"), "below the tiles");
        assert!(question > top(&h, "Recent activity"), "below the events");
        // The one card on the page is the problem; the update is a row of text with a hairline
        // above it (a title and its two lines of explanation), with no fill.
        let row = h
            .get_by_label(crate::ui::pages::updates::CONSENT_TITLE)
            .rect();
        let body = h
            .get_by_label(crate::ui::pages::updates::CONSENT_BODY)
            .rect();
        assert!(body.bottom() - row.top() < 64.0, "slim: {row:?} {body:?}");
    }

    #[test]
    fn a_failed_install_is_the_one_update_that_is_shown_high() {
        use crate::update::{AvailableView, InstallPhase};
        let ctrl = healthy();
        ctrl.set_updates(crate::update::UpdateView {
            supported: true,
            consent: Some(true),
            available: Some(AvailableView {
                version: "0.3.0".into(),
                notes: String::new(),
            }),
            phase: InstallPhase::Failed("disk full".into()),
            ..crate::update::UpdateView::unsupported()
        });
        let h = harness(ctrl);
        let failed = top(&h, "Update available: Gander 0.3.0");
        assert!(failed < top(&h, "Overview"), "above the overview");
        // A plain offer is not: it waits at the bottom.
        let ctrl = healthy();
        ctrl.set_updates(crate::update::UpdateView {
            supported: true,
            consent: Some(true),
            available: Some(AvailableView {
                version: "0.3.0".into(),
                notes: String::new(),
            }),
            ..crate::update::UpdateView::unsupported()
        });
        let h = harness(ctrl);
        assert!(top(&h, "Update available: Gander 0.3.0") > top(&h, "Recent activity"));
    }

    #[test]
    fn a_paused_host_is_not_called_ready_and_has_one_way_out() {
        let ctrl = sample();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let mut h = harness(Arc::clone(&ctrl));
        h.get_by_label("Paused");
        h.get_by_label_contains("9:52");
        assert!(h.query_by_label("Gander is ready").is_none());
        // The firewall card waits: a paused listener is the only message.
        assert!(
            h.query_by_label("Something on this computer is blocking Gander")
                .is_none()
        );
        h.get_by_label("Resume now").click();
        h.run();
        assert!(ctrl.calls().contains(&Call::Resume));
    }

    #[test]
    fn ready_is_claimed_for_a_usable_host_and_not_for_a_new_one() {
        // A network, a share and a device: ready, even though start at sign-in is still open.
        let ctrl = healthy();
        ctrl.edit_settings(|s| s.autostart.enabled = false);
        let h = harness(ctrl);
        h.get_by_label("Gander is ready");
        h.get_by_label("Start at sign-in: not done");
        // A host with a network and nothing else is not.
        let h = harness(Arc::new(DemoController::empty()));
        h.get_by_label("Finish setting up");
        assert!(h.query_by_label("Gander is ready").is_none());
    }

    #[test]
    fn a_live_session_is_the_hero_and_stop_ends_it() {
        let ctrl = healthy();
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
        // The sample log has six events; the oldest ("You opened Add a device") is left out.
        assert!(
            h.query_by_label_contains("You opened Add a device")
                .is_none()
        );
        assert!(
            h.query_by_label_contains("Galaxy Tab S9 connected from a different device")
                .is_some()
        );
        assert!(h.query_by_label_contains("A request was refused").is_some());
        h.get_by_label("See all activity").click();
        h.run();
        assert_eq!(h.state().out.open_page, Some(Page::Activity));
    }

    #[test]
    fn recent_activity_reads_as_sentences_with_clock_times_and_no_raw_details() {
        let h = harness(sample());
        // "14:29", not "14:29:00"; the newest event is a minute before the fixed clock.
        h.get_by_label("14:29");
        h.get_by_label_contains("Pixel 9 downloaded Quarterly review.pptx");
        h.get_by_label_contains("from Documents");
        // The raw key/value details of the audit log stay in Activity.
        for raw in ["node tab-s9-2", "action fetch", "path /", "share Documents"] {
            assert!(
                h.query_by_label_contains(raw).is_none(),
                "{raw} leaked into Home"
            );
        }
        assert!(h.query_by_label("14:29:00").is_none());
    }

    #[test]
    fn events_become_sentences() {
        let ctrl = sample();
        let data = UiData::fetch(&*ctrl);
        let line = |kind: &str| {
            let e = data.activity.iter().find(|e| e.event == kind).unwrap();
            event_line(e, &data.devices)
        };
        assert_eq!(
            line("access"),
            EventLine {
                what: "Pixel 9 browsed Acme".into(),
                muted: "in Projects".into(),
            },
            "the first access event is the listing"
        );
        assert_eq!(
            line("pair.approved"),
            EventLine {
                what: "Pixel 9 was paired".into(),
                muted: String::new(),
            }
        );
        assert_eq!(
            line("auth.refused"),
            EventLine {
                what: "A request was refused".into(),
                muted: "not a paired device".into(),
            }
        );
        assert_eq!(
            line("identity.node_changed"),
            EventLine {
                what: "Galaxy Tab S9 connected from a different device".into(),
                // The node's own name is a technical detail, shown on hover in Activity.
                muted: String::new(),
            }
        );
        // Unknown kinds fall back to the label, and a path is cut to its file name either way.
        assert_eq!(leaf("/clients/acme/Q3 deck.pptx"), "Q3 deck.pptx");
        assert_eq!(leaf("C:\\Projects\\Q3.pptx"), "Q3.pptx");
        assert_eq!(leaf("/"), "");
        assert_eq!(
            clock_hm(crate::ui::shot::fixed_now(), time::UtcOffset::UTC),
            "14:30"
        );
    }

    #[test]
    fn the_events_shrink_to_leave_room_for_what_is_under_them() {
        // Plenty of room: all five. Little: three, never fewer, never more than five.
        assert_eq!(recent_rows(1000.0), RECENT_EVENTS);
        assert_eq!(recent_rows(SECTION_HEADER + 5.0 * EVENT_ROW), 5);
        assert_eq!(recent_rows(SECTION_HEADER + 4.0 * EVENT_ROW + 10.0), 4);
        assert_eq!(recent_rows(SECTION_HEADER + EVENT_ROW), MIN_EVENTS);
        assert_eq!(recent_rows(-50.0), MIN_EVENTS);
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
