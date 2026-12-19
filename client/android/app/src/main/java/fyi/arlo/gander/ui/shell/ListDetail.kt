package fyi.arlo.gander.ui.shell

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.ui.theme.GanderSpacing
import fyi.arlo.gander.ui.theme.GanderTheme

/** Width of the list pane: 360 dp from Medium width, 400 dp from Expanded. */
fun listPaneWidth(width: WindowWidthSizeClass): Dp =
    if (width == WindowWidthSizeClass.Expanded) GanderSpacing.ListPaneExpanded else GanderSpacing.ListPaneMedium

/**
 * Whether a window [windowWidthDp] wide has room for the two panes: the content beside the rail must
 * hold the list pane, the 1 dp line and a detail pane of at least [GanderSpacing.DetailPaneMin]. A
 * tablet in portrait (800 dp) does; a small tablet at the bottom of the Medium range (600 dp) does
 * not and keeps the one-pane browser with the file sheet.
 */
fun listDetailFits(windowWidthDp: Int, width: WindowWidthSizeClass): Boolean {
    val content = windowWidthDp.dp - GanderSpacing.RailWidth
    return content >= listPaneWidth(width) + 1.dp + GanderSpacing.DetailPaneMin
}

/** True when this window shows the list and the detail pane side by side. */
@Composable
fun isTwoPane(): Boolean =
    isTabletLayout() && listDetailFits(LocalConfiguration.current.screenWidthDp, LocalWindowWidthClass.current)

/**
 * The tablet's list-detail layout (design document 10.2, screen 35): a fixed-width list pane, a
 * 1 dp line, and the detail pane on `surface`. A hand-rolled `Row` rather than
 * `ListDetailPaneScaffold`: the detail pane always shows (owner decision), so no pane navigation
 * is needed, and it avoids the material3-adaptive dependency. What the detail pane shows changes
 * with a transition of its own (the caller animates it), so the list never moves.
 */
@Composable
fun ListDetailLayout(
    list: @Composable () -> Unit,
    detail: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    listWidth: Dp = listPaneWidth(LocalWindowWidthClass.current),
) {
    Row(modifier = modifier.fillMaxSize()) {
        Box(Modifier.width(listWidth).fillMaxHeight()) { list() }
        Box(Modifier.width(1.dp).fillMaxHeight().background(GanderTheme.colors.line))
        Box(
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .background(GanderTheme.colors.surface),
        ) { detail() }
    }
}
