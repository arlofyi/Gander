package fyi.arlo.gander.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import kotlin.math.pow
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The contrast floors of the token table (docs/design/2026-12-19-slate-and-signal.md section 3.1),
 * as WCAG 2.x ratios computed from the ARGB values, in both themes. A token change that drops a
 * pair under its floor fails here, not in a review.
 */
class ContrastTest {
    private val themes = listOf("light" to LightGanderColors, "dark" to DarkGanderColors)

    private fun channel(value: Int): Double {
        val v = value / 255.0
        return if (v <= 0.03928) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
    }

    private fun luminance(color: Color): Double {
        val argb = color.toArgb()
        return 0.2126 * channel(argb shr 16 and 0xFF) + 0.7152 * channel(argb shr 8 and 0xFF) + 0.0722 * channel(argb and 0xFF)
    }

    private fun ratio(a: Color, b: Color): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (maxOf(la, lb) + 0.05) / (minOf(la, lb) + 0.05)
    }

    private fun check(theme: String, name: String, foreground: Color, background: Color, floor: Double) {
        val actual = ratio(foreground, background)
        assertTrue("$theme: $name is %.2f:1, needs at least $floor:1".format(actual), actual >= floor)
    }

    @Test
    fun textColoursReadOnTheBackground() {
        for ((theme, c) in themes) {
            check(theme, "text-1 on bg", c.text, c.bg, 4.5)
            check(theme, "text-2 on bg", c.text2, c.bg, 4.5)
            check(theme, "text-3 on bg", c.text3, c.bg, 4.5)
        }
    }

    @Test
    fun accentAndSemanticColoursReadAsTextOnTheBackground() {
        for ((theme, c) in themes) {
            check(theme, "accent on bg", c.accent, c.bg, 4.5)
            check(theme, "ok on bg", c.ok, c.bg, 4.5)
            check(theme, "warn on bg", c.warn, c.bg, 4.5)
            check(theme, "bad on bg", c.bad, c.bg, 4.5)
            check(theme, "danger on bg", c.danger, c.bg, 4.5)
        }
    }

    @Test
    fun liveFillCarriesInkNeverWhite() {
        for ((theme, c) in themes) {
            check(theme, "on-live on live", c.onLive, c.live, 4.5)
        }
    }

    @Test
    fun liveTextReadsOnTheCardSurface() {
        for ((theme, c) in themes) {
            check(theme, "live-text on surface-1", c.liveText, c.surface, 4.5)
        }
    }

    @Test
    fun filledControlsReadTheirLabels() {
        for ((theme, c) in themes) {
            check(theme, "on-primary on primary", c.onPrimary, c.primary, 4.5)
            check(theme, "on-danger on danger", c.onDanger, c.danger, 4.5)
            check(theme, "text on accent-container", c.onAccentContainer, c.accentContainer, 4.5)
            check(theme, "text on live-container", c.onLiveContainer, c.liveContainer, 4.5)
            check(theme, "text on surface-3", c.text, c.surface3, 4.5)
        }
    }

    @Test
    fun controlEdgesAreVisible() {
        for ((theme, c) in themes) {
            check(theme, "outline on bg", c.outline, c.bg, 3.0)
            check(theme, "accent (focus ring) on surface-1", c.accent, c.surface, 3.0)
        }
    }
}
