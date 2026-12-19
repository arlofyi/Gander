// SPDX-License-Identifier: Apache-2.0
//! The Shares page (mockup 38, `sharesPage`): a master-detail view. On the left the shared
//! folders; on the right the selected share's name, folder, options, the per-device permission
//! grid and the Stream caution. "Share a folder" picks a folder and opens the Share a folder
//! dialog (mockup 39, `hSharesAdd`), where every device starts unticked and Stream is never set.
//!
//! Edits on the page are drafts until Save (see [`crate::ui::share_editor`]); nothing is shared
//! until a folder is added AND a device is granted something (deny by default). The dialog's
//! "Share folder" button commits like Save.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use egui::{Align, Color32, FontFamily, FontId, Layout, Margin, Sense, Stroke, Vec2};
use gander_core::protocol::DeviceId;
use gander_core::protocol::files::{Permission, StreamDecision};

use super::Cx;
use crate::ui::glyphs::{self, Icon};
use crate::ui::motion::{self, MICRO};
use crate::ui::share_editor::{PERMISSIONS, ShareEditor};
use crate::ui::theme::{self, pal};
use crate::ui::widgets::{self, Bar, Btn, Col, Desc, Dot, Kind, group_card, group_row};

/// Width of the list of shares (a multiple of 8).
const LIST_WIDTH: f32 = 232.0;

/// What a folder pick is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickTarget {
    /// A new share (opens the dialog).
    New,
    /// Another folder in the open dialog.
    Dialog,
    /// Another folder for the share at this index.
    Change(usize),
}

struct PendingPick {
    target: PickTarget,
    rx: Receiver<Option<PathBuf>>,
}

/// The Share a folder dialog.
#[derive(Debug, Clone)]
pub struct NewShare {
    /// The folder.
    pub root: PathBuf,
    /// The name devices see.
    pub name: String,
    /// Which devices may list, preview and fetch (all unticked at first).
    pub allowed: Vec<(DeviceId, String, bool)>,
}

/// What the page remembers.
#[derive(Default)]
pub struct State {
    /// The drafts.
    pub editor: ShareEditor,
    /// Whether the editor has been filled from the host yet.
    loaded: bool,
    /// The last error (validation or the host's refusal).
    pub error: Option<String>,
    /// Shown after a successful save.
    pub saved: bool,
    /// The share shown on the right.
    pub selected: usize,
    /// The share whose Stop sharing button was clicked once.
    confirm_remove: Option<usize>,
    /// The hidden-patterns box is open.
    editing_patterns: bool,
    /// The index skip-list box is open.
    editing_skip: bool,
    /// The answer to the last "Let GNOME index this folder" click.
    content_note: Option<(bool, String)>,
    /// The Share a folder dialog, while open.
    pub dialog: Option<NewShare>,
    pick: Option<PendingPick>,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("editor", &self.editor)
            .field("error", &self.error)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

/// Draws the Shares page.
pub fn show(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    if st.loaded {
        st.editor.sync(cx.data.shares.clone());
    } else {
        st.editor = ShareEditor::new(cx.data.shares.clone());
        st.loaded = true;
    }
    poll_pick(ui.ctx(), st, cx);
    let n = st.editor.drafts().len();
    if n > 0 && st.selected >= n {
        st.selected = n - 1;
    }

    // The page's one primary action is in the header, or in the empty state when there is
    // nothing to list (never both).
    let empty = n == 0;
    widgets::page_header(
        ui,
        "Shares",
        "Nothing is reachable until you share a folder with a device. Always read-only.",
        |ui| {
            if !empty {
                share_button(ui, st, cx);
            }
        },
    );
    save_bar(ui, st, cx);

    if empty {
        widgets::card(ui, |ui| {
            widgets::empty_state(ui, "Nothing is reachable yet", |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(400.0);
                    ui.add(
                        egui::Label::new(
                            theme::body(
                                ui,
                                "Share a folder and choose which devices can use it. Nobody has \
                                 access until you tick a device.",
                            )
                            .color(pal(ui).text_2),
                        )
                        .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
                ui.add_space(12.0);
                share_button(ui, st, cx);
            });
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(
                Vec2::new(LIST_WIDTH, ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("share-list")
                        .auto_shrink([false, false])
                        .show(ui, |ui| share_list(ui, st));
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), ui.available_height()),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| detail(ui, st, cx));
                },
            );
        });
    }
    dialog(ui, st, cx);
}

/// "Share a folder", the page's primary action: until there is something to save, then Save is
/// (a screen has one filled button) and this steps back to a secondary one.
fn share_button(ui: &mut egui::Ui, st: &mut State, cx: &Cx<'_>) {
    let picking = st.pick.is_some();
    let b = Btn::new("Share a folder")
        .kind(share_button_kind(st.editor.is_dirty()))
        .icon(Icon::Plus);
    if ui.add_enabled(!picking, b).clicked() {
        start_pick(ui.ctx(), cx, st, PickTarget::New);
    }
}

/// The look of "Share a folder": filled unless Save has the page's one filled button.
fn share_button_kind(unsaved_changes: bool) -> Kind {
    if unsaved_changes {
        Kind::Secondary
    } else {
        Kind::Primary
    }
}

fn save_bar(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    let mut shown = false;
    if let Some(e) = st.error.clone() {
        widgets::infobar(ui, Bar::Danger, Icon::Error, "Not saved", &e);
        shown = true;
    }
    if st.editor.is_dirty() {
        widgets::infobar_with(
            ui,
            Bar::Warn,
            Icon::Warn,
            "Unsaved changes",
            "Devices keep the old settings until you save.",
            |ui| {
                if ui.add(Btn::new("Revert")).clicked() {
                    st.editor.revert();
                    st.error = None;
                    st.confirm_remove = None;
                }
                if ui.add(Btn::new("Save").kind(Kind::Primary)).clicked() {
                    save(st, cx);
                }
            },
        );
        shown = true;
    } else if st.saved {
        widgets::infobar(
            ui,
            Bar::Ok,
            Icon::OkCircle,
            "",
            "Saved. Devices see the change now.",
        );
        shown = true;
    }
    if shown {
        // 8 here and the 8 of item spacing: 16 before the page content.
        ui.add_space(8.0);
    }
}

/// "2 devices · Stream for 1".
fn summary(st: &State, i: usize) -> String {
    let Some(d) = st.editor.drafts().get(i) else {
        return String::new();
    };
    let devices = d.grants.len();
    let stream = st.editor.stream_grants(i);
    let mut s = match devices {
        0 => "No devices".to_owned(),
        1 => "1 device".to_owned(),
        n => format!("{n} devices"),
    };
    if stream > 0 {
        s.push_str(&format!(" \u{b7} Stream for {stream}"));
    }
    s
}

/// The list on the left: folder icon, name, the path in a mono caption with its middle
/// shortened (both ends of a path matter), and who may use it.
fn share_list(ui: &mut egui::Ui, st: &mut State) {
    let p = pal(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    // Pane width less the row margins (12 + 12), the hairline (2), the icon and its gap (16 + 8).
    let path_width = LIST_WIDTH - 24.0 - 2.0 - 24.0;
    let mono = FontId::new(theme::CAPTION, FontFamily::Monospace);
    for i in 0..st.editor.drafts().len() {
        let sel = st.selected == i;
        let (name, root) = {
            let d = &st.editor.drafts()[i];
            (d.name.clone(), display_path(&d.root))
        };
        let root = widgets::fit_middle(ui.ctx(), &root, &mono, path_width);
        let chips = summary(st, i);
        let mut row = egui::Frame::new()
            .stroke(Stroke::new(
                1.0_f32,
                if sel { p.line } else { Color32::TRANSPARENT },
            ))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(12, 8))
            .begin(ui);
        {
            let ui = &mut row.content_ui;
            ui.set_width(LIST_WIDTH - 26.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.vertical(|ui| {
                    // The icon centres on the name's 20 px line.
                    ui.add_space(2.0);
                    glyphs::icon(
                        ui,
                        Icon::Folder,
                        16.0,
                        if sel { p.text_1 } else { p.text_2 },
                    );
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(
                        egui::Label::new(theme::body_strong(ui, &name).color(p.text_1)).truncate(),
                    );
                    ui.label(theme::mono_at(&root, theme::CAPTION, p.text_3));
                    ui.label(theme::caption(ui, &chips).color(p.text_2));
                });
            });
        }
        let rect = row.frame.widget_rect(row.content_ui.min_rect());
        let id = ui.id().with(("share-item", i));
        let resp = ui
            .interact(rect, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                sel,
                format!("Share {name}"),
            )
        });
        let hover = motion::flag(ui.ctx(), id.with("hover"), resp.hovered() && !sel, MICRO);
        if sel {
            row.frame.fill = p.surface_1;
            row.frame.shadow = theme::shadow_e1(p);
        } else {
            row.frame.fill =
                theme::mix(Color32::TRANSPARENT, p.surface_3.gamma_multiply(0.6), hover);
        }
        row.end(ui);
        if sel {
            let bar = egui::Rect::from_min_size(
                rect.left_top() + Vec2::new(4.0, 12.0),
                Vec2::new(2.0, rect.height() - 24.0),
            );
            ui.painter().rect_filled(bar, 1, p.primary);
        }
        widgets::focus_ring(ui, &resp, rect, 8);
        if resp.clicked() {
            st.selected = i;
            st.confirm_remove = None;
            st.editing_patterns = false;
        }
    }
}

fn detail(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    let i = st.selected;
    ui.push_id(
        ("share", st.editor.drafts()[i].id.as_str().to_owned()),
        |ui| {
            folder_card(ui, st, cx, i);
            options(ui, st, i);
            search_options(ui, st, cx, i);

            widgets::section(ui, "Who can use this share");
            permissions_grid(ui, st, cx, i);

            if st.editor.stream_grants(i) > 0 {
                let names = stream_names(st, cx, i);
                widgets::infobar(
                    ui,
                    Bar::Warn,
                    Icon::Warn,
                    &format!("Stream is on for {names}."),
                    "It opens files in apps here, and an app's own Open and Save dialogs can reach \
                 folders outside this share. Only for devices you trust.",
                );
            } else {
                widgets::caption(
                    ui,
                    "Stream opens files in apps on this computer and shows the app window on the \
                 device. Turn it on only for devices you trust.",
                );
            }

            ui.add_space(24.0);
            remove(ui, st, i);
        },
    );
}

/// The share's name and folder.
fn folder_card(ui: &mut egui::Ui, st: &mut State, cx: &Cx<'_>, i: usize) {
    let p = pal(ui);
    let picking = st.pick.is_some();
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        widgets::field_label(ui, "Name devices see");
        if let Some(d) = st.editor.draft_mut(i) {
            ui.add(widgets::field(&mut d.name).desired_width(f32::INFINITY));
        }
        ui.add_space(12.0);
        widgets::field_label(ui, "Folder on this computer");
        let root = display_path(&st.editor.drafts()[i].root);
        widgets::trailing(
            ui,
            true,
            |ui| widgets::value_box(ui, theme::mono(ui, root).color(p.text_1)),
            |ui| {
                if ui
                    .add_enabled(!picking, Btn::new("Change\u{2026}"))
                    .clicked()
                {
                    start_pick(ui.ctx(), cx, st, PickTarget::Change(i));
                }
            },
        );
    });
}

/// The multi-line editor under a row (patterns, folder names): a hint, the box, optional extras.
fn pattern_editor(
    ui: &mut egui::Ui,
    hint: &str,
    text: Option<&mut String>,
    rows: usize,
    placeholder: &str,
) -> bool {
    ui.spacing_mut().item_spacing.y = 8.0;
    widgets::caption(ui, hint);
    let mut changed = false;
    if let Some(text) = text {
        changed = ui
            .add(
                egui::TextEdit::multiline(text)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 6))
                    .hint_text(placeholder),
            )
            .changed();
    }
    changed
}

fn options(ui: &mut egui::Ui, st: &mut State, i: usize) {
    widgets::section(ui, "Options");
    group_card(ui, |ui| {
        if let Some(d) = st.editor.draft_mut(i) {
            group_row(ui, true, "Show hidden and system files", Desc::None, |ui| {
                widgets::toggle(ui, &mut d.show_hidden, "Show hidden and system files");
            });
            group_row(
                ui,
                false,
                "Tell devices the folder path",
                Desc::Text("Otherwise they only see the name."),
                |ui| {
                    widgets::toggle(ui, &mut d.show_path, "Tell devices the folder path");
                },
            );
            group_row(
                ui,
                false,
                "Stream an app that is not on the list",
                Desc::None,
                |ui| {
                    let options = [
                        StreamDecision::Ask,
                        StreamDecision::Allowed,
                        StreamDecision::Refused,
                    ];
                    let labels = options.map(stream_text);
                    let mut idx = options
                        .iter()
                        .position(|v| *v == d.stream_default)
                        .unwrap_or(0);
                    if widgets::dropdown(
                        ui,
                        "stream_default",
                        stream_text(d.stream_default),
                        &labels,
                        &mut idx,
                    )
                    .changed()
                    {
                        d.stream_default = options[idx];
                    }
                },
            );
        }
        let patterns = st.editor.drafts()[i].hidden_patterns.join(" \u{b7} ");
        let shown = if patterns.is_empty() {
            "none"
        } else {
            patterns.as_str()
        };
        let editing = st.editing_patterns;
        let mut toggle_edit = false;
        group_row(ui, false, "Hidden patterns", Desc::Mono(shown), |ui| {
            if ui
                .add(
                    Btn::new(if editing { "Done" } else { "Edit" })
                        .kind(Kind::Tonal)
                        .compact()
                        .name("Edit hidden patterns"),
                )
                .clicked()
            {
                toggle_edit = true;
            }
        });
        if toggle_edit {
            st.editing_patterns = !st.editing_patterns;
        }
        if st.editing_patterns {
            ui.scope(|ui| {
                ui.set_width(ui.available_width());
                ui.add_space(4.0);
                let changed = pattern_editor(
                    ui,
                    "One pattern per line, matched against the path inside the share.",
                    st.editor.pattern_text_mut(i),
                    3,
                    "**/.git",
                );
                if changed {
                    st.editor.commit_patterns(i);
                }
                ui.add_space(12.0);
            });
        }
    });
}

/// The share's search: the index state, the skip list and (Linux) content search.
fn search_options(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>, i: usize) {
    use crate::ui::controller::{ContentSearchView, SearchIndexView};
    use crate::ui::format::count;
    let p = pal(ui);
    let id = st.editor.drafts()[i].id.clone();
    let view = cx.data.search.get(&id).cloned();
    widgets::section(ui, "Search");
    group_card(ui, |ui| {
        let (dot, status) = match view.as_ref().map(|v| &v.index) {
            Some(SearchIndexView::Building(n)) => (
                Dot::Off,
                format!("Building the index\u{2026} {} items so far", count(*n)),
            ),
            Some(SearchIndexView::Ready {
                count: n,
                truncated,
            }) => {
                if *truncated {
                    (
                        Dot::Warn,
                        format!(
                            "Ready \u{b7} {} items (the limit; deeper items are not indexed)",
                            count(*n)
                        ),
                    )
                } else {
                    (Dot::Ok, format!("Ready \u{b7} {} items", count(*n)))
                }
            }
            Some(SearchIndexView::Off(why)) => (Dot::Off, format!("Off \u{b7} {why}")),
            None => (Dot::Off, "Saved shares are indexed after Save.".to_owned()),
        };
        group_row(ui, true, "Name index", Desc::Status(dot, &status), |_| {});

        let skip = st.editor.drafts()[i].index_skip().join(" \u{b7} ");
        let shown = if skip.is_empty() {
            "none"
        } else {
            skip.as_str()
        };
        let editing = st.editing_skip;
        let mut toggle_edit = false;
        group_row(
            ui,
            false,
            "Folders not searched inside",
            Desc::Mono(shown),
            |ui| {
                if ui
                    .add(
                        Btn::new(if editing { "Done" } else { "Edit" })
                            .kind(Kind::Tonal)
                            .compact()
                            .name("Edit folders not searched inside"),
                    )
                    .clicked()
                {
                    toggle_edit = true;
                }
            },
        );
        if toggle_edit {
            st.editing_skip = !st.editing_skip;
        }
        if st.editing_skip {
            ui.scope(|ui| {
                ui.set_width(ui.available_width());
                ui.add_space(4.0);
                let changed = pattern_editor(
                    ui,
                    "One folder name per line. These folders are found by name, but what is \
                     inside them is not indexed. A line with / matches the end of a path \
                     (build/intermediates).",
                    st.editor.skip_text_mut(i),
                    4,
                    "node_modules",
                );
                if changed {
                    st.editor.commit_skip(i);
                }
                ui.add_space(8.0);
                if ui
                    .add(
                        Btn::new("Use the default list")
                            .kind(Kind::Secondary)
                            .compact(),
                    )
                    .clicked()
                {
                    st.editor.reset_skip(i);
                }
                ui.add_space(12.0);
            });
        }

        let content = view.as_ref().map(|v| v.content);
        if matches!(
            content,
            Some(ContentSearchView::Covered | ContentSearchView::NotCovered)
        ) {
            let covered = content == Some(ContentSearchView::Covered);
            let mut clicked = false;
            let note = if covered {
                Desc::Text("GNOME indexes this folder.")
            } else {
                Desc::Text("GNOME does not index this folder yet.")
            };
            group_row(ui, false, "Search inside files", note, |ui| {
                if !covered
                    && ui
                        .add(Btn::new("Let GNOME index this folder for content search").compact())
                        .clicked()
                {
                    clicked = true;
                }
            });
            if clicked {
                st.content_note = Some(match cx.ctrl.add_content_index(&id) {
                    Ok(()) => (
                        true,
                        "GNOME is indexing the folder. Content search works once it has read \
                         the files."
                            .to_owned(),
                    ),
                    Err(e) => (false, e.0),
                });
            }
            if let Some((ok, note)) = &st.content_note {
                let color = if *ok { p.text_2 } else { p.danger };
                ui.label(theme::label(ui, note.as_str()).color(color));
                ui.add_space(12.0);
            }
        }
    });
}

/// Stop sharing: a quiet link, then a confirmation that names the folder.
fn remove(ui: &mut egui::Ui, st: &mut State, i: usize) {
    if st.confirm_remove == Some(i) {
        let name = st.editor.drafts()[i].name.trim().to_owned();
        let what = if name.is_empty() {
            "this folder".to_owned()
        } else {
            format!("\u{201c}{name}\u{201d}")
        };
        widgets::infobar_with(
            ui,
            Bar::Danger,
            Icon::Warn,
            &format!("Stop sharing {what}?"),
            "Devices lose access when you save.",
            |ui| {
                if ui.add(Btn::new("Cancel")).clicked() {
                    st.confirm_remove = None;
                }
                if ui
                    .add(Btn::new("Yes, stop sharing").kind(Kind::Danger))
                    .clicked()
                {
                    st.editor.remove(i);
                    st.confirm_remove = None;
                    st.saved = false;
                }
            },
        );
    } else {
        group_card(ui, |ui| {
            group_row(
                ui,
                true,
                "Remove this share",
                Desc::Text("Devices lose access to the folder when you save."),
                |ui| {
                    if widgets::danger_link(
                        ui,
                        "Stop sharing this folder",
                        "Stop sharing this folder",
                    )
                    .clicked()
                    {
                        st.confirm_remove = Some(i);
                    }
                },
            );
        });
    }
}

fn active_devices(cx: &Cx<'_>) -> Vec<(DeviceId, String, Icon)> {
    cx.data
        .devices
        .iter()
        .filter(|d| d.revoked_at.is_none())
        .map(|d| (d.id.clone(), d.name.clone(), device_icon(&d.name, &d.model)))
        .collect()
}

/// A tablet icon for tablets, a phone icon otherwise (from the name and model).
pub fn device_icon(name: &str, model: &str) -> Icon {
    let s = format!("{name} {model}").to_lowercase();
    if s.contains("tab") || s.contains("pad") || s.contains("sm-x") {
        Icon::Tablet
    } else {
        Icon::Phone
    }
}

fn stream_names(st: &State, cx: &Cx<'_>, i: usize) -> String {
    let names: Vec<String> = active_devices(cx)
        .into_iter()
        .filter(|(id, _, _)| st.editor.has(i, id, Permission::Stream))
        .map(|(_, n, _)| n)
        .collect();
    if names.is_empty() {
        "a device".to_owned()
    } else {
        names.join(", ")
    }
}

/// Width of a permission column.
const PERMISSION_COL: f32 = 72.0;

/// The permission matrix: a device per row (32 px), a tick per permission, centred under its
/// heading.
fn permissions_grid(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>, i: usize) {
    let p = pal(ui);
    let devices = active_devices(cx);
    if devices.is_empty() {
        widgets::infobar(
            ui,
            Bar::Neutral,
            Icon::Info,
            "",
            "No devices are paired yet. Add a device first, then allow it here.",
        );
        return;
    }
    widgets::card_with(ui, Margin::symmetric(8, 4), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let perm_col = Col {
            width: PERMISSION_COL,
            centred: true,
        };
        let cols = [
            Col {
                width: (ui.available_width() - 4.0 * PERMISSION_COL).max(160.0),
                centred: false,
            },
            perm_col,
            perm_col,
            perm_col,
            perm_col,
        ];
        widgets::table_header(ui, &cols, &["Device", "List", "Preview", "Fetch", "Stream"]);
        let last = devices.len() - 1;
        for (n, (id, name, icon)) in devices.iter().enumerate() {
            let stream_on = st.editor.has(i, id, Permission::Stream);
            ui.push_id(id.as_str().to_owned(), |ui| {
                widgets::grid_row(
                    ui,
                    &cols,
                    32.0,
                    None,
                    n != last,
                    |c| (c == 4 && stream_on).then_some(p.surface_3),
                    |c, ui| {
                        if c == 0 {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            glyphs::icon(ui, *icon, 16.0, p.text_2);
                            ui.add(
                                egui::Label::new(theme::body(ui, name).color(p.text_1)).truncate(),
                            );
                            return;
                        }
                        let perm = PERMISSIONS[c - 1];
                        let mut on = st.editor.has(i, id, perm);
                        let label = format!("{} for {}", permission_name(perm), name);
                        if widgets::check(ui, &mut on, &label)
                            .on_hover_text(permission_help(perm))
                            .changed()
                        {
                            st.editor.set_permission(i, id, perm, on);
                            st.saved = false;
                        }
                    },
                );
            });
        }
    });
}

fn permission_name(p: Permission) -> &'static str {
    match p {
        Permission::List => "List",
        Permission::Preview => "Preview",
        Permission::Fetch => "Fetch",
        Permission::Stream => "Stream",
    }
}

fn permission_help(p: Permission) -> &'static str {
    match p {
        Permission::List => "Browse folders and see file names",
        Permission::Preview => "See thumbnails and previews drawn by this computer",
        Permission::Fetch => "Download the file to the device",
        Permission::Stream => "Open the file in an app on this computer and watch it on the device",
    }
}

fn stream_text(v: StreamDecision) -> &'static str {
    match v {
        StreamDecision::Ask => "Ask me",
        StreamDecision::Allowed => "Allow",
        StreamDecision::Refused => "Refuse",
    }
}

/// A path as the owner reads it (forward slashes, as in the mockups).
fn display_path(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

/// Whether `root` is a whole drive (or the whole file system) or the owner's profile or home
/// folder (the dialog warns).
pub fn is_broad(root: &Path) -> bool {
    if root.parent().is_none() || root.components().count() <= 1 {
        return true;
    }
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(home).is_some_and(|home| Path::new(&home) == root)
}

/// What the dialog's warning calls the folders it is about, in this platform's words.
fn broad_title() -> &'static str {
    if cfg!(windows) {
        "This shares a whole drive or your profile folder."
    } else {
        "This shares the whole disk or your home folder."
    }
}

fn dialog(ui: &mut egui::Ui, st: &mut State, cx: &mut Cx<'_>) {
    if st.dialog.is_none() {
        return;
    }
    let p = pal(ui);
    let picking = st.pick.is_some();
    let mut close = false;
    let mut commit = false;
    let mut browse = false;
    let frame = egui::Frame::new()
        .fill(p.surface_1)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(12)
        .shadow(theme::shadow_e3(p));
    let modal = egui::Modal::new(egui::Id::new("share-a-folder"))
        .frame(frame)
        .backdrop_color(theme::dialog_scrim(p))
        .show(ui.ctx(), |ui| {
            ui.set_width(504.0);
            let Some(d) = st.dialog.as_mut() else {
                return;
            };
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 24,
                    right: 24,
                    top: 24,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(theme::title(ui, "Share a folder").color(p.text_1));
                    ui.add_space(12.0);
                    widgets::field_label(ui, "Folder");
                    widgets::trailing(
                        ui,
                        true,
                        |ui| {
                            widgets::value_box(
                                ui,
                                theme::mono(ui, display_path(&d.root)).color(p.text_1),
                            )
                        },
                        |ui| {
                            if ui
                                .add_enabled(!picking, Btn::new("Browse\u{2026}"))
                                .clicked()
                            {
                                browse = true;
                            }
                        },
                    );
                    if is_broad(&d.root) {
                        ui.add_space(8.0);
                        widgets::infobar(
                            ui,
                            Bar::Warn,
                            Icon::Warn,
                            broad_title(),
                            "Devices you tick can browse everything in it. A smaller folder is \
                             safer.",
                        );
                    }
                    ui.add_space(12.0);
                    widgets::field_label(ui, "Name devices see");
                    ui.add(widgets::field(&mut d.name).desired_width(f32::INFINITY));
                    ui.add_space(12.0);
                    widgets::field_label(ui, "Who can use it");
                    if d.allowed.is_empty() {
                        ui.label(theme::body(ui, "No devices are paired yet.").color(p.text_2));
                    }
                    for (_, name, on) in &mut d.allowed {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let label = format!("Allow {name}");
                            widgets::check(ui, on, &label);
                            ui.label(theme::body(ui, name.as_str()).color(p.text_1));
                            ui.label(
                                theme::label(ui, "can browse, preview and download")
                                    .color(p.text_3),
                            );
                        });
                    }
                    ui.add_space(12.0);
                    widgets::infobar(
                        ui,
                        Bar::Neutral,
                        Icon::Lock,
                        "",
                        "Nobody can use this folder until you tick a device. Access is \
                         read-only. Stream stays off; turn it on per device afterwards.",
                    );
                });
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(Margin::symmetric(24, 16))
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 12,
                    se: 12,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // Each as wide as its words, on the right, the main one last (the same
                    // order as Deny and Allow in Add a device).
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Btn::new("Share folder").kind(Kind::Primary))
                            .clicked()
                        {
                            commit = true;
                        }
                        if ui.add(Btn::new("Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
        });
    if modal.should_close() {
        close = true;
    }
    if browse {
        start_pick(ui.ctx(), cx, st, PickTarget::Dialog);
    }
    if commit && let Some(d) = st.dialog.take() {
        let i = st.editor.add_share(d.root);
        if let Some(draft) = st.editor.draft_mut(i)
            && !d.name.trim().is_empty()
        {
            draft.name = d.name.trim().to_owned();
        }
        for (id, _, on) in &d.allowed {
            if *on {
                for perm in [Permission::List, Permission::Preview, Permission::Fetch] {
                    st.editor.set_permission(i, id, perm, true);
                }
            }
        }
        st.selected = i;
        save(st, cx);
    } else if close {
        st.dialog = None;
    }
}

fn save(st: &mut State, cx: &mut Cx<'_>) {
    st.saved = false;
    if let Err(e) = st.editor.validate() {
        st.error = Some(e);
        return;
    }
    match cx.ctrl.apply_shares(st.editor.to_save()) {
        Ok(()) => {
            st.editor.mark_saved();
            st.error = None;
            st.saved = true;
        }
        Err(e) => st.error = Some(e.to_string()),
    }
}

fn start_pick(ctx: &egui::Context, cx: &Cx<'_>, st: &mut State, target: PickTarget) {
    let (tx, rx) = mpsc::channel();
    let picker = std::sync::Arc::clone(cx.picker);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(picker.pick_folder());
        ctx.request_repaint();
    });
    st.pick = Some(PendingPick { target, rx });
}

/// Opens the dialog for `root` with every device unticked.
pub fn open_dialog(st: &mut State, cx: &Cx<'_>, root: PathBuf) {
    st.dialog = Some(NewShare {
        name: crate::ui::share_editor::default_name(&root),
        root,
        allowed: active_devices(cx)
            .into_iter()
            .map(|(id, name, _)| (id, name, false))
            .collect(),
    });
}

fn poll_pick(ctx: &egui::Context, st: &mut State, cx: &Cx<'_>) {
    let Some(p) = &st.pick else {
        return;
    };
    match p.rx.try_recv() {
        Ok(answer) => {
            let target = p.target;
            st.pick = None;
            if let Some(path) = answer {
                st.saved = false;
                match target {
                    PickTarget::New => open_dialog(st, cx, path),
                    PickTarget::Dialog => {
                        if let Some(d) = st.dialog.as_mut() {
                            d.name = crate::ui::share_editor::default_name(&path);
                            d.root = path;
                        }
                    }
                    PickTarget::Change(i) => st.editor.set_root(i, path),
                }
            }
        }
        Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(150)),
        Err(TryRecvError::Disconnected) => st.pick = None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    #[test]
    fn a_page_has_one_filled_button_share_steps_back_for_save() {
        assert_eq!(share_button_kind(false), Kind::Primary);
        assert_eq!(share_button_kind(true), Kind::Secondary);
    }

    use crate::ui::controller::{FolderPicker, HostController as _};
    use crate::ui::demo::{Call, DemoController, PIXEL};
    use crate::ui::model::UiData;
    use crate::ui::pages::Outbox;
    use crate::ui::picker::ScriptedPicker;

    struct Fixture {
        ctrl: Arc<DemoController>,
        picker: Arc<dyn FolderPicker>,
        st: State,
        out: Outbox,
    }

    fn harness(
        ctrl: Arc<DemoController>,
        answers: Vec<Option<PathBuf>>,
    ) -> Harness<'static, Fixture> {
        let mut h = Harness::new_ui_state(
            |ui, f: &mut Fixture| {
                let data = UiData::fetch(&*f.ctrl);
                let mut cx = Cx {
                    data: &data,
                    ctrl: &*f.ctrl,
                    picker: &f.picker,
                    out: &mut f.out,
                };
                show(ui, &mut f.st, &mut cx);
            },
            Fixture {
                ctrl,
                picker: Arc::new(ScriptedPicker::new(answers)),
                st: State::default(),
                out: Outbox::default(),
            },
        );
        h.set_size(egui::vec2(1000.0, 1100.0));
        h
    }

    fn folder() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from("E:\\Media\\Music")
        } else {
            PathBuf::from("/media/Music")
        }
    }

    /// Runs frames until the folder dialog thread has answered.
    fn settle(h: &mut Harness<'_, Fixture>) {
        for _ in 0..40 {
            // The page keeps asking for repaints while the dialog thread works.
            h.run_steps(2);
            if h.state().st.pick.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        h.run_steps(2);
    }

    #[test]
    fn shows_the_share_list_the_grid_and_the_stream_warning() {
        let mut h = harness(Arc::new(DemoController::sample()), Vec::new());
        h.run();
        for name in ["Projects", "Documents", "Photos"] {
            assert!(
                h.query_by_label(&format!("Share {name}")).is_some(),
                "{name}"
            );
        }
        assert!(h.query_by_label("Fetch for Pixel 9").is_some());
        assert!(h.query_by_label("Stream for Galaxy Tab S9").is_some());
        // Documents grants Stream to the Pixel.
        h.get_by_label("Share Documents").click();
        h.run();
        assert!(
            h.query_by_label_contains("Stream is on for Pixel 9.")
                .is_some()
        );
    }

    #[test]
    fn share_a_folder_opens_the_dialog_with_nobody_allowed_and_commits() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(Arc::clone(&ctrl), vec![Some(folder())]);
        h.run();
        assert!(h.query_by_label("Nothing is reachable yet").is_some());
        h.get_by_label("Share a folder").click();
        settle(&mut h);
        let d = h.state().st.dialog.clone().expect("the dialog is open");
        assert_eq!(d.name, "Music");
        assert!(d.allowed.iter().all(|(_, _, on)| !on));
        h.get_by_label("Share folder").click();
        h.run();
        assert_eq!(ctrl.calls(), vec![Call::ApplyShares(1)]);
        assert_eq!(ctrl.shares().len(), 1);
        assert!(ctrl.shares()[0].grants.is_empty(), "deny by default");
        assert!(h.state().st.saved);
        assert!(h.state().st.dialog.is_none());
    }

    #[test]
    fn ticked_devices_get_list_preview_and_fetch_but_never_stream() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(Arc::clone(&ctrl), vec![Some(folder())]);
        h.run();
        h.get_by_label("Share a folder").click();
        settle(&mut h);
        h.get_by_label("Allow Pixel 9").click();
        h.run();
        h.get_by_label("Share folder").click();
        h.run();
        let shares = ctrl.shares();
        let new = shares.last().unwrap();
        let pixel = DeviceId::from(PIXEL);
        assert_eq!(
            new.permissions_for(&pixel),
            &[Permission::List, Permission::Preview, Permission::Fetch]
        );
    }

    #[test]
    fn a_cancelled_pick_changes_nothing() {
        let ctrl = Arc::new(DemoController::empty());
        let mut h = harness(ctrl, vec![None]);
        h.run();
        h.get_by_label("Share a folder").click();
        settle(&mut h);
        assert!(h.state().st.dialog.is_none());
        assert!(h.state().st.editor.drafts().is_empty());
        assert!(!h.state().st.editor.is_dirty());
    }

    #[test]
    fn a_refused_save_keeps_the_drafts_and_shows_why() {
        let ctrl = Arc::new(DemoController::empty());
        ctrl.fail_next_apply("config.toml could not be written");
        let mut h = harness(Arc::clone(&ctrl), vec![Some(folder())]);
        h.run();
        h.get_by_label("Share a folder").click();
        settle(&mut h);
        h.get_by_label("Share folder").click();
        h.run();
        assert!(h.state().st.editor.is_dirty(), "drafts survive");
        assert!(h.query_by_label_contains("could not be written").is_some());
        assert!(ctrl.shares().is_empty());
    }

    #[test]
    fn validation_errors_never_reach_the_controller() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(Arc::clone(&ctrl), Vec::new());
        h.run();
        h.state_mut().st.editor.draft_mut(0).unwrap().name = "  ".into();
        h.run();
        h.get_by_label("Save").click();
        h.run();
        assert!(ctrl.calls().is_empty());
        assert!(h.query_by_label_contains("empty name").is_some());
    }

    #[test]
    fn ticking_a_permission_edits_the_draft_for_that_device() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl, Vec::new());
        h.run();
        h.get_by_label("Share Photos").click();
        h.run();
        assert!(h.state().st.editor.drafts()[2].grants.is_empty());
        h.get_by_role_and_label(Role::CheckBox, "List for Pixel 9")
            .click();
        h.run();
        assert!(
            h.state()
                .st
                .editor
                .has(2, &DeviceId::from(PIXEL), Permission::List)
        );
        assert!(h.state().st.editor.is_dirty());
        assert!(h.query_by_label("Unsaved changes").is_some());
    }

    #[test]
    fn stop_sharing_asks_first() {
        let ctrl = Arc::new(DemoController::sample());
        let mut h = harness(ctrl, Vec::new());
        h.run();
        h.get_by_label("Stop sharing this folder").click();
        h.run();
        assert_eq!(h.state().st.editor.drafts().len(), 3, "not yet");
        h.get_by_label("Yes, stop sharing").click();
        h.run();
        assert_eq!(h.state().st.editor.drafts().len(), 2);
        assert!(h.state().st.editor.is_dirty());
    }

    #[test]
    fn a_long_path_keeps_both_ends_in_the_list() {
        let mut h = harness(Arc::new(DemoController::empty()), Vec::new());
        h.run();
        let long = if cfg!(windows) {
            PathBuf::from(
                "D:\\Clients\\Kestrel house\\2026\\Quarterly reviews\\Board packs\\Final drafts\\Archive",
            )
        } else {
            PathBuf::from(
                "/srv/clients/kestrel house/2026/quarterly reviews/board packs/final drafts/Archive",
            )
        };
        h.state_mut().st.editor.add_share(long);
        h.run();
        // The middle is replaced by an ellipsis; the drive or root and the last folder survive.
        let shortened = h
            .query_all_by_label_contains("\u{2026}")
            .filter_map(|n| n.accesskit_node().value())
            .any(|l| l.ends_with("Archive") && l.contains('\u{2026}'));
        assert!(shortened, "the list shows the path shortened in the middle");
    }

    #[test]
    fn the_home_folder_and_the_dialog_warning() {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        if let Some(home) = std::env::var_os(var) {
            assert!(is_broad(Path::new(&home)), "the home folder is broad");
        }
        let mut h = harness(Arc::new(DemoController::sample()), Vec::new());
        h.run();
        let root = if cfg!(windows) {
            PathBuf::from("D:\\")
        } else {
            PathBuf::from("/")
        };
        h.state_mut().st.dialog = Some(NewShare {
            root,
            name: "Everything".into(),
            allowed: Vec::new(),
        });
        h.run();
        assert!(h.query_by_label(broad_title()).is_some());
        let words = if cfg!(windows) { "profile" } else { "home" };
        assert!(broad_title().contains(words), "{}", broad_title());
    }

    #[test]
    fn stop_sharing_names_the_folder_it_asks_about() {
        let mut h = harness(Arc::new(DemoController::sample()), Vec::new());
        h.run();
        h.get_by_label("Stop sharing this folder").click();
        h.run();
        assert!(
            h.query_by_label("Stop sharing \u{201c}Projects\u{201d}?")
                .is_some()
        );
    }

    #[test]
    fn whole_drives_are_broad() {
        if cfg!(windows) {
            assert!(is_broad(Path::new("D:\\")));
            assert!(!is_broad(Path::new("D:\\Projects")));
        } else {
            assert!(is_broad(Path::new("/")));
        }
    }
}
