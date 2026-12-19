package fyi.arlo.gander.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

/**
 * The resting card of the design (elevation e1, design document 3.4): `surface-1` at radius 16 on
 * the `bg` page. Light: one layered shadow tinted with the ink and a hairline; dark: the lighter
 * `surface-1` tone and a hairline, no shadow (elevation is tone there). Clickable when [onClick]
 * is set, with a ripple; [content] is laid out inside the card as is, so it brings its own padding.
 */
@Composable
fun CardSurface(
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    shape: Shape = GanderShape.Card,
    content: @Composable () -> Unit,
) {
    val c = GanderTheme.colors
    val ink = Color(0xFF142026)
    val lifted = if (c.isDark) {
        modifier
    } else {
        modifier.shadow(1.dp, shape, ambientColor = ink.copy(alpha = 0.06f), spotColor = ink.copy(alpha = 0.10f))
    }
    val border = BorderStroke(1.dp, c.line.copy(alpha = if (c.isDark) 0.7f else 0.6f))
    if (onClick != null) {
        Surface(onClick = onClick, modifier = lifted, shape = shape, color = c.surface, contentColor = c.text, border = border, content = content)
    } else {
        Surface(modifier = lifted, shape = shape, color = c.surface, contentColor = c.text, border = border, content = content)
    }
}
