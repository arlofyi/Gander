package fyi.arlo.gander.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.runtime.Immutable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import fyi.arlo.gander.R

// Type scale from docs/design/2026-12-19-slate-and-signal.md section 3.2 (Android column). Inter is
// the sans, JetBrains Mono (the NL cut: no ligatures) the mono; both are bundled in res/font and
// licensed under the SIL OFL 1.1 (texts in assets/licenses). Sizes live here and nowhere else:
// screens and components use the roles below and never write `.sp` themselves.

/** Inter, static weights Regular, Medium and SemiBold. */
val InterFamily = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
)

/** JetBrains Mono NL, static weights Regular and Medium. */
val JetBrainsMonoFamily = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
)

/** OpenType feature that switches Inter's figures to the tabular (fixed-width) set. */
private const val TABULAR_FIGURES = "tnum"

private val Base = Typography()

/** Display: 32/40, semibold, tracking -0.02 em. */
private fun TextStyle.display() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.SemiBold,
    fontSize = 32.sp, lineHeight = 40.sp, letterSpacing = (-0.64).sp,
)

/** Title: 22/28, semibold, tracking -0.01 em. */
private fun TextStyle.title() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.SemiBold,
    fontSize = 22.sp, lineHeight = 28.sp, letterSpacing = (-0.22).sp,
)

/** Heading: 16/24, semibold. */
private fun TextStyle.heading() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.SemiBold,
    fontSize = 16.sp, lineHeight = 24.sp, letterSpacing = 0.sp,
)

/** Body strong: 15/22, medium. */
private fun TextStyle.bodyStrong() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.Medium,
    fontSize = 15.sp, lineHeight = 22.sp, letterSpacing = 0.sp,
)

/** Body: 15/22, regular. */
private fun TextStyle.body() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.Normal,
    fontSize = 15.sp, lineHeight = 22.sp, letterSpacing = 0.sp,
)

/** Label: 13/18, medium, tracking +0.01 em. */
private fun TextStyle.label() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.Medium,
    fontSize = 13.sp, lineHeight = 18.sp, letterSpacing = 0.13.sp,
)

/** Caption: 12/16, medium, tracking +0.02 em. */
private fun TextStyle.caption() = copy(
    fontFamily = InterFamily, fontWeight = FontWeight.Medium,
    fontSize = 12.sp, lineHeight = 16.sp, letterSpacing = 0.24.sp,
)

val GanderMaterialTypography = Typography(
    displayLarge = Base.displayLarge.display(),
    displayMedium = Base.displayMedium.display(),
    displaySmall = Base.displaySmall.display(),
    headlineLarge = Base.headlineLarge.display(),
    headlineMedium = Base.headlineMedium.display(),
    headlineSmall = Base.headlineSmall.title(),
    titleLarge = Base.titleLarge.title(),
    titleMedium = Base.titleMedium.heading(),
    titleSmall = Base.titleSmall.bodyStrong(),
    bodyLarge = Base.bodyLarge.body(),
    bodyMedium = Base.bodyMedium.body(),
    bodySmall = Base.bodySmall.caption(),
    labelLarge = Base.labelLarge.label(),
    labelMedium = Base.labelMedium.label(),
    labelSmall = Base.labelSmall.caption(),
)

/** The styles Material 3 has no role for. */
@Immutable
data class GanderTypography(
    /** The pairing code: groups of three digits, JetBrains Mono Medium 48/56, tabular. */
    val sas: TextStyle,
    /** The smaller code on the "waiting for approval" screen (flow A, identity already checked). */
    val sasSmall: TextStyle,
    /** Paths, the text preview and other monospace content: JetBrains Mono 13/18. */
    val mono: TextStyle,
    /** Section labels above lists ("Shared with this phone"): the Label role. */
    val section: TextStyle,
    /** Tags such as "Suggested": the Caption role. */
    val tag: TextStyle,
    /** Body with tabular figures: sizes, counts and times in running text. */
    val numeric: TextStyle,
    /** Caption with tabular figures: list metadata ("38.2 MB · 14 Dec"). */
    val captionNumeric: TextStyle,
)

val DefaultGanderTypography = GanderTypography(
    sas = Base.bodyLarge.copy(
        fontFamily = JetBrainsMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 48.sp,
        lineHeight = 56.sp,
        letterSpacing = 4.sp,
        fontFeatureSettings = TABULAR_FIGURES,
    ),
    sasSmall = Base.bodyLarge.copy(
        fontFamily = JetBrainsMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 32.sp,
        lineHeight = 40.sp,
        letterSpacing = 3.sp,
        fontFeatureSettings = TABULAR_FIGURES,
    ),
    mono = Base.bodyMedium.copy(
        fontFamily = JetBrainsMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.sp,
    ),
    section = Base.labelMedium.label(),
    tag = Base.labelSmall.caption(),
    numeric = Base.bodyMedium.body().copy(fontFeatureSettings = TABULAR_FIGURES),
    captionNumeric = Base.bodySmall.caption().copy(fontFeatureSettings = TABULAR_FIGURES),
)
