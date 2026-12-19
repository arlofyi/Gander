// SPDX-License-Identifier: Apache-2.0
//! The content of each window as a free function over `(egui::Context, state, Cx)`, so the same
//! drawing code runs in the live application, in the offscreen screenshots and in the tests.
//!
//! - [`main_window`]: the custom title bar, the live band while a device streams, the 232 px
//!   sidebar (status block, pages, Add a device and Disconnect everyone at the bottom), the
//!   kill-switch result band, and the current page (mockups 38 to 45, 48; spec section 4.2).
//! - [`add_device_window`]: Add a device (mockups 41, 42).
//! - The overlays ([`toast_stack`], [`tray_flyout`], [`viewing_pill`]) live in
//!   [`super::overlays`] and are re-exported here.

use egui::{Align, CornerRadius, Layout, Margin, Sense, Stroke, Vec2};

use super::chrome;
use super::controller::HostStatus;
use super::format;
use super::glyphs::{self, Icon};
use super::model::{Page, UiData};
use super::motion::{self, COMPONENT};
use super::pages::{self, Cx};
use super::theme::{self, pal, pal_ctx};
use super::widgets::{self, Bar, Btn, Dot, Kind};

pub use super::overlays::{
    FLYOUT_WIDTH, FlyoutOut, TOAST_WIDTH, flyout_size, pill_size, reveal, toast_stack,
    toast_stack_size, tray_flyout, viewing_pill,
};

/// What the kill switch did, for the result band (mockup 48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillReport {
    /// Local clock time it was used, `14:07`.
    pub at: String,
    /// Connections open when it was used.
    pub connections: usize,
    /// Whether a stream was running.
    pub stream: bool,
}

impl KillReport {
    /// A report for the status just before the kill switch, at local `now`.
    pub fn new(status: &HostStatus, now: time::OffsetDateTime) -> Self {
        Self {
            at: format!("{:02}:{:02}", now.hour(), now.minute()),
            connections: status.connected.len(),
            stream: status.stream.is_some(),
        }
    }

    /// "1 stream and 2 connections ended."
    pub fn summary(&self) -> String {
        let conns = match self.connections {
            0 => "No device was connected".to_owned(),
            1 => "1 connection ended".to_owned(),
            n => format!("{n} connections ended"),
        };
        if self.stream {
            format!("The stream and {}.", conns.to_lowercase())
        } else {
            format!("{conns}.")
        }
    }
}

/// What each page remembers.
#[derive(Default, Debug)]
pub struct PageStates {
    /// Home page.
    pub home: pages::home::State,
    /// Shares page.
    pub shares: pages::shares::State,
    /// Devices page.
    pub devices: pages::devices::State,
    /// Add device window.
    pub add_device: pages::add_device::State,
    /// Activity page.
    pub activity: pages::activity::State,
    /// Settings page.
    pub settings: pages::settings::State,
    /// The kill switch's result band, until dismissed.
    pub kill: Option<KillReport>,
}

/// What the main window asks the application to do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MainOut {
    /// The owner picked another page.
    pub next_page: Option<Page>,
    /// The owner pressed Disconnect everyone.
    pub kill: bool,
}

/// Width of the sidebar.
const SIDEBAR_WIDTH: f32 = 232.0;
/// Height of a navigation row and the gap between rows.
const NAV_ROW: f32 = 32.0;
const NAV_GAP: f32 = 2.0;
/// Page padding at the sides and above the content (spec 3.5: desktop page padding 32).
const PAGE_PAD: f32 = 32.0;
/// The content never grows wider than this: on a maximised window it sits in the middle.
const CONTENT_MAX_WIDTH: f32 = 960.0;

/// The Gander window: title bar, live band, sidebar and the current page.
pub fn main_window(
    ctx: &egui::Context,
    page: Page,
    states: &mut PageStates,
    cx: &mut Cx<'_>,
) -> MainOut {
    let mut out = MainOut::default();
    let p = pal_ctx(ctx);
    chrome::title_bar(ctx, "Gander", Some(&cx.data.status.host_name));
    // Home shows the session as its hero; every other page keeps the band, so "someone is looking"
    // and Stop never leave the screen.
    if page != Page::Home {
        live_band(ctx, cx);
    }
    egui::SidePanel::left("nav")
        .exact_width(SIDEBAR_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(p.surface_2).inner_margin(Margin {
            left: 12,
            right: 12,
            top: 16,
            bottom: 16,
        }))
        .show(ctx, |ui| nav(ui, page, cx, &mut out));
    page_layer(ctx, true, |ui| {
        kill_band(ui, page, states, cx);
        match page {
            Page::Home => pages::home::show(ui, &mut states.home, cx),
            Page::Shares => pages::shares::show(ui, &mut states.shares, cx),
            Page::Devices => pages::devices::show(ui, &mut states.devices, cx),
            Page::Activity => pages::activity::show(ui, &mut states.activity, cx),
            Page::Network => pages::network::show(ui, cx),
            Page::Settings => pages::settings::show(ui, &mut states.settings, cx),
        }
    });
    // A page asked for another page (Home's checklist and tiles).
    if let Some(next) = cx.out.open_page.take() {
        out.next_page = Some(next);
    }
    chrome::window_border(ctx);
    out
}

/// The content page: `bg`, a 1 px `line` against the sidebar (`sidebar_edge`), padded 32 at the
/// sides and above (spec 3.5) and 24 below, at most [`CONTENT_MAX_WIDTH`] wide and centred.
fn page_layer(ctx: &egui::Context, sidebar_edge: bool, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal_ctx(ctx);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            if sidebar_edge {
                ui.painter().vline(
                    rect.left() + 0.5,
                    rect.y_range(),
                    Stroke::new(1.0_f32, p.line),
                );
            }
            let width = (rect.width() - 2.0 * PAGE_PAD).min(CONTENT_MAX_WIDTH);
            let left = rect.center().x - width / 2.0;
            let inner = egui::Rect::from_min_max(
                egui::pos2(left, rect.top() + PAGE_PAD),
                egui::pos2(left + width, rect.bottom() - 24.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::Min)),
            );
            add(&mut child);
        });
}

fn nav(ui: &mut egui::Ui, page: Page, cx: &mut Cx<'_>, out: &mut MainOut) {
    status_block(ui, cx.data);
    ui.add_space(16.0);
    ui.spacing_mut().item_spacing.y = NAV_GAP;
    let net = &cx.data.network;
    let active_devices = cx
        .data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_none())
        .count();
    let first = ui.cursor().top();
    let mut selected_row = 0usize;
    for (i, pg) in Page::ALL.into_iter().enumerate() {
        let (icon, count, alert) = match pg {
            Page::Home => (Icon::Home, String::new(), false),
            Page::Shares => (Icon::Folder, cx.data.shares.len().to_string(), false),
            Page::Devices => (Icon::Phone, active_devices.to_string(), false),
            Page::Activity => (Icon::Pulse, String::new(), false),
            Page::Network => {
                let bad = net.self_check.has_problems() || net.interface.is_none();
                (
                    Icon::Net,
                    if bad { "!".to_owned() } else { String::new() },
                    bad,
                )
            }
            Page::Settings => (Icon::Gear, String::new(), false),
        };
        if page == pg {
            selected_row = i;
        }
        if nav_item(ui, icon, pg.title(), &count, alert, page == pg).clicked() {
            out.next_page = Some(pg);
        }
    }
    // The selection bar slides between rows (component motion; it jumps when motion is off).
    let p = pal(ui);
    let at = motion::toward(
        ui.ctx(),
        egui::Id::new("gander-nav-bar"),
        selected_row as f32,
        COMPONENT,
    );
    let x = ui.min_rect().left() + 4.0;
    let y = first + NAV_ROW / 2.0 + at * (NAV_ROW + NAV_GAP);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(x, y - 8.0), Vec2::new(2.0, 16.0)),
        1,
        p.primary,
    );
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let kill = ui
            .add(
                Btn::new("Disconnect everyone")
                    .kind(Kind::DangerOutline)
                    .icon(Icon::Power)
                    .full_width(),
            )
            .on_hover_text(
                "Kill switch: drops every session and closes pairing. Paired devices \
                 can reconnect; revoke a device to lock it out.",
            );
        if kill.clicked() {
            out.kill = true;
        }
        if ui
            .add(
                // Secondary, not filled: the page owns the one primary action of a screen.
                Btn::new("Add a device")
                    .kind(Kind::Secondary)
                    .icon(Icon::Plus)
                    .full_width(),
            )
            .clicked()
        {
            cx.out.open_add_device = true;
        }
    });
}

/// The block at the top of the sidebar: a status dot and line, and under it the address devices
/// connect to in mono (or, with no private network, what that means). While someone is looking it
/// carries the breathing live dot. The sidebar is a fixed 232 px: every line wraps or is cut inside
/// the block, so a long status never widens the sidebar or pushes the page.
fn status_block(ui: &mut egui::Ui, data: &UiData) {
    let p = pal(ui);
    let (dot, text) = status_line(data);
    // The countdown belongs to Home's "Paused" heading, beside Resume now: one place, not three.
    let text = if dot == Dot::Off && data.status.paused_for.is_some() {
        "Paused".to_owned()
    } else {
        text
    };
    let address = data
        .network
        .bound
        .iter()
        .find(|a| !a.ip().is_loopback())
        .map(|a| format::socket(*a));
    egui::Frame::new()
        .fill(p.surface_1)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                widgets::status_dot(ui, dot, 16.0);
                // What is left of the row after the dot: the sentence wraps inside it.
                let room = ui.available_width();
                ui.allocate_ui_with_layout(
                    Vec2::new(room, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(room);
                        let rt = if dot == Dot::Live {
                            theme::semi(ui, &text, theme::LABEL, p.text_1)
                        } else {
                            theme::label(ui, &text).color(p.text_1)
                        };
                        ui.add(egui::Label::new(rt).wrap());
                    },
                );
            });
            // The address is one token and is cut if it must be; a sentence wraps.
            if let Some(a) = &address {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.add(
                        egui::Label::new(theme::mono(ui, a).color(p.text_3))
                            .truncate()
                            .selectable(false),
                    );
                });
            } else if data.network.interface.is_none() {
                ui.horizontal_top(|ui| {
                    ui.add_space(20.0);
                    let room = ui.available_width();
                    ui.allocate_ui_with_layout(
                        Vec2::new(room, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(room);
                            ui.add(
                                egui::Label::new(
                                    theme::label(ui, "Only this computer can connect.")
                                        .color(p.text_3),
                                )
                                .wrap()
                                .selectable(false),
                            );
                        },
                    );
                });
            }
        });
}

/// One navigation row: icon, title, an optional count, hover and selected tones. The count is
/// painted with tabular figures; a "!" is red (the page has a definite problem: devices cannot connect).
fn nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    count: &str,
    alert: bool,
    selected: bool,
) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), NAV_ROW), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
    });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let ctx = ui.ctx();
    let on = motion::flag(ctx, resp.id.with("on"), selected, COMPONENT);
    let hover = motion::flag(ctx, resp.id.with("hover"), resp.hovered(), motion::MICRO);
    let radius = CornerRadius::same(8);
    let fill = theme::mix(
        theme::mix(
            egui::Color32::TRANSPARENT,
            p.surface_3.gamma_multiply(0.6),
            hover,
        ),
        p.surface_3,
        on,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    let ink = theme::mix(p.text_2, p.text_1, on.max(hover * 0.6));
    glyphs::paint(
        painter,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(16.0),
        ),
        icon,
        ink,
    );
    let family = if selected {
        theme::medium(ctx)
    } else {
        egui::FontFamily::Proportional
    };
    painter.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::new(theme::BODY, family),
        theme::mix(p.text_2, p.text_1, on.max(hover * 0.6)),
    );
    if !count.is_empty() {
        let (font, color) = if alert {
            (
                egui::FontId::new(theme::CAPTION, theme::semibold(ctx)),
                p.danger,
            )
        } else {
            (
                egui::FontId::new(theme::CAPTION, theme::medium(ctx)),
                p.text_2,
            )
        };
        widgets::paint_tabular(
            ui,
            egui::pos2(rect.right() - 12.0, rect.center().y),
            count,
            font,
            color,
        );
    }
    widgets::focus_ring(ui, &resp, rect, radius);
    resp
}

pub(super) fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The status line under the computer's name, in the nav and the tray flyout. It follows the
/// worst state, in the order Home's heading does ([`pages::home::blocker`]): a paused listener, no
/// private network, a problem the connectivity check found, and only then the good news. The
/// sidebar never says "Listening" in green while Home says "Devices can't connect".
pub fn status_line(data: &UiData) -> (Dot, String) {
    use pages::home::Blocker;
    let status = &data.status;
    if let Some(s) = &status.stream {
        let by = if s.audio {
            "Being viewed with sound"
        } else {
            "Being viewed"
        };
        return (Dot::Live, format!("{by} by {}", s.device_name));
    }
    match pages::home::blocker(data) {
        Some(Blocker::Paused) => {
            let left = status.paused_for.unwrap_or_default();
            (
                Dot::Off,
                format!("Paused \u{b7} {} left", format::countdown(left)),
            )
        }
        // Both are definite blocks, not maybes: the error tone, like Home's heading.
        Some(Blocker::NoNetwork) => (Dot::Bad, "Not reachable yet".to_owned()),
        Some(Blocker::Firewall) => (Dot::Bad, "Devices can't connect".to_owned()),
        None => match data.network.adapter {
            gander_core::protocol::host::TrustAdapterKind::Tailscale => {
                (Dot::Ok, "Listening on Tailscale".to_owned())
            }
            gander_core::protocol::host::TrustAdapterKind::Generic => {
                (Dot::Ok, "Listening on your private network".to_owned())
            }
        },
    }
}

/// "Pixel 9 is viewing PowerPoint" with the file, time and Stop stream, across the top of a
/// window while a device streams (design doc 9.3): `live_container` with a breathing live dot,
/// text in `text_1`, and Stop as the on-live button. Quiet enough to live under the title bar all
/// session, loud enough (the one orange thing on the page) to be seen.
fn live_band(ctx: &egui::Context, cx: &Cx<'_>) {
    let Some(s) = &cx.data.status.stream else {
        return;
    };
    let p = pal_ctx(ctx);
    egui::TopBottomPanel::top("live-band")
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(p.live_container)
                .inner_margin(Margin {
                    left: 16,
                    right: 12,
                    top: 8,
                    bottom: 8,
                }),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                widgets::live_dot(ui, p.live_text, 28.0);
                ui.label(theme::semi(
                    ui,
                    format!("{} is viewing {}", s.device_name, s.viewing(&s.app_name)),
                    theme::BODY,
                    p.text_1,
                ));
                let mut what = s.file_name.clone();
                if let Some(e) = cx.data.stream_elapsed {
                    what.push_str(&format!(" \u{b7} {}", format::countdown(e)));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Btn::new("Stop stream").kind(Kind::OnLive).compact())
                        .clicked()
                    {
                        cx.ctrl.stop_stream();
                    }
                    ui.add_space(6.0);
                    // What it may do is its own phrase behind a divider, not a third item of the
                    // file's run-on line.
                    ui.add(
                        egui::Label::new(
                            theme::label(ui, "It can click and type in that window")
                                .color(p.text_2),
                        )
                        .truncate(),
                    );
                    let (divider, _) = ui.allocate_exact_size(Vec2::new(1.0, 16.0), Sense::hover());
                    ui.painter().rect_filled(
                        divider,
                        0,
                        theme::mix(p.live_container, p.live, 0.35),
                    );
                    ui.add(egui::Label::new(theme::text(what, theme::BODY, p.text_1)).truncate());
                });
            });
        });
    // A hairline in a tint of the live colour closes the band.
    egui::TopBottomPanel::top("live-band-edge")
        .exact_height(1.0)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(theme::mix(p.live_container, p.live, 0.35)))
        .show(ctx, |_| {});
}

/// The kill-switch result band (mockup 48) and, on pages other than Home, the paused band.
///
/// - What the kill switch did is one warning with Dismiss. It no longer repeats the countdown or
///   carries Resume now: that is the "Paused" heading's job on Home.
/// - A paused listener on any other page gets its own bar with Resume now. Home never shows it,
///   because its heading already is that message (one "Paused", one countdown, one Resume).
fn kill_band(ui: &mut egui::Ui, page: Page, states: &mut PageStates, cx: &Cx<'_>) {
    if let Some(k) = &states.kill {
        let title = format!("Everyone was disconnected at {}.", k.at);
        // While Gander is paused the heading below already says that nothing can connect and
        // pairing is closed; saying "paired devices can reconnect" beside it would contradict it.
        let body = if cx.data.status.paused_for.is_some() {
            format!("{} To keep a device out for good, revoke it.", k.summary())
        } else {
            format!(
                "{} Pairing is closed. Paired devices can reconnect; revoke a device to lock it out.",
                k.summary()
            )
        };
        let mut dismissed = false;
        widgets::infobar_with(ui, Bar::Warn, Icon::Power, &title, &body, |ui| {
            dismissed = ui.add(Btn::new("Dismiss")).clicked();
        });
        if dismissed {
            states.kill = None;
        }
        ui.add_space(14.0);
    }
    if let Some(left) = cx.data.status.paused_for
        && page != Page::Home
    {
        widgets::infobar_with(
            ui,
            Bar::Warn,
            Icon::Pause,
            "Gander is paused.",
            &format!(
                "No device can connect until Gander listens again, in {}.",
                format::countdown(left)
            ),
            |ui| {
                if ui.add(Btn::new("Resume now")).clicked() {
                    cx.ctrl.resume_listener();
                }
            },
        );
        ui.add_space(14.0);
    }
}

/// The Add a device window.
pub fn add_device_window(ctx: &egui::Context, states: &mut PageStates, cx: &mut Cx<'_>) {
    chrome::dialog_title_bar(ctx, "Gander", Some(&cx.data.status.host_name));
    live_band(ctx, cx);
    page_layer(ctx, false, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                pages::add_device::show(ui, &mut states.add_device, cx);
            });
    });
    chrome::window_border(ctx);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::ui::controller::{FolderPicker, HostController as _, StreamSessionView};
    use crate::ui::demo::{Call, DemoController};
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    /// A main window over a demo host: the page it shows follows the sidebar like the application.
    struct Fx {
        ctrl: Arc<DemoController>,
        states: PageStates,
        out: Outbox,
        page: Page,
        killed: bool,
    }

    fn window(ctrl: Arc<DemoController>, page: Page) -> Harness<'static, Fx> {
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::builder()
            .with_size(Vec2::new(1040.0, 700.0))
            .build_state(
                move |ctx, fx: &mut Fx| {
                    let mut data = UiData::fetch(&*fx.ctrl);
                    data.stream_elapsed = Some(std::time::Duration::from_secs(252));
                    let mut cx = Cx {
                        data: &data,
                        ctrl: &*fx.ctrl,
                        picker: &picker,
                        out: &mut fx.out,
                    };
                    let out = main_window(ctx, fx.page, &mut fx.states, &mut cx);
                    if let Some(next) = out.next_page {
                        fx.page = next;
                    }
                    fx.killed |= out.kill;
                },
                Fx {
                    ctrl,
                    states: PageStates::default(),
                    out: Outbox::default(),
                    page,
                    killed: false,
                },
            );
        theme::install(&h.ctx);
        h.run();
        h
    }

    fn streaming() -> Arc<DemoController> {
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        ctrl.set_stream(Some(StreamSessionView {
            device_name: "Pixel 9".into(),
            file_name: "Q3 review deck.pptx".into(),
            app_name: "PowerPoint".into(),
            audio: false,
        }));
        ctrl
    }

    #[test]
    fn home_comes_first_in_the_sidebar_and_in_the_window() {
        assert_eq!(Page::ALL[0], Page::Home);
        assert_eq!(Page::ALL.len(), 6);
        let h = window(Arc::new(DemoController::empty()), Page::Home);
        for title in [
            "Home", "Shares", "Devices", "Activity", "Network", "Settings",
        ] {
            h.get_by_label(title);
        }
        // A new host has not finished setting up, and does not say it is ready.
        h.get_by_label("Finish setting up");
        // The window draws its own title bar.
        for button in ["Minimise", "Maximise", "Close"] {
            h.get_by_label(button);
        }
        h.get_by_label("STUDIO-PC");
    }

    #[test]
    fn the_sidebar_switches_pages() {
        let mut h = window(Arc::new(DemoController::empty()), Page::Home);
        h.get_by_label("Devices").click();
        h.run();
        assert_eq!(h.state().page, Page::Devices);
        h.get_by_label("Home").click();
        h.run();
        assert_eq!(h.state().page, Page::Home);
    }

    #[test]
    fn a_page_can_send_the_owner_to_another_page() {
        let mut h = window(Arc::new(DemoController::empty()), Page::Home);
        h.get_by_label("Open Shares").click();
        h.run();
        assert_eq!(h.state().page, Page::Shares);
    }

    #[test]
    fn add_a_device_and_the_kill_switch_stay_in_the_sidebar_on_every_page() {
        for page in [Page::Home, Page::Activity, Page::Settings] {
            let mut h = window(Arc::new(DemoController::empty()), page);
            h.get_by_label("Disconnect everyone").click();
            h.run();
            assert!(h.state().killed, "{page:?}");
        }
        // Activity has no button of its own with that name.
        let mut h = window(Arc::new(DemoController::empty()), Page::Activity);
        h.get_by_label("Add a device").click();
        h.run();
        assert!(h.state().out.open_add_device);
    }

    /// The sample host with the problem its connectivity check finds cleared.
    fn healthy() -> Arc<DemoController> {
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        ctrl.edit_network(|n| {
            n.self_check = crate::ui::controller::SelfCheckView {
                done: true,
                ..Default::default()
            }
        });
        ctrl
    }

    #[test]
    fn the_sidebar_says_when_someone_is_looking() {
        let h = window(streaming(), Page::Settings);
        h.get_by_label_contains("Being viewed by Pixel 9");
        let h = window(healthy(), Page::Settings);
        h.get_by_label_contains("Listening on Tailscale");
    }

    #[test]
    fn the_sidebar_follows_the_worst_state_like_home_does() {
        // Home says "Devices can't connect" while a firewall rule stops devices: so does the sidebar.
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        let h = window(Arc::clone(&ctrl), Page::Settings);
        h.get_by_label("Devices can't connect");
        assert!(
            h.query_by_label_contains("Listening on Tailscale")
                .is_none()
        );
        let h = window(Arc::clone(&ctrl), Page::Home);
        assert_eq!(
            h.query_all_by_label("Devices can't connect").count(),
            2,
            "the sidebar and Home's heading say the same thing"
        );
        // Paused: the sidebar says so, without a second countdown.
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let h = window(ctrl, Page::Settings);
        h.get_by_label("Paused");
        assert!(
            h.query_by_label_contains("9:52").is_some(),
            "the band has it"
        );
        assert_eq!(h.query_all_by_label_contains("9:52").count(), 1);
    }

    #[test]
    fn one_problem_has_one_severity_and_one_name_everywhere() {
        // A firewall rule or Shields Up is a definite block: the error tone and the same words in
        // the sidebar, on Home and in the flyout (see `overlays`), not an amber "may not".
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        let data = UiData::fetch(&*ctrl);
        assert_eq!(
            status_line(&data),
            (Dot::Bad, "Devices can't connect".to_owned())
        );
        ctrl.edit_network(|n| n.interface = None);
        let data = UiData::fetch(&*ctrl);
        assert_eq!(
            status_line(&data),
            (Dot::Bad, "Not reachable yet".to_owned())
        );
        // Healthy: green.
        assert_eq!(status_line(&UiData::fetch(&*healthy())).0, Dot::Ok);
    }

    #[test]
    fn the_kill_bar_does_not_promise_reconnection_beside_a_paused_heading() {
        let kill = KillReport {
            at: "14:07".into(),
            connections: 2,
            stream: true,
        };
        // Paused: Home's heading says nothing can connect; the bar says what ended, and the way
        // to keep a device out.
        let ctrl = healthy();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let mut h = window(Arc::clone(&ctrl), Page::Home);
        h.state_mut().states.kill = Some(kill.clone());
        h.run();
        assert!(
            h.query_by_label_contains("Paired devices can reconnect")
                .is_none()
        );
        assert!(h.query_by_label_contains("revoke it").is_some());
        assert_eq!(
            h.query_all_by_label_contains("pairing is closed").count(),
            1
        );
        // Not paused: they can reconnect at once, and the bar says so.
        let mut h = window(healthy(), Page::Home);
        h.state_mut().states.kill = Some(kill);
        h.run();
        assert!(
            h.query_by_label_contains("Paired devices can reconnect")
                .is_some()
        );
    }

    #[test]
    fn the_update_question_is_in_view_at_1040_by_700_even_with_the_kill_bar_and_paused_heading() {
        use crate::ui::pages::updates::CONSENT_BODY;
        // The worst case for height: the kill-switch bar, the paused heading and a firewall-free
        // sample with the update question still open.
        let ctrl = healthy();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        let mut h = window(Arc::clone(&ctrl), Page::Home);
        h.state_mut().states.kill = Some(KillReport {
            at: "14:07".into(),
            connections: 2,
            stream: true,
        });
        h.run();
        let body = h.get_by_label(CONSENT_BODY).rect();
        assert!(body.bottom() <= 700.0 - 24.0, "{body:?} is below the page");
        // The plain page keeps all five events; the crowded one gives up some, never below three.
        let plain = window(healthy(), Page::Home);
        assert!(plain.get_by_label(CONSENT_BODY).rect().bottom() <= 700.0 - 24.0);
        assert_eq!(plain.query_all_by_label_contains(" browsed ").count(), 1);
    }

    #[test]
    fn a_long_status_wraps_inside_the_sidebar() {
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        ctrl.edit_network(|n| {
            n.interface = None;
            n.bound.clear();
        });
        let h = window(ctrl, Page::Settings);
        let line = h.get_by_label("Not reachable yet").rect();
        let why = h.get_by_label("Only this computer can connect.").rect();
        for r in [line, why] {
            assert!(
                r.right() <= SIDEBAR_WIDTH,
                "{r:?} leaves the 232 px sidebar"
            );
        }
        // The page starts where the sidebar ends: nothing widened it.
        let page = h.get_by_label_contains("Start-up, appearance").rect();
        assert!(page.left() >= SIDEBAR_WIDTH, "{page:?}");
        assert!(page.left() < SIDEBAR_WIDTH + 40.0, "{page:?}");
    }

    #[test]
    fn a_paused_listener_is_one_heading_with_one_resume_on_home_and_a_bar_elsewhere() {
        let ctrl = healthy();
        ctrl.pause_listener(std::time::Duration::from_secs(592));
        // Home: the heading is the message; no banner, no second countdown, no network warning.
        let h = window(Arc::clone(&ctrl), Page::Home);
        assert_eq!(
            h.query_all_by_label("Paused").count(),
            2,
            "the sidebar and Home's heading"
        );
        h.get_by_label("Resume now");
        assert!(h.query_by_label("Gander is paused.").is_none());
        assert_eq!(h.query_all_by_label_contains("9:52").count(), 1);
        // Another page: the bar with Resume now is there, once.
        let mut h = window(Arc::clone(&ctrl), Page::Devices);
        h.get_by_label("Gander is paused.");
        h.get_by_label("Resume now").click();
        h.run();
        assert!(ctrl.calls().contains(&Call::Resume));
    }

    #[test]
    fn other_pages_keep_the_live_band_and_home_shows_the_session_as_its_hero() {
        let ctrl = streaming();
        let mut h = window(Arc::clone(&ctrl), Page::Devices);
        h.get_by_label("Pixel 9 is viewing PowerPoint");
        h.get_by_label("It can click and type in that window");
        h.get_by_label("Stop stream").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::StopStream]);
        h.run();
        assert!(h.query_by_label("Pixel 9 is viewing PowerPoint").is_none());

        // On Home the hero says it, and there is exactly one Stop (get_by_label would panic on two).
        let h = window(streaming(), Page::Home);
        h.get_by_label("Pixel 9 is viewing Q3 review deck.pptx");
        assert!(h.query_by_label("Pixel 9 is viewing PowerPoint").is_none());
        h.get_by_label("Stop stream");
    }

    #[test]
    fn the_update_question_lives_on_home_and_not_on_every_page() {
        use crate::ui::pages::updates::CONSENT_TITLE;
        let h = window(Arc::new(DemoController::empty()), Page::Home);
        h.get_by_label(CONSENT_TITLE);
        for page in [Page::Shares, Page::Devices, Page::Activity, Page::Network] {
            let h = window(Arc::new(DemoController::empty()), page);
            assert!(h.query_by_label(CONSENT_TITLE).is_none(), "{page:?}");
        }
    }

    /// How long the window says it can sleep after it has settled (with motion on).
    fn settled_repaint_delay(ctrl: &Arc<DemoController>, page: Page) -> std::time::Duration {
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let ctx = egui::Context::default();
        theme::install(&ctx);
        motion::set_enabled(&ctx, true);
        let mut states = PageStates::default();
        let mut out = Outbox::default();
        let mut delay = std::time::Duration::ZERO;
        for frame in 0..8 {
            let input = egui::RawInput {
                time: Some(f64::from(frame) * 0.5),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1040.0, 700.0),
                )),
                ..Default::default()
            };
            let full = ctx.run(input, |ctx| {
                let data = UiData::fetch(&**ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out: &mut out,
                };
                main_window(ctx, page, &mut states, &mut cx);
            });
            delay = full
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map_or(std::time::Duration::ZERO, |v| v.repaint_delay);
        }
        delay
    }

    #[test]
    fn an_idle_window_never_repaints_and_only_the_live_dot_does() {
        let idle = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        for page in Page::ALL {
            assert_eq!(
                settled_repaint_delay(&idle, page),
                std::time::Duration::MAX,
                "{page:?} keeps repainting while nothing is live"
            );
        }
        // Someone is looking: the dot breathes, 12 to 15 frames a second, and nothing else.
        let delay = settled_repaint_delay(&streaming(), Page::Devices);
        assert!(
            delay <= std::time::Duration::from_millis(84),
            "the live dot breathes: {delay:?}"
        );
        // (egui reports the request less the time the frame took, so a little under 70 ms.)
        assert!(
            delay >= std::time::Duration::from_millis(45),
            "and not faster than that: {delay:?}"
        );
    }

    #[test]
    fn a_kill_report_is_a_warning_bar_with_dismiss() {
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        let mut h = window(ctrl, Page::Home);
        h.state_mut().states.home.setup_dismissed = true;
        h.state_mut().states.kill = Some(KillReport {
            at: "14:07".into(),
            connections: 2,
            stream: true,
        });
        h.run();
        h.get_by_label("Everyone was disconnected at 14:07.");
        h.get_by_label("Dismiss").click();
        h.run();
        assert!(
            h.query_by_label("Everyone was disconnected at 14:07.")
                .is_none()
        );
    }

    #[test]
    fn the_kill_report_counts_what_ended() {
        let k = KillReport {
            at: "14:07".into(),
            connections: 2,
            stream: true,
        };
        assert_eq!(k.summary(), "The stream and 2 connections ended.");
        let k = KillReport {
            at: "14:07".into(),
            connections: 0,
            stream: false,
        };
        assert_eq!(k.summary(), "No device was connected.");
    }
}
