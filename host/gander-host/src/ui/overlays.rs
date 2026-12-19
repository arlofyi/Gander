// SPDX-License-Identifier: Apache-2.0
//! The overlays: the toast stack, the tray flyout and the viewing pill. Each is a free function
//! over `(egui::Context, state)` like the windows in [`super::windows`], which re-exports them so
//! the application, the screenshots and the tests keep one import.
//!
//! - [`toast_stack`]: the notifications that need buttons (pairing request, Stream prompts).
//! - [`tray_flyout`]: the tray flyout (mockup 37). `tray-icon` only offers a native menu, so the
//!   flyout is a small borderless always-on-top egui window above the notification area.
//! - [`viewing_pill`]: the top-of-screen pill with Stop while a device streams (mockup 46).

use std::time::Duration;

use egui::{Align, Layout, Margin, Sense, Stroke, StrokeKind, Vec2};

use super::controller::{HostStatus, StreamSessionView};
use super::format;
use super::glyphs::{self, Icon};
use super::model::{Page, UiData};
use super::pages;
use super::theme::{self, pal, pal_ctx};
use super::toast::{Toast, ToastAction, ToastKind};
use super::widgets::{self, Btn, Dot, Kind};
use super::windows::{lower_first, status_line};

/// Height of one toast with buttons.
pub const TOAST_HEIGHT: f32 = 156.0;

/// The toast window: one card per toast. Returns the buttons the owner pressed.
pub fn toast_stack(ctx: &egui::Context, items: &[Toast]) -> Vec<(u64, ToastAction)> {
    let mut clicked = Vec::new();
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(egui::Color32::TRANSPARENT))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for t in items {
                ui.push_id(t.id, |ui| toast_card(ui, t, &mut clicked));
            }
        });
    clicked
}

fn toast_card(ui: &mut egui::Ui, t: &Toast, clicked: &mut Vec<(u64, ToastAction)>) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface_1)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(8)
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 12,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(TOAST_HEIGHT - 34.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                glyphs::lens(ui, 16.0);
                ui.label(theme::text("Gander", theme::LABEL, p.text_2));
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
                    ui.label(theme::text("now", theme::LABEL, p.text_2));
                });
            });
            ui.add_space(2.0);
            if matches!(t.kind, ToastKind::StreamStarted) {
                ui.horizontal(|ui| {
                    widgets::status(ui, Dot::Live, &t.title, theme::HEADING);
                });
            } else {
                ui.label(theme::semi(ui, &t.title, theme::HEADING, p.text_1));
            }
            ui.label(theme::text(&t.body, 12.5, p.text_2));
            ui.add_space(6.0);
            let buttons = toast_buttons(t);
            if buttons.is_empty() {
                return;
            }
            ui.columns(buttons.len(), |cols| {
                for (col, (label, kind, action)) in cols.iter_mut().zip(buttons) {
                    if col.add(Btn::new(label).kind(kind).full_width()).clicked() {
                        clicked.push((t.id, action));
                    }
                }
            });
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
            ("Always", Kind::Standard, ToastAction::Answer(id, A::Always)),
            ("Deny", Kind::Standard, ToastAction::Answer(id, A::Deny)),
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
            ("Not now", Kind::Standard, ToastAction::Answer(id, A::Deny)),
        ],
        ToastKind::PairingRequest(_) => vec![(
            "Compare the code",
            Kind::Primary,
            ToastAction::OpenAddDevice,
        )],
        ToastKind::StreamStarted => vec![
            ("Stop stream", Kind::Danger, ToastAction::StopStream),
            ("Open Gander", Kind::Standard, ToastAction::OpenDevices),
        ],
        ToastKind::DeviceConnected => {
            vec![("Open Gander", Kind::Standard, ToastAction::OpenDevices)]
        }
        ToastKind::Notice => Vec::new(),
    }
}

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

/// The flyout's height for a status (it grows with the connected devices).
pub fn flyout_height(status: &HostStatus) -> f32 {
    let rows = status.connected.len().max(1) as f32;
    300.0 + rows * 50.0
}

/// Width of the tray flyout.
pub const FLYOUT_WIDTH: f32 = 340.0;

/// The tray flyout (mockup 37): status, who is connected, quick actions and the kill switch.
pub fn tray_flyout(ctx: &egui::Context, data: &UiData, pause_minutes: u64) -> FlyoutOut {
    let mut out = FlyoutOut::default();
    let p = pal_ctx(ctx);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.surface_1)
                .stroke(Stroke::new(1.0_f32, p.line))
                .corner_radius(8)
                .inner_margin(Margin::same(14)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                glyphs::lens(ui, 30.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::semi(ui, "Gander", theme::HEADING, p.text_1));
                    ui.label(theme::text(&data.status.host_name, theme::LABEL, p.text_2));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let gear = Btn::new("")
                        .icon(Icon::Gear)
                        .kind(Kind::Ghost)
                        .min_width(30.0)
                        .name("Settings");
                    if ui.add(gear).clicked() {
                        out.open = Some(Page::Settings);
                    }
                });
            });
            ui.add_space(8.0);
            let (dot, text) = status_line(data);
            let text = if dot == Dot::Ok {
                format!("Ready \u{b7} {}", lower_first(&text))
            } else {
                text
            };
            widgets::status(ui, dot, &text, 12.5);
            ui.add_space(8.0);
            ui.label(theme::text("Connected now", theme::LABEL, p.text_2));
            if data.status.connected.is_empty() {
                widgets::card_with(ui, Margin::symmetric(10, 10), |ui| {
                    ui.label(theme::text("No device is connected.", 12.5, p.text_2));
                });
            }
            for d in &data.status.connected {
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
                widgets::card_with(ui, Margin::symmetric(10, 8), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        glyphs::icon(
                            ui,
                            pages::shares::device_icon(&d.name, &model),
                            17.0,
                            p.text_2,
                        );
                        widgets::trailing(
                            ui,
                            true,
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(theme::text(&d.name, 13.5, p.text_1));
                                let what = match stream {
                                    Some(s) => format!("Streaming {}{path}", s.app_name),
                                    None => format!("Browsing{path}"),
                                };
                                let color = if stream.is_some() {
                                    p.live_text
                                } else {
                                    p.text_2
                                };
                                ui.label(theme::text(what, theme::LABEL, color));
                            },
                            |ui| {
                                if stream.is_some()
                                    && ui
                                        .add(
                                            Btn::new("Stop")
                                                .kind(Kind::Ghost)
                                                .height(26.0)
                                                .name("Stop stream"),
                                        )
                                        .clicked()
                                {
                                    out.stop_stream = true;
                                }
                            },
                        );
                    });
                });
            }
            ui.add_space(6.0);
            let paused = data.status.paused_for.is_some();
            let pause_label = if paused {
                "Resume now".to_owned()
            } else {
                format!("Pause {pause_minutes} min")
            };
            ui.columns(3, |cols| {
                if tile_button(&mut cols[0], Icon::Plus, "Add a device").clicked() {
                    out.add_device = true;
                }
                if tile_button(&mut cols[1], Icon::Pause, &pause_label).clicked() {
                    out.toggle_pause = true;
                }
                if tile_button(&mut cols[2], Icon::Window, "Open Gander").clicked() {
                    out.open = Some(Page::Shares);
                }
            });
            ui.add_space(8.0);
            if ui
                .add(
                    Btn::new("Disconnect everyone")
                        .kind(Kind::Danger)
                        .icon(Icon::Power)
                        .height(36.0)
                        .full_width(),
                )
                .clicked()
            {
                out.kill = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(theme::text(
                    "Ends every session and closes pairing",
                    theme::LABEL,
                    p.text_2,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Btn::new("Quit")
                                .kind(Kind::Ghost)
                                .height(24.0)
                                .name("Quit Gander"),
                        )
                        .clicked()
                    {
                        out.quit = true;
                    }
                });
            });
        });
    out
}

fn tile_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if resp.hovered() {
        theme::mix(p.surface_1, p.text_1, 0.05)
    } else {
        p.surface_1
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        6,
        fill,
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    glyphs::paint(
        painter,
        egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 10.0), Vec2::splat(17.0)),
        icon,
        p.text_1,
    );
    painter.text(
        rect.center() + Vec2::new(0.0, 13.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(theme::LABEL),
        p.text_1,
    );
    resp
}

/// Size of the viewing pill's window.
pub const PILL_SIZE: Vec2 = Vec2::new(480.0, 44.0);

/// The always-on-top pill: "Pixel 9 is viewing PowerPoint · 00:41" with Stop. Returns whether
/// Stop was clicked.
pub fn viewing_pill(
    ctx: &egui::Context,
    stream: &StreamSessionView,
    elapsed: Option<Duration>,
) -> bool {
    let p = pal_ctx(ctx);
    let mut stop = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(egui::Color32::TRANSPARENT))
        .show(ctx, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                egui::Frame::new()
                    .fill(p.live)
                    .corner_radius(18)
                    .inner_margin(Margin {
                        left: 14,
                        right: 6,
                        top: 6,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            glyphs::icon(ui, Icon::Preview, 16.0, p.on_live);
                            let mut text = format!(
                                "{} is viewing {}",
                                stream.device_name,
                                stream.viewing(&stream.app_name)
                            );
                            if let Some(e) = elapsed {
                                text.push_str(&format!(" \u{b7} {}", format::countdown(e)));
                            }
                            ui.label(theme::semi(ui, text, 12.5, p.on_live));
                            if ui
                                .add(
                                    Btn::new("Stop")
                                        .kind(Kind::Primary)
                                        .height(24.0)
                                        .name("Stop stream"),
                                )
                                .clicked()
                            {
                                stop = true;
                            }
                        });
                    });
            });
        });
    stop
}
