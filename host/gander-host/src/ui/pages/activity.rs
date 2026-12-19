// SPDX-License-Identifier: Apache-2.0
//! The Activity page (mockup 43, `hActivity`): the tail of the audit log (security.md principle
//! 8: "Viewable in the tray UI"). The audit log never holds tokens or file contents, so everything
//! in it can be shown.
//!
//! Each event reads as the same sentence Home uses ("Pixel 9 downloaded Quarterly review.pptx",
//! "from Documents") with its time as `14:29` and a heading per day. The technical record of an
//! event (its kind, the address it came from, every field, the seconds) is one hover away, not
//! on the page.

use egui::{Align, Layout, Margin, Sense, Stroke, Vec2};
use gander_core::protocol::DeviceId;

use super::Cx;
use super::home::event_row;
use crate::audit::{AuditEvent, Outcome};
use crate::ui::controller::DeviceRow;
use crate::ui::format;
use crate::ui::theme::{self, pal};
use crate::ui::widgets::{self, Btn};

/// What the window remembers.
#[derive(Debug, Default)]
pub struct State {
    /// Free-text filter over event, device, address and details.
    pub filter: String,
    /// Hide events whose outcome is plain `ok`.
    pub only_problems: bool,
}

/// Whether `event` passes the window's filters. `device_name` resolves a device id.
pub fn matches(
    event: &AuditEvent,
    filter: &str,
    only_problems: bool,
    device_name: &dyn Fn(&DeviceId) -> Option<String>,
) -> bool {
    if only_problems && event.outcome == Outcome::Ok {
        return false;
    }
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let mut hay = format::event_label(&event.event).to_lowercase();
    hay.push(' ');
    hay.push_str(&event.event.to_lowercase());
    if let Some(id) = &event.device_id {
        hay.push(' ');
        hay.push_str(
            &device_name(id)
                .unwrap_or_else(|| id.to_string())
                .to_lowercase(),
        );
    }
    if let Some(a) = event.source_addr {
        hay.push(' ');
        hay.push_str(&a.to_string());
    }
    hay.push(' ');
    hay.push_str(&format::detail_summary(&event.detail).to_lowercase());
    hay.contains(&needle)
}

/// The technical record of an event, for its hover: what Home and this page leave out of the
/// sentence. `(name, value)` pairs, in the order a person would look for them.
pub fn technical_details(
    e: &AuditEvent,
    devices: &[DeviceRow],
    offset: time::UtcOffset,
) -> Vec<(String, String)> {
    let mut out = vec![
        ("When".to_owned(), format::date_time(e.ts, offset)),
        ("Event".to_owned(), e.event.clone()),
    ];
    if let Some(id) = &e.device_id {
        let name = devices
            .iter()
            .find(|d| &d.id == id)
            .map_or_else(|| "unknown".to_owned(), |d| d.name.clone());
        out.push(("Device".to_owned(), format!("{name} ({id})")));
    }
    if let Some(a) = e.source_addr {
        out.push(("From".to_owned(), a.to_string()));
    }
    for (key, value) in &e.detail {
        let text = match value {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Null => continue,
            other => other.to_string(),
        };
        out.push((key.clone(), text));
    }
    out
}

/// Draws the Activity page.
pub fn show(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    let p = pal(ui);
    widgets::page_header(
        ui,
        "Activity",
        "Who did what on this computer, newest first. Times are in your time zone.",
        |_| {},
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut sel = usize::from(st.only_problems);
        if widgets::segmented(ui, &mut sel, &["All events", "Only problems"]) {
            st.only_problems = sel == 1;
        }
        ui.add(
            widgets::field(&mut st.filter)
                .hint_text("Filter by device, file or event")
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(8.0);

    let name_of = |id: &DeviceId| {
        cx.data
            .devices
            .iter()
            .find(|d| &d.id == id)
            .map(|d| d.name.clone())
    };
    let rows: Vec<&AuditEvent> = cx
        .data
        .activity
        .iter()
        .rev()
        .filter(|e| matches(e, &st.filter, st.only_problems, &name_of))
        .collect();
    let footer = format!(
        "Showing {} of the last {} events. Paths appear only here, on this computer. Tokens, \
         codes and file contents are never logged.",
        rows.len(),
        cx.data.activity.len()
    );

    if rows.is_empty() {
        let nothing_yet = cx.data.activity.is_empty();
        widgets::card(ui, |ui| {
            widgets::empty_state(
                ui,
                if nothing_yet {
                    "Nothing has happened yet."
                } else {
                    "No events match."
                },
                |ui| {
                    if !nothing_yet && ui.add(Btn::new("Clear the filter")).clicked() {
                        st.filter.clear();
                        st.only_problems = false;
                    }
                },
            );
        });
        ui.add_space(8.0);
        widgets::caption(ui, &footer);
        return;
    }

    let footer_h = 32.0;
    let offset = cx.data.offset;
    let today = cx.data.now.to_offset(offset).date();
    let day_of = |e: &AuditEvent| e.ts.to_offset(offset).date();
    // A little air above and below the rows keeps a tinted first or last row off the card's
    // rounded corners.
    widgets::card_with(ui, Margin::symmetric(0, 6), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - footer_h).max(120.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut day = None;
                for (n, e) in rows.iter().enumerate() {
                    let this_day = day_of(e);
                    if day != Some(this_day) {
                        day_row(ui, &format::day_heading(this_day, today), day.is_some());
                        day = Some(this_day);
                    }
                    let tint = match e.outcome {
                        Outcome::Error | Outcome::Refused => Some(p.danger_c.gamma_multiply(0.55)),
                        Outcome::Warning => Some(p.warning_c.gamma_multiply(0.55)),
                        Outcome::Ok => None,
                    };
                    // A hairline between the rows of a day; the heading separates days.
                    let rule = rows.get(n + 1).is_some_and(|next| day_of(next) == this_day);
                    ui.push_id(n, |ui| {
                        event_row(ui, p, cx.data, e, rule, tint).on_hover_ui(|ui| {
                            ui.set_max_width(360.0);
                            for (name, value) in technical_details(e, &cx.data.devices, offset) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(theme::label(ui, name).color(p.text_3));
                                    ui.label(theme::mono_at(value, theme::CAPTION, p.text_1));
                                });
                            }
                        });
                    });
                }
            });
    });
    ui.add_space(8.0);
    widgets::caption(ui, &footer);
}

/// A day's heading inside the list: its name in Label type over a hairline (none for the first).
fn day_row(ui: &mut egui::Ui, text: &str, rule_above: bool) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
    if rule_above {
        ui.painter().hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0_f32, p.line),
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(16.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.label(theme::semi(&child, text, theme::LABEL, p.text_2));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::audit::kind;
    use crate::ui::controller::FolderPicker;
    use crate::ui::demo::{DemoController, PIXEL};
    use crate::ui::model::UiData;
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    fn no_names(_: &DeviceId) -> Option<String> {
        None
    }

    #[test]
    fn filters_by_text_device_name_and_outcome() {
        let pixel = DeviceId::from(PIXEL);
        let ok = AuditEvent::new(kind::ACCESS)
            .device(&pixel)
            .detail("path", "/Quarterly review.pptx");
        let refused = AuditEvent::new(kind::AUTH_REFUSED).outcome(Outcome::Refused);
        let by_name = |id: &DeviceId| (id == &pixel).then(|| "Pixel 9".to_owned());

        assert!(matches(&ok, "", false, &no_names));
        assert!(matches(&ok, "quarterly", false, &no_names), "detail text");
        assert!(matches(&ok, "pixel 9", false, &by_name), "device name");
        assert!(!matches(&ok, "pixel 9", false, &no_names), "unknown name");
        assert!(matches(&ok, "file access", false, &no_names), "event label");
        assert!(
            matches(&ok, "ACCESS", false, &no_names),
            "case-insensitive kind"
        );
        assert!(!matches(&ok, "nothing like this", false, &no_names));
        assert!(
            !matches(&ok, "", true, &no_names),
            "ok hidden by only-problems"
        );
        assert!(matches(&refused, "", true, &no_names));
    }

    #[test]
    fn the_window_lists_events_newest_first_with_device_names() {
        let ctrl = Arc::new(DemoController::sample_at(crate::ui::shot::fixed_now()));
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::new_ui_state(
            |ui, (ctrl, st, out): &mut (Arc<DemoController>, State, Outbox)| {
                let mut data = UiData::fetch(&**ctrl);
                // The clock and the zone of the screenshots, so the day and the times are known.
                data.now = crate::ui::shot::fixed_now();
                data.offset = time::UtcOffset::UTC;
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out,
                };
                show(ui, st, &mut cx);
            },
            (ctrl, State::default(), Outbox::default()),
        );
        h.set_size(egui::vec2(1000.0, 700.0));
        h.run();
        // The same sentences Home uses, with the device named, not "Device approved" and a
        // `key value` dump.
        assert!(h.query_by_label_contains("Pixel 9 was paired").is_some());
        assert!(h.query_by_label_contains("Kill switch").is_none());
        assert!(h.query_by_label_contains("A request was refused").is_some());
        assert!(
            h.query_by_label_contains("Pixel 9 downloaded Quarterly review.pptx")
                .is_some(),
            "device id resolved to its name"
        );
        assert!(
            h.query_by_label_contains("Showing 6 of the last 6 events.")
                .is_some()
        );
        // Times as 14:29, under a heading for the day; no raw details on the page.
        assert!(h.query_by_label("14:29").is_some());
        assert!(h.query_by_label("Today").is_some());
        for raw in ["action fetch", "path /", "flow qr", "generation 1"] {
            assert!(
                h.query_by_label_contains(raw).is_none(),
                "{raw} on the page"
            );
        }

        h.state_mut().1.only_problems = true;
        h.run();
        assert!(h.query_by_label_contains("Pixel 9 was paired").is_none());
        assert!(h.query_by_label_contains("A request was refused").is_some());
        assert!(
            h.query_by_label_contains("Showing 2 of the last 6 events.")
                .is_some()
        );
    }

    #[test]
    fn the_technical_record_is_kept_for_the_hover() {
        let ctrl = DemoController::sample_at(crate::ui::shot::fixed_now());
        let data = UiData::fetch(&ctrl);
        let node = data
            .activity
            .iter()
            .find(|e| e.event == "identity.node_changed")
            .unwrap();
        let details = technical_details(node, &data.devices, time::UtcOffset::UTC);
        let get = |k: &str| {
            details
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("Event"), Some("identity.node_changed"));
        assert_eq!(get("node"), Some("tab-s9-2"));
        assert!(get("Device").is_some_and(|d| d.starts_with("Galaxy Tab S9")));
        assert!(get("When") == Some("2 Nov 2026, 14:29"), "{details:?}");
    }

    #[test]
    fn a_filter_with_no_matches_offers_to_clear_itself() {
        let ctrl = Arc::new(DemoController::sample());
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::new_ui_state(
            |ui, (ctrl, st, out): &mut (Arc<DemoController>, State, Outbox)| {
                let data = UiData::fetch(&**ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out,
                };
                show(ui, st, &mut cx);
            },
            (ctrl, State::default(), Outbox::default()),
        );
        h.set_size(egui::vec2(1000.0, 700.0));
        h.state_mut().1.filter = "zzzz".into();
        h.run();
        assert!(h.query_by_label("No events match.").is_some());
        h.get_by_label("Clear the filter").click();
        h.run();
        assert!(h.state().1.filter.is_empty());
        assert!(h.query_by_label_contains("Pixel 9 was paired").is_some());
    }

    #[test]
    fn an_empty_log_says_so() {
        let ctrl = Arc::new(DemoController::empty());
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::new_ui_state(
            |ui, (ctrl, st, out): &mut (Arc<DemoController>, State, Outbox)| {
                let data = UiData::fetch(&**ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out,
                };
                show(ui, st, &mut cx);
            },
            (ctrl, State::default(), Outbox::default()),
        );
        h.run();
        assert!(h.query_by_label("Nothing has happened yet.").is_some());
    }
}
