package fyi.arlo.gander.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.components.RowDivider
import fyi.arlo.gander.ui.shell.screenGutter
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderSpacing
import fyi.arlo.gander.ui.theme.GanderTheme

// The grouped list of Settings, Storage and About (design document 5.3): a Label header in `text-3`
// over a `surface-1` card of 56 dp rows with hairlines between them. The card sits 16 dp (24 dp from Medium width) from the
// screen edge and the row text 16 dp inside it, so the header starts at the same 32 dp as the row
// titles: one left edge down the whole page.

/** Space from the card's edge to its row text. */
internal val RowInset = 16.dp

/** Start of a header and of the row text under it, measured from the screen edge. */
private val HeaderInset = GanderSpacing.Gutter + RowInset

/**
 * A section: [title] (Label, `text-3`) above a card holding [content] (rows and [GroupDivider]s) and an
 * optional [footer] sentence under the card. [trailing] sits at the header's end (a "Clear" action).
 */
@Composable
internal fun SettingsGroup(
    modifier: Modifier = Modifier,
    title: String? = null,
    footer: String? = null,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(modifier = modifier.fillMaxWidth().padding(horizontal = screenGutter(), vertical = 8.dp)) {
        if (title != null) GroupHeader(title, trailing)
        Surface(shape = GanderShape.Card, color = GanderTheme.colors.surface, modifier = Modifier.fillMaxWidth()) {
            Column(content = content)
        }
        if (footer != null) {
            Text(
                text = footer,
                style = MaterialTheme.typography.bodySmall,
                color = GanderTheme.colors.text3,
                modifier = Modifier.padding(start = RowInset, end = RowInset, top = 8.dp),
            )
        }
    }
}

/** The Label header of a group, on the same left edge as the row titles below it. */
@Composable
internal fun GroupHeader(title: String, trailing: (@Composable () -> Unit)? = null) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 40.dp)
            .padding(start = RowInset),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = GanderTheme.type.section,
            color = GanderTheme.colors.text3,
            modifier = Modifier.weight(1f),
        )
        trailing?.invoke()
    }
}

/** The hairline between two rows of a group, inset to the row text. */
@Composable
internal fun GroupDivider() = RowDivider(inset = RowInset)

/**
 * One row of a group: at least 56 dp, a [title] with an optional [supporting] line in `text-3`, an
 * optional [leading] icon and a [trailing] slot (chevron, value, switch). With [onClick] the whole row
 * is a button; with [onToggle] it is a switch row (the [Switch] inside only draws the state), so
 * TalkBack finds one stop per row. A row that is not [enabled] stays visible at half strength.
 */
@Composable
internal fun SettingsRow(
    title: String,
    modifier: Modifier = Modifier,
    supporting: String? = null,
    leadingIcon: ImageVector? = null,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    enabled: Boolean = true,
    checked: Boolean? = null,
    onToggle: ((Boolean) -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    val c = GanderTheme.colors
    val interaction = when {
        checked != null && onToggle != null ->
            Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onToggle)
        onClick != null -> Modifier.clickable(enabled = enabled, role = Role.Button, onClick = onClick)
        else -> Modifier
    }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .then(interaction)
            .heightIn(min = GanderSpacing.Row56)
            .padding(horizontal = RowInset, vertical = 10.dp)
            .alpha(if (enabled) 1f else 0.5f),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
        } else if (leadingIcon != null) {
            Icon(leadingIcon, contentDescription = null, tint = c.text2, modifier = Modifier.size(24.dp))
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = c.text)
            if (supporting != null) {
                Text(supporting, style = MaterialTheme.typography.labelLarge, color = c.text3)
            }
        }
        if (checked != null && onToggle != null) {
            Switch(
                checked = checked,
                onCheckedChange = null,
                enabled = enabled,
                colors = SwitchDefaults.colors(
                    checkedTrackColor = c.primary,
                    checkedThumbColor = c.onPrimary,
                    uncheckedTrackColor = c.surface3,
                    uncheckedThumbColor = c.outline,
                    uncheckedBorderColor = c.outline,
                ),
            )
        } else {
            trailing?.invoke()
        }
    }
}

/** The chevron of a row that opens another screen. */
@Composable
internal fun RowChevron() {
    Icon(GanderIcons.Chevron, contentDescription = null, tint = GanderTheme.colors.text3)
}
