package fyi.arlo.gander.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

/** The banner tones (design document section 8): neutral info, warn, bad, ok and live. */
enum class BannerTone { INFO, WARN, BAD, OK, LIVE }

/** Container, rule and icon colours of a [BannerTone]. Text is always `text`. */
data class BannerColors(val container: Color, val content: Color, val icon: Color, val rule: Color?)

@Composable
fun BannerTone.colors(): BannerColors {
    val c = GanderTheme.colors
    return when (this) {
        BannerTone.INFO -> BannerColors(c.surface2, c.text, c.text2, null)
        BannerTone.WARN -> BannerColors(c.warnContainer, c.text, c.warn, c.warn)
        BannerTone.BAD -> BannerColors(c.badContainer, c.text, c.bad, c.bad)
        BannerTone.OK -> BannerColors(c.okContainer, c.text, c.ok, null)
        BannerTone.LIVE -> BannerColors(c.liveContainer, c.text, c.liveText, c.live)
    }
}

/** The tone's default icon; banners always pair colour with an icon and a sentence. */
fun BannerTone.defaultIcon(): ImageVector = when (this) {
    BannerTone.INFO -> GanderIcons.Info
    BannerTone.WARN -> GanderIcons.Warn
    BannerTone.BAD -> GanderIcons.Error
    BannerTone.OK -> GanderIcons.Ok
    BannerTone.LIVE -> GanderIcons.Stream
}

/**
 * A tinted container with a short, rounded 3 dp rule in the status colour (warn, bad and live) set in from
 * the left edge, an icon, and a sentence. The rule is inset from the top, bottom and left so it stays a
 * straight bar inside the card's 16 dp corners (a full-height line is cut into a curve by the clip).
 * [content] is the body below the optional bold [title]; actions ([BannerAction]) go there too.
 */
@Composable
fun Banner(
    tone: BannerTone,
    modifier: Modifier = Modifier,
    icon: ImageVector = tone.defaultIcon(),
    title: String? = null,
    containerColor: Color? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = tone.colors()
    val rule = colors.rule
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(GanderShape.Banner)
            .background(containerColor ?: colors.container)
            .drawBehind {
                if (rule != null) {
                    val w = 3.dp.toPx()
                    val x = 8.dp.toPx() + w / 2f
                    val inset = 12.dp.toPx()
                    if (size.height > 2 * inset) {
                        drawLine(rule, Offset(x, inset), Offset(x, size.height - inset), strokeWidth = w, cap = StrokeCap.Round)
                    }
                }
            }
            .padding(start = if (rule != null) 20.dp else 16.dp, end = 16.dp, top = 12.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(icon, contentDescription = null, tint = colors.icon, modifier = Modifier.padding(top = 1.dp).size(22.dp))
        CompositionLocalProvider(LocalContentColor provides colors.content) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                if (title != null) {
                    Text(title, style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold))
                }
                content()
            }
        }
    }
}

/** A banner with a plain sentence. */
@Composable
fun Banner(
    tone: BannerTone,
    text: String,
    modifier: Modifier = Modifier,
    icon: ImageVector = tone.defaultIcon(),
    title: String? = null,
    containerColor: Color? = null,
) {
    Banner(tone = tone, modifier = modifier, icon = icon, title = title, containerColor = containerColor) {
        Text(text, style = MaterialTheme.typography.bodyMedium)
    }
}

/**
 * A text action at the foot of a banner ("Retry"). Its label starts on the same left edge as the sentence
 * above it: the button keeps its 12 dp of padding (and with it the 48 dp touch target), and the whole
 * button is moved left by that padding, into the banner's own margin.
 */
@Composable
fun BannerAction(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    TextButton(
        onClick = onClick,
        modifier = modifier.offset(x = (-12).dp),
        contentPadding = PaddingValues(horizontal = 12.dp),
    ) {
        Text(text, color = GanderTheme.colors.text, fontWeight = FontWeight.SemiBold)
    }
}
