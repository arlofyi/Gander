// SPDX-License-Identifier: Apache-2.0
//! The Network page (mockup 44, `hNetwork`): what is wrong, then the sockets that are bound and how
//! devices are identified, how each connected device reaches this computer (direct or through a
//! relay), and the connectivity self-check: Windows Firewall Block rules that name Gander and
//! Tailscale Shields Up (pairing spec, "Windows Firewall" and "Shields Up").
//!
//! The problem comes first. Every problem is a card with what is wrong and, under it, what to do;
//! it sits at the top of the page, so "See details" on Home lands on it. What is working follows
//! in plain lists, and the checks that passed are one quiet list at the end. The check only
//! reports. Removing a Block rule needs elevation and is not done from here.

use egui::{Margin, Stroke};
use gander_core::protocol::host::{RelayState, TrustAdapterKind};

use super::Cx;
use crate::ui::format;
use crate::ui::glyphs::{self, Icon};
use crate::ui::theme::{self, pal};
use crate::ui::widgets::{self, Bar, Btn, Desc, Dot, group_card, group_row, group_row_with};

/// Draws the Network page.
pub fn show(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let net = &cx.data.network;
    let running = net.self_check.running;
    widgets::page_header(
        ui,
        "Network",
        "Gander only listens on this computer and on your private network, never on the internet.",
        |ui| {
            if running {
                // The only thing on the page that moves: a teal spinner while the check runs.
                egui::Frame::new()
                    .inner_margin(Margin {
                        top: 6,
                        ..Margin::ZERO
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(theme::body(ui, "Checking\u{2026}").color(pal(ui).text_2));
                        ui.add(egui::Spinner::new().size(16.0).color(pal(ui).accent));
                    });
            } else if ui
                .add(Btn::new("Check again").icon(Icon::Refresh))
                .clicked()
            {
                cx.out.refresh_network = true;
            }
        },
    );
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if let Some(problem) = &cx.data.settings.previews_problem {
                widgets::infobar(
                    ui,
                    Bar::Danger,
                    Icon::Error,
                    "Previews and thumbnails are off",
                    problem,
                );
            }
            if let Some(left) = net.paused_for {
                widgets::infobar(
                    ui,
                    Bar::Warn,
                    Icon::Pause,
                    "Gander is paused",
                    &format!(
                        "No device can reach this computer for another {}. Resume from the tray \
                         or the Gander window.",
                        format::countdown(left)
                    ),
                );
            }
            needs_attention(ui, cx);
            listening(ui, cx);
            connected(ui, cx);
            passed_checks(ui, cx);
        });
}

/// The peers that reach this computer through a relay and not directly.
fn relayed_peers(cx: &Cx<'_>) -> Vec<String> {
    cx.data
        .network
        .peers
        .iter()
        .filter(|p| matches!(p.path, Some(RelayState::PeerRelay | RelayState::Derp)))
        .map(|p| p.device_name.clone())
        .collect()
}

/// Everything that is wrong, first on the page: the failed checks (Shields Up, a firewall rule, no
/// private network) and a relayed device, each with what to do. Nothing when nothing is wrong.
fn needs_attention(ui: &mut egui::Ui, cx: &Cx<'_>) {
    let all = checks(cx);
    let problems: Vec<&Check> = all.iter().filter(|c| c.is_problem()).collect();
    let relayed = relayed_peers(cx);
    if problems.is_empty() && relayed.is_empty() {
        return;
    }
    widgets::section(ui, "Needs attention");
    for c in &problems {
        problem_card(ui, c.bar, &c.title, &c.what, &c.fix);
        ui.add_space(8.0);
    }
    if !relayed.is_empty() {
        let who = match relayed.as_slice() {
            [one] => format!("{one} connects"),
            many => format!("{} devices connect", many.len()),
        };
        problem_card(
            ui,
            Bar::Warn,
            &format!("{who} through a relay"),
            "Browsing and previews work; streaming will be slow and blurry.",
            "A direct path usually appears within a minute. If it never does, a router or \
             firewall is blocking the direct connection.",
        );
    }
}

fn listening(ui: &mut egui::Ui, cx: &Cx<'_>) {
    let p = pal(ui);
    let net = &cx.data.network;
    widgets::section(ui, "Listening on");
    group_card(ui, |ui| {
        if net.bound.is_empty() {
            group_row_with(
                ui,
                true,
                true,
                |ui| {
                    ui.label(theme::body_strong(ui, "Nothing is bound.").color(p.danger));
                },
                |_| {},
            );
        }
        for (n, a) in net.bound.iter().enumerate() {
            group_row_with(
                ui,
                n == 0,
                true,
                |ui| {
                    // Centres the 16 px mono line in the 20 px a title line takes.
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.horizontal(|ui| {
                        ui.label(theme::mono(ui, format::socket(*a)).color(p.text_1));
                    });
                },
                |ui| {
                    let scope =
                        ui.label(theme::label(ui, format::address_scope(a.ip())).color(p.text_3));
                    // The network adapter's own name is a technical detail: one hover away.
                    if let Some(i) = net.interface.as_deref().filter(|_| !a.ip().is_loopback()) {
                        scope.on_hover_text(format!("Network interface: {i}"));
                    }
                },
            );
        }
        // How devices are told apart: one row, in words (the adapter and its interface name used
        // to be two more rows that repeated the Tailscale line above).
        let (who, how) = match net.adapter {
            TrustAdapterKind::Tailscale => {
                ("Tailscale login", "Each device is matched to its owner.")
            }
            TrustAdapterKind::Generic => (
                "Its token only",
                "There is no network login to check, so the token alone proves a device.",
            ),
        };
        group_row(
            ui,
            net.bound.is_empty(),
            "Devices are identified by",
            Desc::Text(how),
            |ui| {
                if net.interface.is_some() {
                    ui.label(theme::body_strong(ui, who).color(p.text_1));
                } else {
                    ui.label(theme::body(ui, "no private network").color(p.text_3));
                }
            },
        );
    });
}

fn connected(ui: &mut egui::Ui, cx: &Cx<'_>) {
    let p = pal(ui);
    let net = &cx.data.network;
    widgets::section(ui, "Connected now");
    group_card(ui, |ui| {
        if net.peers.is_empty() {
            group_row_with(
                ui,
                true,
                true,
                |ui| {
                    ui.label(theme::body(ui, "No device is connected.").color(p.text_2));
                },
                |_| {},
            );
        }
        for (n, peer) in net.peers.iter().enumerate() {
            let (dot, short) = match peer.path {
                Some(RelayState::Direct) => (Dot::Ok, "direct"),
                Some(RelayState::PeerRelay | RelayState::Derp) => (Dot::Warn, "relayed"),
                None => (Dot::Off, "route unknown"),
            };
            group_row_with(
                ui,
                n == 0,
                false,
                |ui| {
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        glyphs::icon(ui, Icon::Phone, 16.0, p.text_2);
                        ui.label(theme::body_strong(ui, &peer.device_name).color(p.text_1));
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // The status dot sits under the icon, its words under the name.
                        ui.add_space(6.0);
                        widgets::status(ui, dot, short, theme::LABEL)
                            .on_hover_text(format::relay_text(peer.path));
                        ui.add_space(12.0);
                        ui.label(theme::mono(ui, peer.address.to_string()).color(p.text_3));
                    });
                },
                |_| {},
            );
        }
    });
}

/// A problem: the tinted card says what is wrong and, under it, what to do.
fn problem_card(ui: &mut egui::Ui, bar: Bar, title: &str, what: &str, fix: &str) {
    let p = pal(ui);
    let (fill, tint, icon) = match bar {
        Bar::Danger => (p.danger_c, p.danger, Icon::Error),
        _ => (p.warning_c, p.warning, Icon::Warn),
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, theme::mix(fill, tint, 0.22)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.vertical(|ui| {
                    // The icon centres on the title's 20 px line.
                    ui.add_space(1.0);
                    glyphs::icon(ui, icon, 18.0, tint);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(theme::body_strong(ui, title).color(p.text_1));
                    if !what.is_empty() {
                        ui.label(theme::body(ui, what).color(p.text_1));
                    }
                    if !fix.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(theme::body_strong(ui, "Fix").color(p.text_1));
                            ui.vertical(|ui| {
                                ui.label(theme::body(ui, fix).color(p.text_1));
                            });
                        });
                    }
                });
            });
        });
}

/// One result of the connectivity check.
struct Check {
    bar: Bar,
    title: String,
    what: String,
    fix: String,
}

impl Check {
    fn new(bar: Bar, title: impl Into<String>, what: impl Into<String>) -> Self {
        Self {
            bar,
            title: title.into(),
            what: what.into(),
            fix: String::new(),
        }
    }

    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = fix.into();
        self
    }

    fn is_problem(&self) -> bool {
        matches!(self.bar, Bar::Danger | Bar::Warn)
    }
}

/// What the connectivity check found, problems first.
fn checks(cx: &Cx<'_>) -> Vec<Check> {
    let net = &cx.data.network;
    let check = &net.self_check;
    let mut out = Vec::new();
    if net.interface.is_none() {
        out.push(
            Check::new(
                Bar::Danger,
                "No private network found",
                "Only this computer can connect.",
            )
            .fix(
                "Start Tailscale (or your VPN). Gander picks the address up within a few seconds.",
            ),
        );
    }
    if !check.done && !check.running {
        out.push(Check::new(
            Bar::Neutral,
            "Not run yet",
            "Click Check again.",
        ));
        return out;
    }
    if !check.done {
        return out;
    }
    // With a device connected right now "no phone can reach this computer" cannot be said.
    let somebody = !cx.data.status.connected.is_empty();
    match check.shields_up {
        Some(true) => out.push(
            Check::new(
                Bar::Danger,
                "Tailscale Shields Up is on",
                if somebody {
                    "Tailscale is set to block incoming connections, so phones may not be able to \
                     reach this computer over your private network."
                } else {
                    "Tailscale is blocking every incoming connection, so no phone can reach this \
                     computer over your private network."
                },
            )
            .fix("Turn on \"Allow incoming connections\" in the Tailscale menu."),
        ),
        Some(false) => out.push(Check::new(
            Bar::Ok,
            "Incoming connections are allowed",
            "Tailscale \"Shields Up\" is off.",
        )),
        None => {}
    }
    for rule in &check.blocking_rules {
        let profiles = if rule.profiles.is_empty() {
            "all profiles".to_owned()
        } else {
            rule.profiles.join(", ")
        };
        let proto = match rule.protocol {
            Some(6) => "TCP",
            Some(17) => "UDP",
            _ => "any protocol",
        };
        out.push(
            Check::new(
                Bar::Danger,
                format!("A Windows Firewall rule blocks Gander: {}", rule.name),
                format!(
                    "Inbound Block rule for {proto} on {profiles}. A Block rule overrides every \
                     Allow rule, so {}.",
                    if somebody {
                        "some devices may be blocked"
                    } else {
                        "devices cannot connect"
                    }
                ),
            )
            .fix("Remove it in Windows Defender Firewall with Advanced Security (Inbound Rules)."),
        );
    }
    // The firewall check reads the Windows Firewall: say nothing about it elsewhere.
    if check.blocking_rules.is_empty() && cfg!(windows) {
        out.push(Check::new(
            Bar::Ok,
            "No Windows Firewall rule blocks Gander",
            "",
        ));
    }
    for e in &check.errors {
        out.push(Check::new(
            Bar::Warn,
            "The check could not finish",
            e.as_str(),
        ));
    }
    if !check.has_problems() && check.errors.is_empty() {
        let detail = match check.shields_up {
            Some(false) => "Nothing on this computer stops your devices from connecting.",
            _ => "Tailscale's incoming-connections setting could not be read.",
        };
        out.push(Check::new(Bar::Ok, "No problems found", detail));
    }
    out
}

/// The checks that passed (and a check that has not run), as one quiet list. The failed ones are
/// at the top of the page.
fn passed_checks(ui: &mut egui::Ui, cx: &Cx<'_>) {
    let p = pal(ui);
    let all = checks(cx);
    let passed: Vec<&Check> = all.iter().filter(|c| !c.is_problem()).collect();
    if passed.is_empty() {
        return;
    }
    widgets::section(ui, "Connectivity check");
    group_card(ui, |ui| {
        for (n, c) in passed.iter().enumerate() {
            let (icon, color) = match c.bar {
                Bar::Ok => (Icon::OkCircle, p.success),
                _ => (Icon::Info, p.text_2),
            };
            group_row_with(
                ui,
                n == 0,
                c.what.is_empty(),
                |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            glyphs::icon(ui, icon, 16.0, color);
                        });
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(theme::body_strong(ui, &c.title).color(p.text_1));
                            if !c.what.is_empty() {
                                ui.label(theme::label(ui, &c.what).color(p.text_2));
                            }
                        });
                    });
                },
                |_| {},
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::ui::controller::{FolderPicker, HostController as _, SelfCheckView};
    use crate::ui::demo::DemoController;
    use crate::ui::model::UiData;
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    fn harness(ctrl: Arc<DemoController>) -> Harness<'static, (Arc<DemoController>, Outbox)> {
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::new_ui_state(
            move |ui, (ctrl, out): &mut (Arc<DemoController>, Outbox)| {
                let data = UiData::fetch(&**ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out,
                };
                show(ui, &mut cx);
            },
            (ctrl, Outbox::default()),
        );
        h.set_size(egui::vec2(800.0, 1000.0));
        h
    }

    /// A firewall rule and Shields Up in the way, with a phone that is connected through a relay
    /// anyway (so all three kinds of problem are on the page).
    fn blocked_with_a_relayed_phone() -> Arc<DemoController> {
        let ctrl = Arc::new(DemoController::sample_blocked());
        let mut status = ctrl.status();
        status
            .connected
            .push(crate::ui::controller::ConnectedDevice {
                id: gander_core::protocol::DeviceId::from(crate::ui::demo::PIXEL),
                name: "Pixel 9".into(),
            });
        ctrl.set_status(status);
        ctrl.edit_network(|n| {
            n.peers = vec![crate::ui::controller::PeerPath {
                device_name: "Pixel 9".into(),
                address: "100.101.102.104".parse().unwrap(),
                path: Some(gander_core::protocol::host::RelayState::Derp),
            }];
        });
        ctrl
    }

    #[test]
    fn a_block_is_not_overstated_while_a_device_is_connected() {
        // Nobody connected: the plain statement.
        let h = {
            let mut h = harness(Arc::new(DemoController::sample_blocked()));
            h.run();
            h
        };
        assert!(h.query_by_label_contains("so no phone can reach").is_some());
        assert!(
            h.query_by_label_contains("so devices cannot connect")
                .is_some()
        );
        // A phone is connected right now: it may be blocked, it is not "no phone can reach".
        let mut h = harness(blocked_with_a_relayed_phone());
        h.run();
        assert!(h.query_by_label_contains("so no phone can reach").is_none());
        assert!(
            h.query_by_label_contains("phones may not be able to reach")
                .is_some()
        );
        assert!(
            h.query_by_label_contains("some devices may be blocked")
                .is_some()
        );
        // Same tone and the same fixes either way.
        assert_eq!(h.query_all_by_label("Fix").count(), 3);
    }

    #[test]
    fn problems_are_called_out_with_what_to_do() {
        let mut h = harness(blocked_with_a_relayed_phone());
        h.run();
        assert!(h.query_by_label("Tailscale Shields Up is on").is_some());
        assert!(
            h.query_by_label("A Windows Firewall rule blocks Gander: gander-host.exe")
                .is_some()
        );
        assert!(
            h.query_by_label_contains("Allow incoming connections")
                .is_some()
        );
        assert!(h.query_by_label("No problems found").is_none());
        // What is wrong comes first, above what is working.
        let top = |label: &str| h.get_by_label(label).rect().top();
        let wrong = top("Tailscale Shields Up is on");
        assert!(wrong < top("Listening on"), "problems above the sockets");
        assert!(wrong < top("Connected now"));
        // Relay information for the connected phone, in plain words.
        assert!(h.query_by_label("relayed").is_some());
        assert!(h.query_by_label_contains("DERP").is_none(), "no jargon");
        // Bound sockets, loopback labelled.
        assert!(h.query_by_label("127.0.0.1:42637").is_some());
        assert!(h.query_by_label("this computer only").is_some());
        assert!(h.query_all_by_label("Tailscale").count() > 0);
    }

    #[test]
    fn a_relayed_device_is_a_problem_card_at_the_top_with_its_name() {
        let mut h = harness(Arc::new(DemoController::sample()));
        h.run();
        h.get_by_label("Needs attention");
        let card = h
            .get_by_label("Pixel 9 connects through a relay")
            .rect()
            .top();
        assert!(card < h.get_by_label("Listening on").rect().top());
    }

    #[test]
    fn the_adapter_and_interface_are_one_row_not_three_lines_of_tailscale() {
        let mut h = harness(Arc::new(DemoController::sample()));
        h.run();
        h.get_by_label("Devices are identified by");
        h.get_by_label("Tailscale login");
        assert!(h.query_by_label("Adapter").is_none());
        assert!(h.query_by_label("Interface").is_none());
    }

    #[test]
    fn a_clean_check_says_so_and_check_again_asks_for_a_refresh() {
        let ctrl = Arc::new(DemoController::empty());
        ctrl.edit_network(|n| {
            n.self_check = SelfCheckView {
                running: false,
                done: true,
                blocking_rules: Vec::new(),
                shields_up: Some(false),
                errors: Vec::new(),
            }
        });
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label("No problems found").is_some());
        assert!(h.query_by_label("No device is connected.").is_some());
        h.get_by_label("Check again").click();
        h.run();
        assert!(h.state().1.refresh_network);
    }

    #[test]
    fn a_running_check_shows_progress_and_no_button() {
        let ctrl = Arc::new(DemoController::empty());
        ctrl.edit_network(|n| {
            n.self_check = SelfCheckView {
                running: true,
                done: false,
                ..SelfCheckView::default()
            }
        });
        let mut h = harness(ctrl);
        h.run_steps(3); // the spinner repaints forever
        assert!(h.query_by_label("Checking\u{2026}").is_some());
        assert!(h.query_by_label("Check again").is_none());
    }

    #[test]
    fn every_problem_carries_its_fix_beside_it() {
        let mut h = harness(blocked_with_a_relayed_phone());
        h.run();
        // Shields Up, the firewall rule and the relayed phone: three problems, three fixes.
        assert_eq!(h.query_all_by_label("Fix").count(), 3);
        assert!(
            h.query_by_label_contains("Turn on \"Allow incoming connections\"")
                .is_some()
        );
    }

    #[test]
    fn the_firewall_line_is_only_for_windows() {
        let ctrl = Arc::new(DemoController::empty());
        ctrl.edit_network(|n| {
            n.self_check = SelfCheckView {
                running: false,
                done: true,
                blocking_rules: Vec::new(),
                shields_up: Some(false),
                errors: Vec::new(),
            }
        });
        let mut h = harness(ctrl);
        h.run();
        assert_eq!(
            h.query_by_label("No Windows Firewall rule blocks Gander")
                .is_some(),
            cfg!(windows)
        );
        assert!(h.query_by_label("No problems found").is_some());
    }

    #[test]
    fn a_paused_listener_is_announced() {
        let ctrl = Arc::new(DemoController::empty());
        ctrl.edit_network(|n| n.paused_for = Some(std::time::Duration::from_secs(425)));
        let mut h = harness(ctrl);
        h.run();
        assert!(h.query_by_label("Gander is paused").is_some());
        assert!(h.query_by_label_contains("another 7:05").is_some());
    }
}
