package fyi.arlo.gander.ui.components

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.theme.GanderTheme
import fyi.arlo.gander.ui.theme.isReducedMotion

/**
 * What a status dot says. Status is never colour alone (design document 3.4): each kind is drawn
 * with its own shape (filled dot, hollow ring, dot with a halo) and always sits next to a word.
 */
enum class StatusKind {
    /** Filled `ok` dot: online, verified. */
    ONLINE,

    /** Hollow ring in muted text: offline, not reached. */
    OFFLINE,

    /** Filled `warn` dot: relayed, metered, needs attention. */
    WARN,

    /** Filled `bad` dot: refused, revoked. */
    BAD,

    /** Hollow ring, muted: checking. */
    CHECKING,

    /** Orange dot with a halo that breathes (still with reduced motion): something is looking right now. */
    LIVE,
}

@Composable
fun StatusKind.color(): Color {
    val c = GanderTheme.colors
    return when (this) {
        StatusKind.ONLINE -> c.ok
        StatusKind.OFFLINE, StatusKind.CHECKING -> c.text3
        StatusKind.WARN -> c.warn
        StatusKind.BAD -> c.bad
        StatusKind.LIVE -> c.liveText
    }
}

/**
 * The 8 dp dot of a status line; decorative (the word next to it carries the meaning). The live dot's
 * halo breathes: it swells and settles over 2.4 s, the one thing in the app that loops (design document
 * 3.6). With reduced motion the halo is the same size and does not move.
 */
@Composable
fun StatusDot(kind: StatusKind, modifier: Modifier = Modifier, size: Dp = 8.dp) {
    val c = GanderTheme.colors
    val color = if (kind == StatusKind.LIVE) c.live else kind.color()
    val halo = size + 6.dp
    // 0 to 1 and back every 2.4 s; a fixed middle value when it must not move (and for every other kind, unused).
    val breath: State<Float> = if (kind == StatusKind.LIVE && !isReducedMotion()) {
        rememberInfiniteTransition(label = "live-halo").animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(HALO_HALF_CYCLE_MS, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "live-halo-breath",
        )
    } else {
        remember { mutableFloatStateOf(0.5f) }
    }
    Canvas(modifier = modifier.size(if (kind == StatusKind.LIVE) halo else size)) {
        val r = size.toPx() / 2f
        val center = Offset(this.size.width / 2f, this.size.height / 2f)
        when (kind) {
            StatusKind.OFFLINE, StatusKind.CHECKING -> {
                val w = 2.dp.toPx()
                drawCircle(color, r - w / 2f, center, style = Stroke(width = w))
            }
            StatusKind.LIVE -> {
                val t = breath.value
                // Between 2 and 3.5 dp out from the dot, and between 18 % and 38 % of its colour.
                drawCircle(color.copy(alpha = 0.18f + 0.2f * t), r + (2f + 1.5f * t).dp.toPx(), center)
                drawCircle(color, r, center)
            }
            else -> drawCircle(color, r, center)
        }
    }
}

/** Half of the live halo's 2.4 s breath: out for 1.2 s, back for 1.2 s. */
private const val HALO_HALF_CYCLE_MS = 1_200

/** A dot plus a word in the status colour: "Online", "Offline", "Relayed", "Private network: connected". */
@Composable
fun StatusLine(
    kind: StatusKind,
    text: String,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.bodyMedium,
) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StatusDot(kind)
        Text(text, style = style, color = kind.color(), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** The LIVE label: orange dot with a halo and bold `live-text` ("LIVE · 02:41"). */
@Composable
fun LiveIndicator(text: String, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StatusDot(StatusKind.LIVE)
        Text(
            text = text,
            style = GanderTheme.type.captionNumeric.copy(fontWeight = FontWeight.SemiBold),
            color = GanderTheme.colors.liveText,
            maxLines = 1,
        )
    }
}
