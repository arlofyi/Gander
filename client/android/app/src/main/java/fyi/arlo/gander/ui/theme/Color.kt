package fyi.arlo.gander.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

// Design tokens from docs/design/2026-12-19-slate-and-signal.md section 3.1. Same names in both
// themes, only the values change.

/** The brand colours (section 3.1). The beak is the same in both themes. */
object Brand {
    val SlateInk = Color(0xFF1D2A30)
    val GreylagBeak = Color(0xFFE2682A)
    val Paper = Color(0xFFF4F2EC)
}

/**
 * Every Gander token for one theme. [live] (orange) is reserved for "someone is looking": the
 * live dot, a live session banner, Stream when chosen. Focus, links, progress and info use
 * [accent] (teal); selection and defaults use ink and tone ([primary], [surface3]).
 */
@Immutable
data class GanderColors(
    val bg: Color,
    /** Spec `surface-1`: cards, sheets, dialogs. */
    val surface: Color,
    val surface2: Color,
    val surface3: Color,
    val line: Color,
    val outline: Color,
    val text: Color,
    val text2: Color,
    val text3: Color,
    val primary: Color,
    val onPrimary: Color,
    /** Teal: focus ring, links, progress, info. Passes 4.5:1 as text on [bg] in both themes. */
    val accent: Color,
    val accentContainer: Color,
    val onAccentContainer: Color,
    /** Orange fill: live dot, the being-viewed banner, Stream when chosen. Never selection. */
    val live: Color,
    /** Ink on a [live] fill (4.9:1 light, 6.7:1 dark). Never white. */
    val onLive: Color,
    /** Orange as text: semibold 16 sp and larger, or on [surface]; always this, never [live]. */
    val liveText: Color,
    val liveContainer: Color,
    val onLiveContainer: Color,
    val ok: Color,
    val warn: Color,
    val bad: Color,
    /** Fill of destructive buttons. */
    val danger: Color,
    val onDanger: Color,
    val okContainer: Color,
    val warnContainer: Color,
    val badContainer: Color,
    val scrim: Color,
    val isDark: Boolean,
)

// Slate & Signal, docs/design/2026-12-19-slate-and-signal.md section 3.1. Contrast ratios are in
// that table and checked by ContrastTest; do not change a value here without re-checking them.
val LightGanderColors = GanderColors(
    bg = Color(0xFFF4F6F7),
    surface = Color(0xFFFFFFFF),
    surface2 = Color(0xFFEEF1F3),
    surface3 = Color(0xFFE3E8EB),
    line = Color(0xFFD5DCE0),
    // Spec value #8A979E measures 2.77:1 on bg; this is the lightest slate that holds 3:1 on bg and surface-2.
    outline = Color(0xFF7B8990),
    text = Color(0xFF142026),
    text2 = Color(0xFF4A5A63),
    text3 = Color(0xFF61707A),
    primary = Color(0xFF1D2A30),
    onPrimary = Color(0xFFFFFFFF),
    accent = Color(0xFF23708A),
    accentContainer = Color(0xFFDCECF1),
    onAccentContainer = Color(0xFF142026),
    live = Color(0xFFE2682A),
    // Spec value #1D2A30 measures 4.38:1 on live, under the 4.5:1 of normal text; text-1 gives 4.94:1.
    onLive = Color(0xFF142026),
    liveText = Color(0xFFC2501A),
    liveContainer = Color(0xFFFBE3D6),
    onLiveContainer = Color(0xFF142026),
    ok = Color(0xFF1F7A4D),
    warn = Color(0xFF8A5A00),
    bad = Color(0xFFC4312B),
    danger = Color(0xFFC4312B),
    onDanger = Color(0xFFFFFFFF),
    okContainer = Color(0xFFDCEFE2),
    warnContainer = Color(0xFFF6E7C4),
    badContainer = Color(0xFFF9DEDC),
    // Ink at 40 %.
    scrim = Color(0x660E1417),
    isDark = false,
)

val DarkGanderColors = GanderColors(
    bg = Color(0xFF0E1417),
    surface = Color(0xFF151D21),
    surface2 = Color(0xFF1B2529),
    surface3 = Color(0xFF233035),
    line = Color(0xFF2A373D),
    outline = Color(0xFF56656C),
    text = Color(0xFFE8EEF0),
    text2 = Color(0xFFA9B6BC),
    text3 = Color(0xFF7D8B92),
    primary = Color(0xFFE8EEF0),
    onPrimary = Color(0xFF0E1417),
    accent = Color(0xFF6CB7CF),
    accentContainer = Color(0xFF16323B),
    onAccentContainer = Color(0xFFE8EEF0),
    live = Color(0xFFF07A3A),
    onLive = Color(0xFF0E1417),
    liveText = Color(0xFFF07A3A),
    liveContainer = Color(0xFF3A2114),
    onLiveContainer = Color(0xFFE8EEF0),
    ok = Color(0xFF4CC38A),
    warn = Color(0xFFE0A43A),
    bad = Color(0xFFF2736B),
    danger = Color(0xFFF2736B),
    onDanger = Color(0xFF0E1417),
    okContainer = Color(0xFF1F3A2A),
    warnContainer = Color(0xFF3D3012),
    badContainer = Color(0xFF4A1D1A),
    // Black at 60 %.
    scrim = Color(0x99000000),
    isDark = true,
)

/** Colours of the immersive (always dark) viewers: preview pages, image, video and the camera. */
object Immersive {
    val Background = Color(0xFF0B0E0F)
    val Content = Color(0xFFE9EEEE)
    val ContentMuted = Color(0xFFB9C4C6)
    val StreamBackdrop = Color(0xFF1A1F21)
}
