# Plan: host UI in Slate & Signal (2026-12-19)

Spec: [../design/2026-12-19-slate-and-signal.md](../design/2026-12-19-slate-and-signal.md) section 4,
rulebook [../design/2026-12-19-elevate/rulebook.md](../design/2026-12-19-elevate/rulebook.md).
egui/eframe/epaint/egui_kittest 0.33.3, winit 0.30.13 (APIs below checked against the 0.33.3 source).

Rules for every package: keep accessible labels; a visible copy change updates its test in the
same commit; Conventional Commits with the owner's identity, no AI attribution lines. Gate for
every package: `cargo fmt --check && cargo lint && cargo test -p gander-host`.

## H1 Tokens, fonts, theme, config, notices (serial, first)

- New `host/gander-host/assets/fonts/`: `Inter-Regular.ttf`, `Inter-Medium.ttf`, `Inter-SemiBold.ttf`
  (Inter 4.1, `extras/ttf`), `JetBrainsMonoNL-Regular.ttf`, `JetBrainsMonoNL-Medium.ttf` (2.304, NL =
  no ligatures, smaller; egui does not shape ligatures), `Inter-LICENSE.txt`, `JetBrainsMono-OFL.txt`,
  `README.md` with source, version and sha256 of each file.
- `ui/theme.rs`: drop Segoe/Cascadia system-font reading; embed with
  `egui::FontData::from_static(include_bytes!(..))`. Families: Proportional = Inter Regular then egui
  defaults; Monospace = JBM Regular then defaults; named `gander-medium`, `gander-semibold`,
  `gander-mono-medium`; keep the `INSTALLED` fallback; add `medium(ctx)` beside `semibold(ctx)`.
- Type tokens (spec 3.2): DISPLAY 28, TITLE 17, HEADING 14, BODY 13, LABEL 12, CAPTION 11, MONO 12,
  CODE 28; helpers `display/title/heading/body/body_strong/label/caption/mono(ui, text)` returning
  `RichText` with family, size, `extra_letter_spacing`, `line_height`.
- Inter digits are proportional and egui cannot enable `tnum`: H2 adds `widgets::tabular` (each digit
  centred in a cell as wide as the widest digit).
- Rename `Palette` fields to spec 3.1 tokens: `mica`/`layer_2`->`bg`, `layer`->`surface_1`,
  `stroke`->`line`, `stroke_2`->`outline`, `text`->`text_1`, orange `accent`->`live`, `on_accent`->`on_live`,
  `accent_text`->`live_text`, orange `accent_container`->`live_container`, `ok/warn/bad`->
  `success/warning/danger`, `*_c`->`success_c/warning_c/danger_c` (light `#dcefe4/#f6e9c8/#f9dedc`,
  dark `#173326/#3a2e12/#3d1c1a`); add teal `accent`, `accent_container`, `surface_2`, `scrim`. Fix
  every use by meaning: "someone is looking" -> `live`; focus/links/progress -> `accent`.
- `style()`: panel_fill=bg, window_fill=surface_1, extreme_bg/text_edit_bg=surface_2; shadows from
  spec 3.4 as `epaint::Shadow`; radii window 12, menu 10, widget 8; item_spacing (8,8),
  interact_size.y 32.
- `gander-core/src/config/host.rs`: `UiConfig.reduce_motion: bool` default false (+ doc block);
  `ui/controller.rs` trait method `ui_reduce_motion(&self) -> bool { false }`; `ui/live.rs` reads config.
- Notices: `xtask/src/notices.rs` appends "Fonts bundled in gander-host" with both licence texts;
  `installer-check` needles "Inter", "JetBrains Mono"; Linux tarball (`xtask/src/release.rs`) ships
  both licence files under `gander-<v>/licenses/` (update its file-list test); comment in `deny.toml`.
- Tests: update `install_sets_both_themes_from_the_tokens`; new `bundled_fonts_have_all_weights`;
  new `contrast_of_text_tokens` (WCAG helper: text_1/2/3, accent, live_text vs bg at least the spec
  values); gander-core `[ui] reduce_motion` parses, default false.
- Accept: `cargo test -p gander-host --lib ui::theme`; `cargo test -p gander-core config`;
  `cargo xtask notices` then THIRD-PARTY-NOTICES mentions Inter and JetBrains Mono;
  `cargo deny check licenses`; `cargo xtask installer-check` exit 0 (DEFER allowed).

## H2 Widget kit and motion (serial, after H1)

- New `ui/motion.rs`: MICRO 0.100, COMPONENT 0.160, SCREEN 0.220, BREATH 2.4 s; `cubic_out`.
  `set_enabled/enabled(ctx)` in `ctx.data` (`Id::new("gander-motion")`), **default disabled when
  unset** (keeps kittest under `max_steps` and raster renders final-state). `toward(ctx,id,target,dur)`
  stores a tween, uses `ctx.input(|i| i.time)`, first sight returns target, `request_repaint()` only
  while t<1. `flag(..)` on 0/1. `breathe(ctx,id)` the only repeating motion: constant when disabled,
  else `request_repaint_after(33ms)` only while live content is visible. `Session::new` in `app.rs`:
  `set_enabled(ctx, !(ctrl.ui_reduce_motion() || os_prefers_reduced()))`; `os_prefers_reduced()` in a
  `OnceLock`: Linux `gsettings get org.gnome.desktop.interface enable-animations` (false = reduced,
  error = not), Windows `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)` (compile-only here).
  Unit tests with fake `RawInput.time`.
- Split overlays out of `ui/windows.rs` into `ui/overlays.rs` (`toast_stack`, `toast_card`,
  `toast_buttons`, `tray_flyout`, `tile_button`, `viewing_pill`, `FlyoutOut`, `FLYOUT_WIDTH`,
  `flyout_height`, `PILL_SIZE`, `TOAST_HEIGHT`), re-exported from `windows.rs`.
- `ui/widgets.rs`: `Btn` kinds Primary, Secondary (surface_1 + hairline; `Standard` alias), Tonal,
  Ghost, Danger, DangerOutline, OnLive (ink on live); 32 high (28 `.compact()`), radius 8, Label 500;
  hover/press via `motion::toward`. `focus_ring()` on every interactive widget (2 px accent, outside,
  expand 2). `on_hover_cursor(PointingHand)` on everything clickable. Toggle 36x20 sliding knob;
  check 16 r4. `dropdown(ui,id_salt,selected_label,options,&mut usize)` replaces `ComboBox`: chevron;
  `WidgetInfo` type ComboBox with `current_text_value` (tests use `get_by_value`); popup
  `egui::Popup::menu(&resp)` with an e2 frame, check on selected row. Also `segmented`, `infobar`
  (Info/Warn/Danger/Live), `card` (e1 r10), `setting_row` (52), `page_header`, `section` (32 above,
  12 below), `empty_state`, `tabular`, `middle_ellipsis`.
- `ui/glyphs.rs`: add Home, ChevRight, External, Copy, More, Sun, Moon, Minimise, Maximise, Restore.
- Tests: kittest dropdown (value, open, choose), toggle state; pure tests for `middle_ellipsis`, `tabular`.
- Accept: `cargo test -p gander-host --lib ui::widgets` and `ui::motion`; whole suite green, no label changes.

## H3 Custom title bar and chrome (wave 2)

- New `ui/chrome.rs`: `pub fn title_bar(ctx, title: &str, host: Option<&str>)`: top panel 40 px on
  bg; Lens 16 + title (Heading) + host (text_3); buttons 46x40 "Minimise", "Maximise"/"Restore",
  "Close" (close hovers danger) via `ViewportCommand::{Minimized, Maximized, Close}`; background
  `Sense::click_and_drag` added first: drag -> `StartDrag`, double-click toggles maximise.
  `resize_edges(ctx)`: 5 px band, resize cursors, `BeginResize(ResizeDirection::..)`, not when maximised.
- `ui/app.rs` `draw_main`/`draw_add_device`: `.with_decorations(false)`, keep min sizes, call
  `chrome::resize_edges`.
- Tests: kittest Close and Minimise push the viewport commands.
- Accept: `cargo test -p gander-host --lib ui::chrome`; by hand on Linux: drag, double-click, resize.

## H4 Sidebar, Home, setup checklist (wave 2)

- New `ui/pages/home.rs`; `Page::Home` first in `Page::ALL` and the default page (`app.rs`).
- `main_window`: `chrome::title_bar`, then the re-skinned live band (live_container, live dot, Stop
  `Btn::OnLive`), then a 232 px sidebar on surface_2: status block (dot, status line, address in mono
  caption), 32 px nav rows (hover surface_3 at 60%, selected surface_3, 2 px primary bar sliding via
  `motion::toward`), counts via `tabular` in text_3; "Add a device" and "Disconnect everyone" at the bottom.
- Update banner leaves the top of every page: `updates::home_row` (same labels) on Home.
- Home: live hero (device, file, app, elapsed via `tabular`, Stop -> `stop_stream`), else status hero
  ("Not reachable yet" with reason + Network link when no interface); setup checklist (network found,
  folder shared, device paired, start at sign-in; each with one action; "You're set up" + Dismiss,
  state in `PageStates`, not persisted); tiles (shares, devices online/total, last activity); recent
  activity (5).
- `shot.rs`: add "home", "home-live", "home-first-run" (16 shots, 32 PNGs); update `tests/ui_smoke.rs`
  and the smoke tests that assume Shares is first.
- Accept: `cargo test -p gander-host --lib ui::pages::home ui::shot ui::smoke`;
  `cargo run -p gander-host -- --ui-smoke --ui-out target/ui-shots --ui-no-native` exit 0, 32 PNGs.

## H5 Page restyles (wave 2)

- `ui/pages/{shares,devices,activity,network,settings}.rs`: H2 `page_header`, `section`, `card`,
  `setting_row`; three `ComboBox` -> `dropdown`; Shares paths mono caption with `middle_ellipsis`,
  32 px matrix rows, `empty_state`; Devices glyph tile, dot + label, mono network, text-danger Revoke
  (labels kept); platform-aware copy ("the same as Windows" only on Windows).
- Accept: every existing `pages/*` test passes unchanged.

## H6 Tray flyout, toasts, pill (wave 3)

- `ui/overlays.rs`, `app.rs` (`draw_toasts`, `draw_flyout`, `draw_pill`), `shot.rs` sizes.
- Flyout 320, e3, r10, per-device rows (no new controller methods: use existing stop/kill paths),
  "Open Gander" footer, fade + 8 px rise. Toasts sized from content (no fixed `TOAST_HEIGHT`), e2,
  slide in. Pill: rounded with transparent corners (`clear_color` -> `[0.0;4]` on `Session`),
  breathing live dot.
- Accept: `cargo test -p gander-host --lib ui::shot`; new toast-height test.

## H7 Pairing window (wave 3)

- `ui/pages/add_device.rs`: two columns; QR pure black on white in an r10 card (never tinted);
  manual code large mono groups; request state with Approve/Deny; success state. Labels kept.
- Accept: `pages::add_device` tests and the QR screenshot test pass.

## H8 Renders and docs (serial, last)

- Regenerate `docs/specs/assets/ui/` with `--ui-smoke --ui-no-native`; review against the rulebook
  checklist; CHANGELOG (Unreleased), `docs/context.md`; `cargo xtask docs-check`, `cargo deny check`,
  `cargo xtask notices`; release build size delta recorded (expect <= 2 MiB).

## Risks

- Undecorated windows on XWayland rely on `_NET_WM_MOVERESIZE` (GNOME, KDE fine); WM shadow lost.
- Windows unverifiable here: rounding, Snap layouts, maximise vs taskbar, the SPI read; CI must build it.
- QR stays pure black/white; never tint or fade it.
- `raster.rs` skips `PaintCallback`: paint everything with the painter.
- No idle repaint: tweens repaint only while running; breathing only while live content is visible.
