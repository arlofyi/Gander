package fyi.arlo.gander.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme
import fyi.arlo.gander.ui.theme.isReducedMotion
import kotlinx.coroutines.delay

// Loading placeholders (design document 5.2, rulebook 23 and 35): a skeleton that matches the final
// layout, shown only when loading takes longer than ~300 ms, and the single loading signal of a
// screen. The shimmer is one of the very few repeating animations; with reduced motion it is a
// still, flat placeholder.

/** How long a load must take before its skeleton appears at all. */
const val SKELETON_DELAY_MILLIS: Long = 300L

private const val SHIMMER_MILLIS = 1400

/**
 * One grey placeholder shape (a line of text, a thumbnail tile) with a soft highlight sweeping
 * across it. With reduced motion ([isReducedMotion]) the fill stays still, nothing loops.
 */
@Composable
fun Shimmer(modifier: Modifier = Modifier, shape: Shape = RoundedCornerShape(6.dp)) {
    val c = GanderTheme.colors
    val sweep: State<Float>? = if (isReducedMotion()) {
        null
    } else {
        rememberInfiniteTransition(label = "shimmer").animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(SHIMMER_MILLIS, easing = LinearEasing), RepeatMode.Restart),
            label = "shimmer-progress",
        )
    }
    val highlight = c.surface.copy(alpha = if (c.isDark) 0.35f else 0.7f)
    Box(
        modifier = modifier
            .clip(shape)
            .background(c.surface3)
            .then(if (sweep == null) Modifier else Modifier.drawWithContent {
                drawContent()
                // A band 60 % of the width travels from before the left edge to past the right one.
                val band = size.width * 0.6f
                val start = -band + (size.width + band) * sweep.value
                drawRect(
                    brush = Brush.linearGradient(
                        colors = listOf(highlight.copy(alpha = 0f), highlight, highlight.copy(alpha = 0f)),
                        start = Offset(start, 0f),
                        end = Offset(start + band, 0f),
                    ),
                )
            }),
    )
}

/** A placeholder for one file row: a 40 dp tile and two lines, 64 dp tall like the real row. */
@Composable
fun SkeletonRow(modifier: Modifier = Modifier, titleWidth: Dp = 180.dp, detailWidth: Dp = 110.dp) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = GanderRowMinHeight)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Shimmer(Modifier.size(40.dp), GanderShape.Tile)
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Shimmer(Modifier.width(titleWidth).height(14.dp))
            Shimmer(Modifier.width(detailWidth).height(10.dp))
        }
    }
}

private val GanderRowMinHeight = 64.dp

/**
 * Shows [content] (a skeleton) only once [delayMillis] have passed since this composable entered
 * the composition, then fades it in. A load that finishes sooner never flashes a placeholder. The
 * skeleton is hidden from accessibility; the screen announces its own loading state.
 */
@Composable
fun DelayedSkeleton(
    modifier: Modifier = Modifier,
    delayMillis: Long = SKELETON_DELAY_MILLIS,
    content: @Composable () -> Unit,
) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(delayMillis) {
        delay(delayMillis)
        visible = true
    }
    AnimatedVisibility(
        visible = visible,
        modifier = modifier.clearAndSetSemantics { },
        enter = fadeIn(GanderTheme.motion.defaultEffectsSpec()),
    ) {
        content()
    }
}
