// SPDX-License-Identifier: Apache-2.0
//! Updates (ADR-0010): the row on Home and the "Updates" section of Settings.
//!
//! - The Home row (slim and quiet, at the bottom of the page) asks once whether Gander may check GitHub ("Turn on" / "Not now"); later it
//!   announces a found version with its notes and Install / Later, and shows the install's
//!   progress (downloading, waiting for a stream or transfer to end, restarting).
//! - Settings has the switch, Check now and the last check's result. Only a failed Check now is
//!   shown as an error; an automatic check that failed is reported as plain text.
//! - A development build says "Updates are managed by your build" and offers nothing.

use super::Cx;
use crate::ui::format;
use crate::ui::glyphs::{self, Icon};
use crate::ui::theme::{self, pal};
use crate::ui::widgets::{self, Bar, Btn, Kind};
use crate::update::{CheckOutcome, InstallPhase, UpdateView};

/// The consent question.
pub const CONSENT_TITLE: &str = "Check GitHub for Gander updates once a day?";

/// Under it.
pub const CONSENT_BODY: &str = "Nothing is installed without asking. Gander only asks GitHub \
    for the latest release; it sends no identifier.";

/// What a development build says.
pub const MANAGED_BY_BUILD: &str = "Updates are managed by your build.";

/// Longest notes shown in the banner (characters); Settings shows them all.
const BANNER_NOTES: usize = 160;

/// The install's progress, or `None` when idle.
pub fn phase_text(phase: &InstallPhase) -> Option<String> {
    match phase {
        InstallPhase::Idle => None,
        InstallPhase::Downloading { done, total } => Some(format!(
            "Downloading {} of {}...",
            format::bytes(*done),
            format::bytes(*total)
        )),
        InstallPhase::Waiting => Some(
            "Downloaded and checked. Gander installs it when the current stream or file \
             transfer ends."
                .to_owned(),
        ),
        InstallPhase::Installing => Some("Installing...".to_owned()),
        InstallPhase::Restarting => Some("Restarting Gander into the new version...".to_owned()),
        InstallPhase::Failed(e) => Some(format!("The update was not installed: {e}")),
    }
}

/// "Checked 14:07: up to date."
pub fn last_check_text(v: &UpdateView, offset: time::UtcOffset) -> String {
    if v.checking {
        return "Checking...".to_owned();
    }
    match &v.last_check {
        None => "Not checked yet.".to_owned(),
        Some((at, outcome)) => {
            let when = format::date_time(*at, offset);
            match outcome {
                CheckOutcome::UpToDate => format!("Last checked {when}: Gander is up to date."),
                CheckOutcome::Available { version } => {
                    format!("Last checked {when}: Gander {version} is available.")
                }
                CheckOutcome::Failed { .. } => {
                    format!("Last checked {when}: GitHub could not be reached.")
                }
            }
        }
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(max).collect();
        s.push_str("...");
        s
    }
}

/// Whether the update row on Home must be seen at once: an install that failed. Everything else
/// about updates is a question or an offer, and waits at the bottom of the page.
pub fn needs_action(cx: &Cx<'_>) -> bool {
    let v = &cx.data.updates;
    v.announced().is_some() && matches!(v.phase, InstallPhase::Failed(_))
}

/// A slim, quiet row: no card, a hairline above it, a small icon in the tone colour, a medium
/// title with its explanation in `text_3` under it, and compact buttons on the right. An offer to
/// update is not a problem, so it does not get the weight of an infobar.
fn slim_row(
    ui: &mut egui::Ui,
    tone: Bar,
    icon: Icon,
    title: &str,
    body: &str,
    buttons: impl FnOnce(&mut egui::Ui),
) {
    let p = pal(ui);
    let tint = match tone {
        Bar::Ok => p.success,
        Bar::Danger => p.danger,
        _ => p.text_3,
    };
    let rule_y = ui.cursor().top() + 4.0;
    ui.painter().hline(
        ui.max_rect().x_range(),
        rule_y,
        egui::Stroke::new(1.0_f32, p.line),
    );
    ui.add_space(14.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.add_space(2.0);
        glyphs::icon(ui, icon, 16.0, tint);
        widgets::trailing(
            ui,
            true,
            |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(theme::body_strong(ui, title).color(p.text_1));
                if !body.is_empty() {
                    ui.label(theme::label(ui, body).color(p.text_3));
                }
            },
            buttons,
        );
    });
}

/// The update row on Home. It is slim and sits at the bottom of the page, below the overview
/// (an offer is not urgent); only a failed install ([`needs_action`]) is placed higher, by the
/// page. Draws nothing, and returns `false`, when there is nothing to say.
pub fn home_row(ui: &mut egui::Ui, cx: &mut Cx<'_>) -> bool {
    let v = &cx.data.updates;
    if v.wants_consent() {
        slim_row(
            ui,
            Bar::Neutral,
            Icon::Refresh,
            CONSENT_TITLE,
            CONSENT_BODY,
            |ui| {
                // Home already has its one primary action (Add a device): these are quiet.
                if ui
                    .add(Btn::new("Turn on").kind(Kind::Tonal).compact())
                    .clicked()
                {
                    let _ = cx.ctrl.set_update_checks(true);
                }
                if ui
                    .add(Btn::new("Not now").kind(Kind::Ghost).compact())
                    .clicked()
                {
                    let _ = cx.ctrl.set_update_checks(false);
                }
            },
        );
        return true;
    }
    let Some(a) = v.announced() else {
        return false;
    };
    let title = format!("Update available: Gander {}", a.version);
    let mut body = cut(&a.notes, BANNER_NOTES);
    let phase = phase_text(&v.phase);
    if let Some(p) = &phase {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(p);
    }
    if v.managed_by_build {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(MANAGED_BY_BUILD);
    }
    let (tone, icon) = if matches!(v.phase, InstallPhase::Failed(_)) {
        (Bar::Danger, Icon::Error)
    } else {
        (Bar::Ok, Icon::Refresh)
    };
    let can_act =
        !v.managed_by_build && matches!(v.phase, InstallPhase::Idle | InstallPhase::Failed(_));
    slim_row(ui, tone, icon, &title, &body, |ui| {
        if can_act {
            if ui
                .add(Btn::new("Install").kind(Kind::Tonal).compact())
                .clicked()
            {
                cx.ctrl.install_update();
            }
            if ui
                .add(Btn::new("Later").kind(Kind::Ghost).compact())
                .clicked()
            {
                cx.ctrl.dismiss_update();
            }
        }
    });
    true
}

/// The "Updates" section of Settings: one card with the switch and the version, and under it
/// what the last check found.
pub fn section(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let v = cx.data.updates.clone();
    if !v.supported {
        return;
    }
    widgets::section(ui, "Updates");
    if v.managed_by_build {
        widgets::group_card(ui, |ui| {
            widgets::setting_line(
                ui,
                true,
                Some(Icon::Refresh),
                "Check for updates",
                &format!("Gander {}. {MANAGED_BY_BUILD}", v.running),
                |_| {},
            );
        });
        return;
    }
    let desc = format!(
        "Once a day, Gander asks GitHub for the latest release. Nothing is installed without \
         asking. {}",
        last_check_text(&v, cx.data.offset)
    );
    widgets::group_card(ui, |ui| {
        widgets::setting_line(
            ui,
            true,
            Some(Icon::Refresh),
            "Check for updates",
            &desc,
            |ui| {
                let mut on = v.consent == Some(true);
                if widgets::toggle(ui, &mut on, "Check for updates").changed() {
                    let _ = cx.ctrl.set_update_checks(on);
                }
            },
        );
        widgets::setting_line(
            ui,
            false,
            Some(Icon::Info),
            "Version",
            &format!("This computer runs Gander {}.", v.running),
            |ui| {
                if ui.add_enabled(!v.checking, Btn::new("Check now")).clicked() {
                    cx.ctrl.check_updates_now();
                }
            },
        );
    });
    if let Some(e) = &v.manual_error {
        ui.add_space(8.0);
        widgets::infobar(ui, Bar::Danger, Icon::Error, "The check failed", e);
    }
    if let Some(a) = &v.available {
        ui.add_space(8.0);
        let mut body = a.notes.clone();
        if let Some(p) = phase_text(&v.phase) {
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&p);
        }
        let can = matches!(v.phase, InstallPhase::Idle | InstallPhase::Failed(_));
        widgets::infobar_with(
            ui,
            Bar::Ok,
            Icon::Refresh,
            &format!("Gander {} is available", a.version),
            &body,
            |ui| {
                if can && ui.add(Btn::new("Install").kind(Kind::Primary)).clicked() {
                    cx.ctrl.install_update();
                }
            },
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
    use crate::ui::model::UiData;
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;
    use crate::update::AvailableView;

    type Fx = (Arc<DemoController>, Outbox);

    fn harness(ctrl: Arc<DemoController>, settings: bool) -> Harness<'static, Fx> {
        let picker: Arc<dyn FolderPicker> = Arc::new(ScriptedPicker::new(Vec::new()));
        let mut h = Harness::new_ui_state(
            move |ui, (ctrl, out): &mut Fx| {
                let data = UiData::fetch(&**ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &**ctrl,
                    picker: &picker,
                    out,
                };
                if settings {
                    section(ui, &mut cx);
                } else {
                    let _ = home_row(ui, &mut cx);
                }
            },
            (ctrl, Outbox::default()),
        );
        h.set_size(egui::vec2(700.0, 500.0));
        h
    }

    fn with_update(ctrl: &DemoController, consent: Option<bool>) {
        ctrl.set_updates(UpdateView {
            supported: true,
            consent,
            available: Some(AvailableView {
                version: "0.3.0".into(),
                notes: "Search is faster.".into(),
            }),
            ..UpdateView::unsupported()
        });
    }

    #[test]
    fn the_consent_prompt_shows_once_and_saves_the_answer() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(Arc::clone(&ctrl), false);
        h.run();
        assert!(h.query_by_label(CONSENT_TITLE).is_some());
        h.get_by_label("Turn on").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::SetUpdateChecks(true)]);
        assert!(h.query_by_label(CONSENT_TITLE).is_none(), "asked once");
    }

    #[test]
    fn not_now_turns_checks_off() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(Arc::clone(&ctrl), false);
        h.run();
        h.get_by_label("Not now").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::SetUpdateChecks(false)]);
        assert!(h.query_by_label(CONSENT_TITLE).is_none());
    }

    #[test]
    fn a_found_update_offers_install_and_later() {
        let ctrl = Arc::new(DemoController::empty());
        with_update(&ctrl, Some(true));
        let mut h = harness(Arc::clone(&ctrl), false);
        h.run();
        assert!(h.query_by_label("Update available: Gander 0.3.0").is_some());
        assert!(h.query_by_label_contains("Search is faster.").is_some());
        h.get_by_label("Install").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::InstallUpdate]);
        // Downloading: no buttons, progress instead.
        assert!(h.query_by_label("Install").is_none());
        assert!(h.query_by_label_contains("Downloading").is_some());
    }

    #[test]
    fn later_hides_the_banner() {
        let ctrl = Arc::new(DemoController::empty());
        with_update(&ctrl, Some(true));
        let mut h = harness(Arc::clone(&ctrl), false);
        h.run();
        h.get_by_label("Later").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::DismissUpdate]);
        assert!(h.query_by_label("Update available: Gander 0.3.0").is_none());
    }

    #[test]
    fn a_dev_build_never_offers_install() {
        let ctrl = Arc::new(DemoController::empty());
        with_update(&ctrl, None);
        let mut v = ctrl.updates();
        v.managed_by_build = true;
        ctrl.set_updates(v);
        let mut h = harness(Arc::clone(&ctrl), false);
        h.run();
        assert!(h.query_by_label(CONSENT_TITLE).is_none());
        assert!(h.query_by_label("Install").is_none());
        let mut s = harness(Arc::clone(&ctrl), true);
        s.run();
        assert!(s.query_by_label_contains(MANAGED_BY_BUILD).is_some());
        assert!(s.query_by_label("Check now").is_none());
    }

    #[test]
    fn settings_has_the_switch_check_now_and_the_last_result() {
        let ctrl = Arc::new(DemoController::empty());
        let mut v = ctrl.updates();
        v.consent = Some(true);
        v.last_check = Some((
            time::OffsetDateTime::UNIX_EPOCH,
            CheckOutcome::Failed {
                message: "offline".into(),
            },
        ));
        ctrl.set_updates(v);
        let mut h = harness(Arc::clone(&ctrl), true);
        h.run();
        assert!(h.query_by_label("Updates").is_some());
        // An automatic failure is plain text, not an error bar.
        assert!(
            h.query_by_label_contains("GitHub could not be reached")
                .is_some()
        );
        assert!(h.query_by_label("The check failed").is_none());
        h.get_by_label("Check now").click();
        h.run();
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Check for updates")
            .click();
        h.run();
        assert_eq!(
            ctrl.calls(),
            vec![Call::CheckUpdates, Call::SetUpdateChecks(false)]
        );
    }

    #[test]
    fn a_failed_check_now_is_shown_as_an_error() {
        let ctrl = Arc::new(DemoController::empty());
        let mut v = ctrl.updates();
        v.consent = Some(true);
        v.manual_error = Some("could not reach GitHub: timed out".into());
        ctrl.set_updates(v);
        let mut h = harness(Arc::clone(&ctrl), true);
        h.run();
        assert!(h.query_by_label("The check failed").is_some());
    }

    #[test]
    fn phases_read_as_sentences() {
        assert_eq!(phase_text(&InstallPhase::Idle), None);
        assert!(
            phase_text(&InstallPhase::Waiting)
                .unwrap()
                .contains("stream or file transfer ends")
        );
        assert!(
            phase_text(&InstallPhase::Failed("bad".into()))
                .unwrap()
                .contains("not installed: bad")
        );
    }
}
