# Host UI audit (2026-12-19)

Read-only audit of `host/gander-host/src/ui/**` before the new visual direction. Renders made with
`cargo run -p gander-host -- --ui-smoke --ui-no-native` on Linux.

## How it is built

- egui/eframe 0.33.3 (glow), egui_kittest 0.33, tray-icon 0.26.1 on Windows; Linux tray is
  libappindicator on a GTK thread (`ui/tray/linux.rs`), windows via XWayland (`ui/mod.rs` `linux_backend`).
- Windows exist only during a session: each session is `run_native(run_and_return)` with a 1x1
  transparent root (`app.rs`), so every open recreates the GL context, fonts and textures.
- Tokens in `theme.rs` (LIGHT/DARK palettes, flat "Mica" layers); type ramp 26/20/14/13/12/52.
- Fonts: nothing bundled. Windows reads Segoe UI, `seguisb.ttf` and Cascadia Mono from the system
  at runtime; on Linux everything falls back to egui's Ubuntu-Light (no real semibold).
- Icons: 25 hand-drawn vector line icons on a 24-unit grid (`glyphs.rs`); Lens mark PNGs (`icons.rs`).
- Widgets: custom Fluent-style in `widgets.rs` (Btn, toggle, check, card, setting_row, infobar,
  page_header, segmented). ComboBoxes are stock egui (`settings.rs`, `shares.rs`).
- Chrome: main and Add-device windows use native decorations; flyout, toasts and the viewing pill
  are borderless always-on-top viewports.
- Motion: none (zero `animate_*` calls). Cursor icons: none.

## Shortfalls, by impact

1. Linux typography is Ubuntu-Light everywhere; the hierarchy collapses.
2. No motion: toggles, hovers, flyout, toasts and page changes snap.
3. No pointer cursor on clickable things.
4. Focus rings only on `Btn`.
5. Native title bar ignores the app theme.
6. Nav hover and selected look the same (`windows.rs`), only the 3 px bar differs.
7. Toast stack clips its last toast: fixed `TOAST_HEIGHT` against variable content.
8. The update consent banner sits above every page title.
9. Stock egui ComboBox with a triangle.
10. Flat, low-contrast surfaces; uniform 6-8 px gaps give no spacing rhythm.
11. Monospace paths truncated mid-word; mono overused in lists.
12. No first-run experience; empty Shares page is a plain text card.
13. Tray flyout: no per-device disconnect, unclear gear, no transition.
14. Windows-only copy on Linux ("the same as Windows").
15. Viewing pill shows square grey corners; the live band is a flat saturated strip.

## Constraints a redesign must respect

- `shot.rs` render checks (pixel counts, theme differs, determinism, QR must stay pure black on white).
- `raster.rs` CPU rasteriser skips paint callbacks: effects drawn with `PaintCallback` do not appear in renders.
- kittest tests in `pages/*.rs` and `widgets.rs` find widgets by accessible label: copy changes
  must update the tests in the same change.
- `theme.rs` unit tests; `cargo xtask icons --check` if `brand/` SVGs change.
- Bundled fonts need their licence text in `deny.toml` / `xtask notices` / `THIRD-PARTY-NOTICES`.
- `[ui] gpu` defaults to the integrated GPU: motion must be cheap and the app must not repaint when idle.
- egui limits: no backdrop blur, no variable-font axes (one static file per weight), rectangular
  clip rects, no built-in middle-ellipsis, all motion hand-driven with repaint requests.
- Windows-only chrome (DWM, Mica) cannot be verified on Linux.
