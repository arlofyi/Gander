package fyi.arlo.gander.ui.filesheet

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.core.data.actions.FileAction
import fyi.arlo.gander.ui.components.ActionNote
import fyi.arlo.gander.ui.components.Tag
import fyi.arlo.gander.ui.components.WorkRail
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

/**
 * One of the three Preview / Fetch / Stream choices of the file sheet: a radio row that says which
 * device does the work. Three looks that cannot be mistaken for each other:
 *
 * - an available row rests on `surface-1` with a hairline;
 * - the chosen row is the `surface-3` tint with a 2 dp ink edge and expands to show the work rail;
 * - an unavailable row is sunk to the `bg` colour with a dashed hairline, its title in `text-3` and a
 *   greyed radio, and keeps its [notes] (the reason, in `text-2`: never dimmed by alpha, so it stays
 *   readable) in place. It cannot be chosen.
 *
 * The "Suggested" [suggestedTag] is ink, never orange; orange is kept for the run button when Stream
 * is chosen.
 *
 * It is a single accessibility node (`Role.RadioButton`, selected, enabled), so TalkBack reads the
 * title, the hint and why a row is off together.
 */
@Composable
internal fun ModeOptionRow(
    title: String,
    icon: ImageVector,
    mode: FileAction,
    selected: Boolean,
    enabled: Boolean,
    onSelect: () -> Unit,
    modifier: Modifier = Modifier,
    suggestedTag: String? = null,
    hint: String? = null,
    notes: List<ActionNote> = emptyList(),
    railCaption: String? = null,
) {
    val c = GanderTheme.colors
    val motion = GanderTheme.motion
    val chosen = selected && enabled
    val container by animateColorAsState(
        targetValue = when {
            !enabled -> c.bg
            chosen -> c.surface3
            else -> c.surface
        },
        animationSpec = motion.fastEffectsSpec(),
        label = "option-container",
    )
    val edge by animateColorAsState(
        targetValue = when {
            chosen -> c.primary
            enabled -> c.line
            else -> Color.Transparent
        },
        animationSpec = motion.fastEffectsSpec(),
        label = "option-edge",
    )
    val dash = c.outline
    val titleColor = if (enabled) c.text else c.text3
    // text-3 is 4.1:1 on surface-3, so the chosen row's detail and rail caption step up to text-2.
    val detailColor = if (enabled) c.text2 else c.text3
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(GanderShape.Panel)
            .background(container)
            .border(if (chosen) 2.dp else 1.dp, edge, GanderShape.Panel)
            .then(if (enabled) Modifier else Modifier.dashedEdge(dash, GanderShape.Panel))
            .selectable(selected = chosen, enabled = enabled, role = Role.RadioButton, onClick = onSelect)
            .padding(start = 14.dp, end = 14.dp, top = 14.dp, bottom = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(GanderShape.Tile)
                .background(
                    when {
                        !enabled -> Color.Transparent
                        chosen -> c.surface
                        else -> c.surface2
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.text else c.text3, modifier = Modifier.size(24.dp))
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(
                modifier = Modifier.padding(top = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    color = titleColor,
                )
                if (suggestedTag != null && enabled) Tag(suggestedTag)
                Spacer(Modifier.weight(1f))
                // The radio sits on the title line so the hint below can use the full text width.
                RadioMark(selected = chosen, enabled = enabled)
            }
            if (hint != null) {
                Text(
                    text = hint,
                    style = MaterialTheme.typography.bodyMedium,
                    color = detailColor,
                )
            }
            notes.forEach { note ->
                Row(
                    modifier = Modifier.padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    val noteColor = if (enabled) c.text else c.text2
                    Icon(note.icon, contentDescription = null, tint = noteColor, modifier = Modifier.padding(top = 3.dp).size(16.dp))
                    Text(text = note.text, style = MaterialTheme.typography.bodyMedium, color = noteColor)
                }
            }
            if (railCaption != null) {
                AnimatedVisibility(
                    visible = chosen,
                    enter = expandVertically(motion.fastSpatialSpec()) + fadeIn(motion.fastEffectsSpec()),
                    exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
                ) {
                    WorkRail(
                        mode = mode,
                        caption = railCaption,
                        captionColor = c.text2,
                        singleLine = false,
                        modifier = Modifier.padding(top = 8.dp),
                    )
                }
            }
        }
    }
}

/** A 1 dp dashed hairline around [shape], drawn inside the bounds so a clip does not cut it. */
private fun Modifier.dashedEdge(color: Color, shape: CornerBasedShape): Modifier = drawBehind {
    val width = 1.dp.toPx()
    val inset = width / 2f
    val radius = (shape.topStart.toPx(size, this) - inset).coerceAtLeast(0f)
    drawRoundRect(
        color = color,
        topLeft = Offset(inset, inset),
        size = Size(size.width - width, size.height - width),
        cornerRadius = CornerRadius(radius, radius),
        style = Stroke(width = width, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 4.dp.toPx()))),
    )
}

/** The 24 dp radio at the end of a row: a ring, and an ink dot that springs in when chosen. */
@Composable
private fun RadioMark(selected: Boolean, enabled: Boolean, modifier: Modifier = Modifier) {
    val c = GanderTheme.colors
    val ring by animateColorAsState(
        targetValue = when {
            !enabled -> c.line
            selected -> c.primary
            else -> c.outline
        },
        animationSpec = GanderTheme.motion.fastEffectsSpec(),
        label = "radio-ring",
    )
    val dot by animateFloatAsState(
        targetValue = if (selected) 1f else 0f,
        animationSpec = GanderTheme.motion.fastSpatialSpec(),
        label = "radio-dot",
    )
    val ink = c.primary
    Canvas(modifier = modifier.size(24.dp)) {
        drawCircle(ring, radius = 10.dp.toPx(), style = Stroke(width = 2.dp.toPx()))
        if (dot > 0f) drawCircle(ink, radius = (5.dp.toPx() * dot).coerceAtLeast(0f))
    }
}
