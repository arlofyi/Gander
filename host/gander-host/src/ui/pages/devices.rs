// SPDX-License-Identifier: Apache-2.0
//! The Devices page (mockup 40, `hDevices`): one card per paired device, live ones first, with
//! what it is doing now, the folders it can use and, in a quieter row, the technical facts
//! (network login, address, model, app version), and Stop stream when it streams. Revoke is not on
//! the card: it is in the device's More menu, and its confirmation names the device. Then the
//! revoked devices, kept 30 days for the activity log (pairing spec, "Host-side visibility and
//! audit").

use egui::{Margin, Stroke};
use gander_core::protocol::DeviceId;
use gander_core::protocol::host::RelayState;

use super::Cx;
use super::shares::device_icon;
use crate::ui::controller::DeviceRow;
use crate::ui::format;
use crate::ui::glyphs::{self, Icon};
use crate::ui::theme::{self, pal};
use crate::ui::widgets::{self, Bar, Btn, Dot, Kind};

/// What the page remembers.
#[derive(Debug, Default)]
pub struct State {
    /// The device whose Revoke button was clicked once; the second click confirms.
    pub confirm_revoke: Option<DeviceId>,
    /// The last error, shown until the next action.
    pub error: Option<String>,
}

/// Draws the Devices page.
pub fn show(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    let mut active: Vec<&DeviceRow> = cx
        .data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_none())
        .collect();
    // Who is here now comes first: a device that streams, then the connected ones, then the rest
    // by name.
    let streaming_name = cx
        .data
        .status
        .stream
        .as_ref()
        .map(|s| s.device_name.as_str());
    active.sort_by_key(|d| {
        let rank = if streaming_name == Some(d.name.as_str()) {
            0
        } else if d.connected {
            1
        } else {
            2
        };
        (rank, d.name.to_lowercase())
    });
    let revoked: Vec<&DeviceRow> = cx
        .data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_some())
        .collect();
    let empty = active.is_empty() && revoked.is_empty();

    // The page's one primary action is in the header, or in the empty state (never both).
    widgets::page_header(
        ui,
        "Devices",
        "Phones and tablets paired with this computer. Revoking a device cuts it off at once.",
        |ui| {
            if !empty {
                add_button(ui, cx);
            }
        },
    );
    if let Some(e) = &st.error {
        widgets::infobar(
            ui,
            Bar::Danger,
            Icon::Error,
            "Could not revoke the device",
            e,
        );
        ui.add_space(8.0);
    }

    if empty {
        widgets::card(ui, |ui| {
            widgets::empty_state(ui, "No devices are paired yet.", |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(400.0);
                    ui.add(
                        egui::Label::new(
                            theme::body(
                                ui,
                                "Pair a phone or tablet by scanning a code with the Gander app. \
                                 You approve it here before it can reach anything.",
                            )
                            .color(pal(ui).text_2),
                        )
                        .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
                ui.add_space(12.0);
                add_button(ui, cx);
            });
        });
        return;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;
            for d in active {
                ui.push_id(d.id.as_str().to_owned(), |ui| device_card(ui, st, cx, d));
            }
            if !revoked.is_empty() {
                ui.spacing_mut().item_spacing.y = 8.0;
                widgets::section(ui, "Revoked devices");
                widgets::card_with(ui, Margin::symmetric(16, 0), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (n, d) in revoked.iter().enumerate() {
                        revoked_row(ui, cx, d, n == 0);
                    }
                });
                widgets::caption(
                    ui,
                    "Kept for 30 days so the activity log can still say who did what.",
                );
            }
        });
}

/// "Add a device", the page's primary action.
fn add_button(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    if ui
        .add(
            Btn::new("Add a device")
                .kind(Kind::Primary)
                .icon(Icon::Plus),
        )
        .clicked()
    {
        cx.out.open_add_device = true;
    }
}

fn device_card(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>, d: &DeviceRow) {
    let p = pal(ui);
    let streaming = cx
        .data
        .status
        .stream
        .as_ref()
        .filter(|s| s.device_name == d.name);
    let peer = cx
        .data
        .network
        .peers
        .iter()
        .find(|pp| pp.device_name == d.name);
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            widgets::tile(ui, device_icon(&d.name, &d.model), 48.0);
            widgets::trailing(
                ui,
                false,
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::heading(ui, &d.name).color(p.text_1));
                    if let Some(s) = streaming {
                        let time = cx
                            .data
                            .stream_elapsed
                            .map(|e| format!(" \u{b7} {}", format::countdown(e)))
                            .unwrap_or_default();
                        widgets::status(
                            ui,
                            Dot::Live,
                            &format!("Streaming {}{time}", s.app_name),
                            theme::LABEL,
                        );
                    } else if d.connected {
                        widgets::status(ui, Dot::Ok, "Connected \u{b7} browsing", theme::LABEL);
                    } else {
                        let seen = d.last_seen_at.map_or_else(
                            || "never connected".to_owned(),
                            |at| {
                                format!(
                                    "last seen {}",
                                    format::ago(cx.data.now, at, cx.data.offset)
                                )
                            },
                        );
                        widgets::status(
                            ui,
                            Dot::Off,
                            &format!("Offline \u{b7} {seen}"),
                            theme::LABEL,
                        );
                    }
                    // Plain facts here; the model code, the app version and the network login
                    // are in the details row under the card's rule.
                    let platform = match d.platform.as_str() {
                        "android" => "Android".to_owned(),
                        other => other.to_owned(),
                    };
                    ui.label(
                        theme::label(
                            ui,
                            format!(
                                "{platform} \u{b7} paired {}",
                                format::date(d.created_at, cx.data.offset)
                            ),
                        )
                        .color(p.text_2),
                    );
                },
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // Right to left: More ends the row, Stop stream sits before it.
                    let more = [widgets::MenuItem {
                        text: "Revoke\u{2026}",
                        name: &format!("Revoke {}", d.name),
                        danger: true,
                    }];
                    if widgets::more_menu(ui, &format!("More actions for {}", d.name), &more)
                        == Some(0)
                    {
                        st.confirm_revoke = Some(d.id.clone());
                    }
                    if streaming.is_some()
                        && ui
                            .add(
                                Btn::new("Stop stream")
                                    .compact()
                                    .name(format!("Stop stream on {}", d.name)),
                            )
                            .clicked()
                    {
                        cx.ctrl.stop_stream();
                    }
                },
            );
        });

        // What it may use and how it reaches this computer, in words; then, quieter, the facts a
        // person debugging would want.
        ui.add_space(4.0);
        let y = ui.cursor().top();
        let r = ui.max_rect();
        ui.painter()
            .hline(r.x_range(), y, Stroke::new(1.0_f32, p.line));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(24.0, 8.0);
            let shares: Vec<&str> = cx
                .data
                .shares
                .iter()
                .filter(|s| s.grants.iter().any(|g| g.device == d.id))
                .map(|s| s.name.as_str())
                .collect();
            let shares = if shares.is_empty() {
                "no shares yet".to_owned()
            } else {
                shares.join(", ")
            };
            fact(ui, Icon::Folder, &shares, p.text_2);
            let route = peer.and_then(|pp| pp.path).map(|r| match r {
                RelayState::Direct => ("direct", p.text_2),
                RelayState::PeerRelay | RelayState::Derp => ("relayed", p.warning),
            });
            if let Some((text, color)) = route {
                fact(ui, Icon::Net, text, color)
                    .on_hover_text(format::relay_text(peer.and_then(|pp| pp.path)));
            }
        });
        details_line(ui, p, d);

        if st.confirm_revoke.as_ref() == Some(&d.id) {
            ui.add_space(4.0);
            widgets::infobar_with(
                ui,
                Bar::Danger,
                Icon::Warn,
                &format!("Revoke {}?", d.name),
                "It is disconnected at once and its token stops working. To use it again it has \
                 to be paired again.",
                |ui| {
                    if ui.add(Btn::new("Cancel")).clicked() {
                        st.confirm_revoke = None;
                    }
                    if ui.add(Btn::new("Yes, revoke").kind(Kind::Danger)).clicked() {
                        match cx.ctrl.revoke_device(&d.id) {
                            Ok(()) => st.error = None,
                            Err(e) => st.error = Some(e.to_string()),
                        }
                        st.confirm_revoke = None;
                    }
                },
            );
        }
    });
}

/// An icon and a line of text, side by side.
fn fact(ui: &mut egui::Ui, icon: Icon, text: &str, color: egui::Color32) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        glyphs::icon(ui, icon, 14.0, color);
        ui.label(theme::label(ui, text).color(color));
    })
    .response
}

/// The full technical record of a device, for the hover over its details line: the Tailscale
/// account and device, the model code, the address, the app version. The line itself carries only
/// what tells two devices apart; whose account it is and what model it is wait here.
pub fn technical_record(d: &DeviceRow) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    match &d.identity {
        Some((login, node)) => {
            out.push(("Tailscale account", login.clone()));
            out.push(("Tailscale device", node.clone()));
        }
        None => out.push(("Tailscale", "not a Tailscale device".to_owned())),
    }
    if !d.model.is_empty() {
        out.push(("Model", d.model.clone()));
    }
    if let Some(addr) = d.last_address {
        out.push(("Last address", addr.to_string()));
    }
    if !d.app_version.is_empty() {
        out.push(("Gander app", d.app_version.clone()));
    }
    out
}

/// The technical facts of a device, in one quiet wrapped line: its Tailscale device name, the
/// address it last came from (mono) and the app version. No login name and no model code: those
/// are in the hover ([`technical_record`]), because they are the first things a person reading
/// the page over a shoulder would see and the last things they need.
fn details_line(ui: &mut egui::Ui, p: &theme::Palette, d: &DeviceRow) {
    let ctx = ui.ctx().clone();
    let plain = egui::TextFormat {
        font_id: egui::FontId::new(theme::CAPTION, theme::medium(&ctx)),
        color: p.text_3,
        ..Default::default()
    };
    let mono = egui::TextFormat {
        font_id: egui::FontId::new(theme::CAPTION, egui::FontFamily::Monospace),
        color: p.text_3,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    let part = |job: &mut egui::text::LayoutJob, text: &str, format: &egui::TextFormat| {
        if !job.is_empty() {
            job.append("  \u{b7}  ", 0.0, plain.clone());
        }
        job.append(text, 0.0, format.clone());
    };
    match &d.identity {
        Some((_, node)) => part(&mut job, &format!("Tailscale: {node}"), &plain),
        None => part(&mut job, "Not a Tailscale device", &plain),
    }
    if let Some(addr) = d.last_address {
        part(&mut job, &addr.to_string(), &mono);
    }
    if !d.app_version.is_empty() {
        part(&mut job, &format!("Gander {}", d.app_version), &plain);
    }
    ui.add_space(2.0);
    ui.add(egui::Label::new(job).wrap()).on_hover_ui(|ui| {
        for (name, value) in technical_record(d) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(theme::label(ui, name).color(p.text_3));
                ui.label(theme::mono_at(value, theme::CAPTION, p.text_1));
            });
        }
    });
}

/// A revoked device: muted icon, name and when it was revoked, 48 high.
fn revoked_row(ui: &mut egui::Ui, cx: &Cx<'_>, d: &DeviceRow, first: bool) {
    let p = pal(ui);
    let mut desc = String::new();
    if let Some(at) = d.revoked_at {
        desc.push_str(&format!(
            "Revoked {}",
            format::ago(cx.data.now, at, cx.data.offset)
        ));
    }
    if let Some(at) = d.last_seen_at {
        desc.push_str(&format!(
            " \u{b7} last seen {}",
            format::ago(cx.data.now, at, cx.data.offset)
        ));
    }
    if !first {
        let r = ui.available_rect_before_wrap();
        ui.painter()
            .hline(r.x_range(), r.top(), Stroke::new(1.0_f32, p.line));
    }
    egui::Frame::new()
        .inner_margin(Margin::symmetric(0, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                glyphs::icon(ui, device_icon(&d.name, &d.model), 20.0, p.text_3);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::body_strong(ui, &d.name).color(p.text_2));
                    ui.label(theme::label(ui, desc).color(p.text_3));
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::ui::controller::{HostController as _, StreamSessionView};
    use crate::ui::demo::{Call, DemoController, TABLET};
    use crate::ui::model::UiData;
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    struct Fixture {
        ctrl: Arc<DemoController>,
        st: State,
        out: Outbox,
    }

    fn harness(ctrl: Arc<DemoController>) -> Harness<'static, Fixture> {
        let mut h = Harness::new_ui_state(
            |ui, f: &mut Fixture| {
                let data = UiData::fetch(&*f.ctrl);
                let picker: Arc<dyn crate::ui::controller::FolderPicker> =
                    Arc::new(ScriptedPicker::new(Vec::new()));
                let mut cx = Cx {
                    data: &data,
                    ctrl: &*f.ctrl,
                    picker: &picker,
                    out: &mut f.out,
                };
                show(ui, &mut f.st, &mut cx);
            },
            Fixture {
                ctrl,
                st: State::default(),
                out: Outbox::default(),
            },
        );
        h.set_size(egui::vec2(1000.0, 900.0));
        h
    }

    /// Opens the More menu of `device` (Revoke is in it, not on the card).
    fn open_more(h: &mut Harness<'_, Fixture>, device: &str) {
        h.get_by_label(&format!("More actions for {device}"))
            .click();
        h.run();
    }

    #[test]
    fn lists_active_and_revoked_devices_without_a_revoke_button_on_revoked_ones() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label("Pixel 9").is_some());
        assert!(h.query_by_label("Galaxy Tab S9").is_some());
        assert!(h.query_by_label("Old Galaxy").is_some());
        assert!(h.query_by_label("Connected \u{b7} browsing").is_some());
        // The details line names the Tailscale device, not the account behind it.
        assert!(h.query_by_label_contains("Tailscale: pixel-9").is_some());
        // Revoke is not on the cards: each live device has a More menu, and it holds Revoke.
        assert!(h.query_by_label("Revoke Pixel 9").is_none());
        assert!(h.query_by_label("More actions for Pixel 9").is_some());
        assert!(h.query_by_label("More actions for Galaxy Tab S9").is_some());
        assert!(h.query_by_label("More actions for Old Galaxy").is_none());
        open_more(&mut h, "Pixel 9");
        assert!(h.query_by_label("Revoke Pixel 9").is_some());
        assert!(h.query_by_label("Revoke Old Galaxy").is_none());
        assert!(
            h.query_by_label("Revoke Galaxy Tab S9").is_none(),
            "one menu at a time"
        );
    }

    #[test]
    fn a_connected_device_is_listed_before_an_offline_one() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl);
        h.run();
        // Alphabetically the tablet is first; it is offline, so the connected phone leads.
        let top = |label: &str| h.get_by_label(label).rect().top();
        assert!(top("Pixel 9") < top("Galaxy Tab S9"));
    }

    #[test]
    fn the_technical_facts_are_one_quiet_line_and_not_the_headline() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl);
        h.run();
        // The headline facts are the platform and the paired date, with the month spelled out.
        assert_eq!(
            h.query_all_by_label_contains("Android \u{b7} paired ")
                .count(),
            2
        );
        assert!(
            h.query_by_label_contains("Android \u{b7} SM-X710")
                .is_none()
        );
        assert!(h.query_by_label_contains("DERP").is_none());
        assert!(
            h.query_by_label_contains("2026-1").is_none(),
            "no ISO dates"
        );
        // The app version is in the details line; the login name and the model code are not on
        // the page at all (they are in the hover record).
        assert!(h.query_all_by_label_contains("Gander 0.1.0").count() >= 1);
        assert!(h.query_by_label_contains("SM-X710").is_none());
        assert!(h.query_by_label_contains("@").is_none());
        let ctrl = DemoController::sample();
        let tablet = ctrl
            .devices()
            .into_iter()
            .find(|d| d.id == DeviceId::from(TABLET))
            .unwrap();
        let record = technical_record(&tablet);
        let get = |k: &str| {
            record
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("Tailscale account"), Some("alice@example.com"));
        assert_eq!(get("Model"), Some("SM-X710"));
        assert_eq!(get("Last address"), Some("100.101.102.105"));
    }

    #[test]
    fn a_streaming_device_says_so_and_can_be_stopped() {
        let ctrl = Arc::new(DemoController::sample());
        ctrl.set_stream(Some(StreamSessionView {
            device_name: "Pixel 9".into(),
            file_name: "Deck.pptx".into(),
            app_name: "PowerPoint".into(),
            audio: false,
        }));
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label_contains("Streaming PowerPoint").is_some());
        assert!(h.query_by_label("Stop stream on Pixel 9").is_some());
    }

    #[test]
    fn revoke_needs_a_second_click_and_calls_the_controller_once() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(Arc::clone(&ctrl));
        h.run();
        open_more(&mut h, "Galaxy Tab S9");
        h.get_by_label("Revoke Galaxy Tab S9").click();
        h.run();
        assert!(ctrl.calls().is_empty(), "one click only asks");
        assert!(h.query_by_label("Yes, revoke").is_some());
        h.get_by_label("Cancel").click();
        h.run();
        h.step();
        assert!(ctrl.calls().is_empty());

        open_more(&mut h, "Galaxy Tab S9");
        h.get_by_label("Revoke Galaxy Tab S9").click();
        h.run();
        h.get_by_label("Yes, revoke").click();
        h.run();
        assert_eq!(ctrl.calls().len(), 1);
        assert_eq!(ctrl.calls()[0], Call::Revoke(DeviceId::from(TABLET)));
        let revoked = ctrl
            .devices()
            .into_iter()
            .filter(|d| d.revoked_at.is_some())
            .count();
        assert_eq!(revoked, 2);
    }

    #[test]
    fn the_confirmation_names_the_device_and_revoked_ones_are_kept_apart() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label("Revoked devices").is_some());
        // A revoked device is a name and when, not a network address.
        assert!(h.query_by_label_contains("Revoked 2 days ago").is_some());
        assert!(h.query_by_label_contains("from 100.").is_none());
        open_more(&mut h, "Pixel 9");
        h.get_by_label("Revoke Pixel 9").click();
        h.run();
        assert!(h.query_by_label("Revoke Pixel 9?").is_some());
    }

    #[test]
    fn an_empty_page_has_exactly_one_add_a_device_button() {
        let mut h = harness(Arc::new(DemoController::empty()));
        h.run();
        assert_eq!(h.query_all_by_label("Add a device").count(), 1);
    }

    #[test]
    fn add_a_device_asks_the_application_to_open_the_window() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label("No devices are paired yet.").is_some());
        h.get_by_label("Add a device").click();
        h.run();
        assert!(h.state().out.open_add_device);
    }
}
