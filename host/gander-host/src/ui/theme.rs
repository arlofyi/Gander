// SPDX-License-Identifier: Apache-2.0
//! The Gander design system on egui (docs/design/2026-12-19-slate-and-signal.md, sections 3 and
//! 4): the colour tokens of both themes, the type scale, the egui `Visuals` and `Spacing` built
//! from them, and the light / dark / system choice.
//!
//! # Slate and Signal
//!
//! Neutral slate everywhere, teal (`accent`) for focus, links, progress and information, and
//! orange (`live`) only while someone is looking: live sessions, the being-viewed pill, the live
//! dot. Selection and defaults use ink (`primary`) and tone (`surface_3`), never orange. Depth is
//! tone plus a hairline: `bg` is the window, `surface_1` cards and dialogs, `surface_2` the
//! sidebar and inputs, `surface_3` the pressed and selected states.
//!
//! # Fonts
//!
//! Inter (Regular, Medium, SemiBold) and JetBrains Mono NL (Regular, Medium) are embedded in the
//! binary (`assets/fonts/`, SIL OFL 1.1, notices ship with the host); nothing is read from the
//! system. egui's own bundled fonts stay behind them as the fallback for glyphs they lack. egui
//! cannot pick the weight of a font, so each static weight is its own family: Proportional
//! (Regular), [`medium`], [`semibold`], Monospace (Regular) and [`mono_medium`]. Inter's digits
//! are proportional and egui cannot switch on `tnum`, so columns of figures use
//! `widgets::tabular`.

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontFamily, FontId, RichText, Stroke};

/// The owner's theme setting (Settings, Theme).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeChoice {
    /// Follow the Windows light / dark setting.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ThemeChoice {
    /// Every choice, in the order the dropdown lists them.
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    /// What the dropdown shows.
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "Use system setting",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
        }
    }

    /// The stored form.
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        }
    }

    /// Parses the stored form; anything unknown is `System`.
    pub fn parse(text: &str) -> Self {
        match text.trim() {
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        }
    }

    fn preference(self) -> egui::ThemePreference {
        match self {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        }
    }
}

/// The colour tokens of one theme (spec section 3.1; same names as the Android client).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Whether this is the dark theme.
    pub dark: bool,
    /// Window and page background, title bar.
    pub bg: Color32,
    /// Cards, dialogs, the flyout.
    pub surface_1: Color32,
    /// Sidebar, inputs, hover.
    pub surface_2: Color32,
    /// Pressed, selected row, chips, tonal buttons.
    pub surface_3: Color32,
    /// Hairlines (decorative).
    pub line: Color32,
    /// Control edges: at least 3:1 against `bg`, `surface_1` and `surface_2` (WCAG 1.4.11).
    pub outline: Color32,
    /// Titles and body text.
    pub text_1: Color32,
    /// Secondary text.
    pub text_2: Color32,
    /// Metadata and captions; the floor for text.
    pub text_3: Color32,
    /// Filled buttons, switches on, selection marks (ink, never orange).
    pub primary: Color32,
    /// Text on `primary` (and on `danger` fills).
    pub on_primary: Color32,
    /// Focus ring, links, progress, information (teal).
    pub accent: Color32,
    /// Info banners, selected-nav tint.
    pub accent_container: Color32,
    /// Someone is looking: live fill (the live dot, the viewing pill, the live band).
    pub live: Color32,
    /// Text on a `live` fill. Never white.
    pub on_live: Color32,
    /// Orange as text (16 px semibold or larger, or on `surface_1`).
    pub live_text: Color32,
    /// Live banner background.
    pub live_container: Color32,
    /// Online, verified.
    pub success: Color32,
    /// Relayed, caution.
    pub warning: Color32,
    /// Refused, error, destructive.
    pub danger: Color32,
    /// Banner background, success.
    pub success_c: Color32,
    /// Banner background, warning.
    pub warning_c: Color32,
    /// Banner background, danger.
    pub danger_c: Color32,
    /// Behind dialogs and sheets.
    pub scrim: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// `rgb` at `alpha` (0-255), premultiplied as egui wants it.
const fn rgba(hex: u32, alpha: u8) -> Color32 {
    let r = (hex >> 16) as u8;
    let g = (hex >> 8) as u8;
    let b = hex as u8;
    Color32::from_rgba_premultiplied(premul(r, alpha), premul(g, alpha), premul(b, alpha), alpha)
}

const fn premul(c: u8, alpha: u8) -> u8 {
    ((c as u32 * alpha as u32 + 127) / 255) as u8
}

/// The light theme.
pub const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xf4f6f7),
    surface_1: rgb(0xffffff),
    surface_2: rgb(0xeef1f3),
    surface_3: rgb(0xe3e8eb),
    line: rgb(0xd5dce0),
    outline: rgb(0x7b8990),
    text_1: rgb(0x142026),
    text_2: rgb(0x4a5a63),
    text_3: rgb(0x61707a),
    primary: rgb(0x1d2a30),
    on_primary: rgb(0xffffff),
    accent: rgb(0x23708a),
    accent_container: rgb(0xdcecf1),
    live: rgb(0xe2682a),
    on_live: rgb(0x142026),
    live_text: rgb(0xc2501a),
    live_container: rgb(0xfbe3d6),
    success: rgb(0x1f7a4d),
    warning: rgb(0x8a5a00),
    danger: rgb(0xc4312b),
    success_c: rgb(0xdcefe4),
    warning_c: rgb(0xf6e9c8),
    danger_c: rgb(0xf9dedc),
    scrim: rgba(0x0e1417, 102),
};

/// The dark theme.
pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x0e1417),
    surface_1: rgb(0x151d21),
    surface_2: rgb(0x1b2529),
    surface_3: rgb(0x233035),
    line: rgb(0x2a373d),
    outline: rgb(0x607178),
    text_1: rgb(0xe8eef0),
    text_2: rgb(0xa9b6bc),
    text_3: rgb(0x7d8b92),
    primary: rgb(0xe8eef0),
    on_primary: rgb(0x0e1417),
    accent: rgb(0x6cb7cf),
    accent_container: rgb(0x16323b),
    live: rgb(0xf07a3a),
    on_live: rgb(0x0e1417),
    live_text: rgb(0xf07a3a),
    live_container: rgb(0x3a2114),
    success: rgb(0x4cc38a),
    warning: rgb(0xe0a43a),
    danger: rgb(0xf2736b),
    success_c: rgb(0x173326),
    warning_c: rgb(0x3a2e12),
    danger_c: rgb(0x3d1c1a),
    scrim: rgba(0x000000, 153),
};

/// The palette of the theme `ui` is drawn in.
pub fn pal(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// The palette of the theme `ctx` is drawn in.
pub fn pal_ctx(ctx: &egui::Context) -> &'static Palette {
    if ctx.style().visuals.dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// The scrim behind a host dialog. The token (`scrim`, 40 % in the light theme) is the Android
/// sheet's; a dialog over a busy desktop page needs more: the page behind must recede, and at
/// 40 % a light page stayed almost as bright as the dialog. Dark keeps its 60 %.
pub fn dialog_scrim(p: &Palette) -> Color32 {
    if p.dark { p.scrim } else { rgba(0x0e1417, 150) }
}

/// `a` mixed toward `b` by `t` (0..1), in gamma space like the CSS `color-mix` of the mockups.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

// ---- type scale (spec 3.2, desktop column) ----

/// Page titles: 28/34, semibold, tracking -0.02em.
pub const DISPLAY: f32 = 28.0;
/// Dialog and section titles: 17/24, semibold, tracking -0.01em.
pub const TITLE: f32 = 17.0;
/// Group headings, device names: 14/20, semibold.
pub const HEADING: f32 = 14.0;
/// Everything else: 13/20, regular (medium for [`body_strong`]).
pub const BODY: f32 = 13.0;
/// Button text, table headers, descriptions: 12/16, medium, tracking +0.01em.
pub const LABEL: f32 = 12.0;
/// Metadata and small notes: 11/14, medium, tracking +0.02em.
pub const CAPTION: f32 = 11.0;
/// Paths, sizes, addresses (JetBrains Mono): 12/16, regular.
pub const MONO: f32 = 12.0;
/// The pairing code (JetBrains Mono): 28.
pub const CODE: f32 = 28.0;

const MEDIUM: &str = "gander-medium";
const SEMIBOLD: &str = "gander-semibold";
const MONO_MEDIUM: &str = "gander-mono-medium";
const INSTALLED: &str = "gander-fonts-installed";

/// The named family where fonts were installed ([`install`]), else `fallback` (tests run on a
/// bare context, and egui panics on an unknown family).
fn named_family(ctx: &egui::Context, name: &str, fallback: FontFamily) -> FontFamily {
    let installed = ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::new(INSTALLED))
            .unwrap_or(false)
    });
    if installed {
        FontFamily::Name(name.into())
    } else {
        fallback
    }
}

/// The medium (500) family where it was installed, else the regular one.
pub fn medium(ctx: &egui::Context) -> FontFamily {
    named_family(ctx, MEDIUM, FontFamily::Proportional)
}

/// The semibold (600) family where it was installed, else the regular one.
pub fn semibold(ctx: &egui::Context) -> FontFamily {
    named_family(ctx, SEMIBOLD, FontFamily::Proportional)
}

/// The medium monospace family where it was installed, else the regular monospace one.
pub fn mono_medium(ctx: &egui::Context) -> FontFamily {
    named_family(ctx, MONO_MEDIUM, FontFamily::Monospace)
}

/// Semibold text of `size` in `color`.
pub fn semi(ui: &egui::Ui, text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, semibold(ui.ctx())))
        .color(color)
}

/// Regular text of `size` in `color`.
pub fn text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).size(size).color(color)
}

/// Monospace text of `size` in `color` (JetBrains Mono).
pub fn mono_at(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Monospace))
        .color(color)
}

/// One row of the type scale: family, size, line height and tracking (in em).
struct Role {
    family: FontFamily,
    size: f32,
    line: f32,
    tracking_em: f32,
}

impl Role {
    fn rich(&self, text: impl Into<String>) -> RichText {
        RichText::new(text)
            .font(FontId::new(self.size, self.family.clone()))
            .extra_letter_spacing(self.tracking_em * self.size)
            .line_height(Some(self.line))
    }
}

fn role(ctx: &egui::Context, which: Scale) -> Role {
    let (family, size, line, tracking_em) = match which {
        Scale::Display => (semibold(ctx), DISPLAY, 34.0, -0.02),
        Scale::Title => (semibold(ctx), TITLE, 24.0, -0.01),
        Scale::Heading => (semibold(ctx), HEADING, 20.0, 0.0),
        Scale::Body => (FontFamily::Proportional, BODY, 20.0, 0.0),
        Scale::BodyStrong => (medium(ctx), BODY, 20.0, 0.0),
        Scale::Label => (medium(ctx), LABEL, 16.0, 0.01),
        Scale::Caption => (medium(ctx), CAPTION, 14.0, 0.02),
        Scale::Mono => (FontFamily::Monospace, MONO, 16.0, 0.0),
    };
    Role {
        family,
        size,
        line,
        tracking_em,
    }
}

#[derive(Clone, Copy)]
enum Scale {
    Display,
    Title,
    Heading,
    Body,
    BodyStrong,
    Label,
    Caption,
    Mono,
}

/// Display (28/34, semibold, -0.02em). The colour is the widget's own; chain `.color(..)`.
pub fn display(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Display).rich(text)
}

/// Title (17/24, semibold, -0.01em).
pub fn title(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Title).rich(text)
}

/// Heading (14/20, semibold).
pub fn heading(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Heading).rich(text)
}

/// Body (13/20, regular).
pub fn body(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Body).rich(text)
}

/// Body strong (13/20, medium).
pub fn body_strong(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::BodyStrong).rich(text)
}

/// Label (12/16, medium, +0.01em).
pub fn label(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Label).rich(text)
}

/// Caption (11/14, medium, +0.02em).
pub fn caption(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Caption).rich(text)
}

/// Mono (12/16, JetBrains Mono regular).
pub fn mono(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    role(ui.ctx(), Scale::Mono).rich(text)
}

// ---- bundled fonts ----

const INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const JBM_REGULAR: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMonoNL-Regular.ttf");
const JBM_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMonoNL-Medium.ttf");

fn font_definitions() -> egui::FontDefinitions {
    let mut defs = egui::FontDefinitions::default();
    let fallback_prop = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let fallback_mono = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in [
        ("inter-regular", INTER_REGULAR),
        ("inter-medium", INTER_MEDIUM),
        ("inter-semibold", INTER_SEMIBOLD),
        ("jetbrains-mono-regular", JBM_REGULAR),
        ("jetbrains-mono-medium", JBM_MEDIUM),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    // The bundled font first, egui's own fonts behind it for the glyphs it lacks.
    let chain = |first: &str, behind: &[String]| {
        let mut family = vec![first.to_owned()];
        family.extend(behind.iter().cloned());
        family
    };
    defs.families.insert(
        FontFamily::Proportional,
        chain("inter-regular", &fallback_prop),
    );
    defs.families.insert(
        FontFamily::Monospace,
        chain("jetbrains-mono-regular", &fallback_mono),
    );
    defs.families.insert(
        FontFamily::Name(MEDIUM.into()),
        chain("inter-medium", &fallback_prop),
    );
    defs.families.insert(
        FontFamily::Name(SEMIBOLD.into()),
        chain("inter-semibold", &fallback_prop),
    );
    defs.families.insert(
        FontFamily::Name(MONO_MEDIUM.into()),
        chain("jetbrains-mono-medium", &fallback_mono),
    );
    defs
}

/// Fonts and both themes' styles; the theme choice stays as it is. Call once per context.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(INSTALLED), true));
    ctx.style_mut_of(egui::Theme::Light, |s| style(s, &LIGHT));
    ctx.style_mut_of(egui::Theme::Dark, |s| style(s, &DARK));
}

/// [`install`] and follow the system theme (the default before the setting is read).
pub fn apply(ctx: &egui::Context) {
    install(ctx);
    set_choice(ctx, ThemeChoice::System);
}

/// Applies the owner's theme choice.
pub fn set_choice(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(choice.preference());
}

/// The shadow of a resting card, spec 3.4 level e1. Dark themes show depth by tone only, so none.
pub fn shadow_e1(p: &Palette) -> egui::Shadow {
    if p.dark {
        egui::Shadow::NONE
    } else {
        egui::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: rgba(0x142026, 15),
        }
    }
}

/// The shadow of a raised surface (menus, dropdowns, toasts), spec 3.4 level e2. egui draws one
/// shadow and cannot shrink it with a negative spread, so the second layer of the spec is folded
/// into one slightly softer layer.
pub fn shadow_e2(p: &Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: if p.dark {
            rgba(0x000000, 115)
        } else {
            rgba(0x142026, 20)
        },
    }
}

/// The shadow of an overlay (flyout, dialogs), spec 3.4 level e3.
pub fn shadow_e3(p: &Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: if p.dark {
            rgba(0x000000, 140)
        } else {
            rgba(0x142026, 30)
        },
    }
}

fn style(s: &mut egui::Style, p: &Palette) {
    use egui::{FontFamily as F, TextStyle as T};
    s.text_styles = [
        (T::Small, FontId::new(CAPTION, F::Proportional)),
        (T::Body, FontId::new(BODY, F::Proportional)),
        (T::Button, FontId::new(BODY, F::Proportional)),
        (T::Heading, FontId::new(HEADING, F::Name(SEMIBOLD.into()))),
        (T::Monospace, FontId::new(MONO, F::Monospace)),
    ]
    .into();
    let sp = &mut s.spacing;
    sp.item_spacing = egui::vec2(8.0, 8.0);
    sp.button_padding = egui::vec2(12.0, 6.0);
    sp.interact_size.y = 32.0;
    sp.menu_margin = egui::Margin::same(4);
    sp.window_margin = egui::Margin::same(16);
    sp.combo_width = 160.0;

    let v = &mut s.visuals;
    *v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = p.dark;
    v.override_text_color = None;
    v.weak_text_color = Some(p.text_2);
    v.panel_fill = p.bg;
    v.window_fill = p.surface_1;
    v.faint_bg_color = p.surface_2;
    v.extreme_bg_color = p.surface_2;
    v.text_edit_bg_color = Some(p.surface_2);
    v.code_bg_color = p.surface_2;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = shadow_e3(p);
    v.popup_shadow = shadow_e2(p);
    v.striped = false;
    v.button_frame = true;
    // Text selection and the focus edge of a text field: information, so teal.
    v.selection.bg_fill = p.accent_container;
    v.selection.stroke = Stroke::new(2.0_f32, p.accent);

    let hovered = p.surface_2;
    let pressed = p.surface_3;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface_1;
    w.noninteractive.weak_bg_fill = p.surface_1;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_1);
    w.noninteractive.corner_radius = CornerRadius::same(8);
    for (st, fill) in [
        (&mut w.inactive, p.surface_1),
        (&mut w.hovered, hovered),
        (&mut w.active, pressed),
        (&mut w.open, hovered),
    ] {
        st.bg_fill = fill;
        st.weak_bg_fill = fill;
        st.bg_stroke = Stroke::new(1.0_f32, p.outline);
        st.fg_stroke = Stroke::new(1.0_f32, p.text_1);
        st.corner_radius = CornerRadius::same(8);
        st.expansion = 0.0;
    }
    w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(p.outline, p.text_1, 0.25));
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
}

// ---- tones, used by the older helpers and by format-level code ----

/// How a notice is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Informational (ink, not blue).
    Info,
    /// All good.
    Ok,
    /// Needs attention, nothing is broken.
    Warn,
    /// Something is wrong or a security-relevant action needs care.
    Bad,
}

/// Text colour of a tone.
pub fn color(dark_mode: bool, tone: Tone) -> Color32 {
    let p = if dark_mode { &DARK } else { &LIGHT };
    match tone {
        Tone::Info => p.text_1,
        Tone::Ok => p.success,
        Tone::Warn => p.warning,
        Tone::Bad => p.danger,
    }
}

/// Text in a tone's colour.
pub fn toned(ui: &egui::Ui, tone: Tone, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(color(ui.visuals().dark_mode, tone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_dims_its_page_more_than_the_sheet_token_does_in_the_light_theme() {
        assert!(dialog_scrim(&LIGHT).a() > LIGHT.scrim.a());
        assert_eq!(dialog_scrim(&DARK), DARK.scrim);
    }

    #[test]
    fn theme_choices_round_trip() {
        for c in ThemeChoice::ALL {
            assert_eq!(ThemeChoice::parse(c.as_str()), c);
        }
        assert_eq!(ThemeChoice::parse("purple"), ThemeChoice::System);
    }

    #[test]
    fn install_sets_both_themes_from_the_tokens() {
        let ctx = egui::Context::default();
        install(&ctx);
        set_choice(&ctx, ThemeChoice::Dark);
        let v = ctx.style().visuals.clone();
        assert_eq!(v.panel_fill, DARK.bg);
        assert_eq!(v.window_fill, DARK.surface_1);
        assert_eq!(v.extreme_bg_color, DARK.surface_2);
        assert_eq!(v.text_edit_bg_color, Some(DARK.surface_2));
        assert_eq!(v.hyperlink_color, DARK.accent, "links are teal, not orange");
        assert_eq!(v.selection.stroke.color, DARK.accent);
        set_choice(&ctx, ThemeChoice::Light);
        let style = ctx.style();
        assert_eq!(style.visuals.panel_fill, LIGHT.bg);
        assert_eq!(style.visuals.window_fill, LIGHT.surface_1);
        assert_eq!(style.visuals.window_corner_radius, CornerRadius::same(12));
        assert_eq!(style.visuals.menu_corner_radius, CornerRadius::same(10));
        assert_eq!(
            style.visuals.widgets.inactive.corner_radius,
            CornerRadius::same(8)
        );
        assert_eq!(style.spacing.item_spacing, egui::vec2(8.0, 8.0));
        assert_eq!(style.spacing.interact_size.y, 32.0);
        // The overlay shadow is deeper than the menu one.
        assert!(style.visuals.window_shadow.blur > style.visuals.popup_shadow.blur);
        assert_eq!(semibold(&ctx), FontFamily::Name(SEMIBOLD.into()));
        assert_eq!(medium(&ctx), FontFamily::Name(MEDIUM.into()));
        assert_eq!(mono_medium(&ctx), FontFamily::Name(MONO_MEDIUM.into()));
        // A bare context has no named families: fall back to the regular ones.
        let bare = egui::Context::default();
        assert_eq!(semibold(&bare), FontFamily::Proportional);
        assert_eq!(medium(&bare), FontFamily::Proportional);
        assert_eq!(mono_medium(&bare), FontFamily::Monospace);
    }

    /// The text width of `text` in `family` at 20 px, after a real pass with the fonts installed.
    fn width_of(ctx: &egui::Context, family: &FontFamily, text: &str) -> f32 {
        let mut width = 0.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            width = ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    text.to_owned(),
                    FontId::new(20.0, family.clone()),
                    Color32::WHITE,
                )
                .size()
                .x
            });
        });
        width
    }

    #[test]
    fn bundled_fonts_have_all_weights() {
        let defs = font_definitions();
        // Every embedded file is a TrueType font (the 0x00010000 magic), none is empty.
        for (name, bytes) in [
            ("inter-regular", INTER_REGULAR),
            ("inter-medium", INTER_MEDIUM),
            ("inter-semibold", INTER_SEMIBOLD),
            ("jetbrains-mono-regular", JBM_REGULAR),
            ("jetbrains-mono-medium", JBM_MEDIUM),
        ] {
            assert!(bytes.len() > 100_000, "{name} is {} bytes", bytes.len());
            assert_eq!(&bytes[..4], &[0, 1, 0, 0], "{name} is not a TrueType font");
            assert!(
                defs.font_data.contains_key(name),
                "{name} is not registered"
            );
        }
        // Each family leads with its own weight and keeps egui's fonts behind it.
        for (family, first) in [
            (FontFamily::Proportional, "inter-regular"),
            (FontFamily::Name(MEDIUM.into()), "inter-medium"),
            (FontFamily::Name(SEMIBOLD.into()), "inter-semibold"),
            (FontFamily::Monospace, "jetbrains-mono-regular"),
            (
                FontFamily::Name(MONO_MEDIUM.into()),
                "jetbrains-mono-medium",
            ),
        ] {
            let fonts = defs
                .families
                .get(&family)
                .unwrap_or_else(|| panic!("{family:?}"));
            assert_eq!(fonts[0], first, "{family:?}");
            assert!(fonts.len() > 1, "{family:?} lost its fallback fonts");
        }
        // The weights really are different fonts: Inter gets wider as it gets heavier.
        let ctx = egui::Context::default();
        install(&ctx);
        let sample = "Gander shares your files";
        let regular = width_of(&ctx, &FontFamily::Proportional, sample);
        let medium_w = width_of(&ctx, &medium(&ctx), sample);
        let semi_w = width_of(&ctx, &semibold(&ctx), sample);
        assert!(
            regular < medium_w && medium_w < semi_w,
            "{regular} < {medium_w} < {semi_w}"
        );
        // JetBrains Mono is 600/1000 em wide in every weight: 4 glyphs at 20 px are 48 px.
        for family in [FontFamily::Monospace, mono_medium(&ctx)] {
            let w = width_of(&ctx, &family, "iiWW");
            assert!((w - 48.0).abs() < 0.5, "{family:?}: {w}");
        }
    }

    #[test]
    fn type_helpers_follow_the_scale() {
        let ctx = egui::Context::default();
        install(&ctx);
        for (which, size, line, family) in [
            (Scale::Display, DISPLAY, 34.0, semibold(&ctx)),
            (Scale::Title, TITLE, 24.0, semibold(&ctx)),
            (Scale::Heading, HEADING, 20.0, semibold(&ctx)),
            (Scale::Body, BODY, 20.0, FontFamily::Proportional),
            (Scale::BodyStrong, BODY, 20.0, medium(&ctx)),
            (Scale::Label, LABEL, 16.0, medium(&ctx)),
            (Scale::Caption, CAPTION, 14.0, medium(&ctx)),
            (Scale::Mono, MONO, 16.0, FontFamily::Monospace),
        ] {
            let r = role(&ctx, which);
            assert_eq!((r.size, r.line, &r.family), (size, line, &family));
        }
        // The scale of spec 3.2 and no inline sizes outside it.
        assert_eq!(
            [DISPLAY, TITLE, HEADING, BODY, LABEL, CAPTION, MONO, CODE],
            [28.0, 17.0, 14.0, 13.0, 12.0, 11.0, 12.0, 28.0]
        );
        // Big headings tighten, small labels open up.
        assert!(role(&ctx, Scale::Display).tracking_em < 0.0);
        assert!(role(&ctx, Scale::Caption).tracking_em > 0.0);
    }

    /// WCAG 2.x contrast ratio of two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f64 {
        fn lum(c: Color32) -> f64 {
            let lin = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.039_28 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        }
        let (hi, lo) = (lum(a).max(lum(b)), lum(a).min(lum(b)));
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn contrast_of_text_tokens() {
        // The spec's table (3.1) lists the ratios rounded to one decimal; allow that rounding.
        let at_least = |what: &str, fg: Color32, bg: Color32, spec: f64| {
            let got = contrast(fg, bg);
            assert!(got >= spec - 0.05, "{what}: {got:.2} < {spec}");
        };
        for (p, name, text, secondary, floor, accent, primary, danger) in [
            (&LIGHT, "light", 15.3, 6.6, 4.7, 5.2, 14.7, 5.1),
            (&DARK, "dark", 15.8, 8.9, 5.3, 8.2, 15.8, 6.6),
        ] {
            at_least(&format!("{name} text_1"), p.text_1, p.bg, text);
            at_least(&format!("{name} text_2"), p.text_2, p.bg, secondary);
            at_least(&format!("{name} text_3 (the floor)"), p.text_3, p.bg, floor);
            at_least(&format!("{name} accent"), p.accent, p.bg, accent);
            at_least(
                &format!("{name} on_primary"),
                p.on_primary,
                p.primary,
                primary,
            );
            at_least(&format!("{name} danger"), p.danger, p.bg, danger);
            // Everything text-like stays above 4.5:1 on the page and on cards.
            for (what, c) in [
                ("text_1", p.text_1),
                ("text_2", p.text_2),
                ("text_3", p.text_3),
                ("accent", p.accent),
                ("success", p.success),
                ("warning", p.warning),
                ("danger", p.danger),
            ] {
                for (on, bg) in [("bg", p.bg), ("surface_1", p.surface_1)] {
                    let got = contrast(c, bg);
                    assert!(got >= 4.5, "{name} {what} on {on}: {got:.2}");
                }
            }
        }
        // Orange as text is for surface_1 in light (4.7) and for the page in dark.
        at_least(
            "light live_text on surface_1",
            LIGHT.live_text,
            LIGHT.surface_1,
            4.7,
        );
        at_least("dark live_text on bg", DARK.live_text, DARK.bg, 6.6);
        // Ink on the live fill, never white.
        at_least("light on_live", LIGHT.on_live, LIGHT.live, 4.5);
        at_least("dark on_live", DARK.on_live, DARK.live, 6.7);
        // Banner text stays readable on its container.
        for p in [&LIGHT, &DARK] {
            for (fg, bg) in [
                (p.text_1, p.live_container),
                (p.text_1, p.accent_container),
                (p.text_1, p.success_c),
                (p.text_1, p.warning_c),
                (p.text_1, p.danger_c),
            ] {
                assert!(contrast(fg, bg) >= 7.0, "{fg:?} on {bg:?}");
            }
        }
    }

    #[test]
    fn control_edges_reach_3_to_1_on_every_surface_they_sit_on() {
        // WCAG 1.4.11: the edge of a control, a switch track or a field is 3:1 against what is
        // around it, which is the page, a card or (for fields) the `surface_2` fill. The
        // hairline `line` is decorative and exempt.
        for (p, name) in [(&LIGHT, "light"), (&DARK, "dark")] {
            for (on, bg) in [
                ("bg", p.bg),
                ("surface_1", p.surface_1),
                ("surface_2", p.surface_2),
            ] {
                let got = contrast(p.outline, bg);
                assert!(got >= 3.0, "{name} outline on {on}: {got:.2} < 3.0");
            }
        }
    }

    #[test]
    fn orange_is_only_the_live_family() {
        // The accent is teal and the live family orange: red clearly above blue only in live.
        for p in [&LIGHT, &DARK] {
            for c in [p.live, p.live_text] {
                assert!(
                    i32::from(c.r()) > i32::from(c.b()) + 60,
                    "{c:?} is not orange"
                );
            }
            for c in [p.accent, p.accent_container, p.primary, p.surface_3] {
                assert!(
                    i32::from(c.r()) <= i32::from(c.b()) + 20,
                    "{c:?} reads as orange or red"
                );
            }
        }
    }

    #[test]
    fn mix_moves_toward_the_second_colour() {
        let m = mix(
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(200, 100, 0),
            0.5,
        );
        assert_eq!(m, Color32::from_rgb(100, 50, 0));
    }
}
