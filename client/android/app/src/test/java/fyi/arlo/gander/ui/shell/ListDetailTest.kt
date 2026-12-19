package fyi.arlo.gander.ui.shell

import androidx.compose.material3.windowsizeclass.WindowHeightSizeClass
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import fyi.arlo.gander.ui.theme.GanderSpacing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the rail and the two panes appear (design document 5.3: list-detail from Medium width up). */
class ListDetailTest {
    @Test
    fun theTabletLayoutStartsAtMediumWidth() {
        assertFalse(usesTabletLayout(WindowWidthSizeClass.Compact, WindowHeightSizeClass.Expanded))
        assertTrue(usesTabletLayout(WindowWidthSizeClass.Medium, WindowHeightSizeClass.Medium))
        assertTrue(usesTabletLayout(WindowWidthSizeClass.Medium, WindowHeightSizeClass.Expanded))
        assertTrue(usesTabletLayout(WindowWidthSizeClass.Expanded, WindowHeightSizeClass.Medium))
    }

    @Test
    fun aPhoneOnItsSideKeepsThePhoneLayoutAtMediumWidth() {
        // 800 x 360 dp: no room for a rail and two panes.
        assertFalse(usesTabletLayout(WindowWidthSizeClass.Medium, WindowHeightSizeClass.Compact))
        // Expanded widths keep the tablet layout whatever the height (a large phone on its side, as before).
        assertTrue(usesTabletLayout(WindowWidthSizeClass.Expanded, WindowHeightSizeClass.Compact))
    }

    @Test
    fun theListIs360AtMediumAnd400AtExpanded() {
        assertEquals(360f, listPaneWidth(WindowWidthSizeClass.Medium).value, 0f)
        assertEquals(400f, listPaneWidth(WindowWidthSizeClass.Expanded).value, 0f)
    }

    @Test
    fun theDetailPaneKeepsAtLeast280dp() {
        val rail = GanderSpacing.RailWidth.value.toInt()
        // The list, the 1 dp line and 280 dp of detail beside the rail: 88 + 360 + 1 + 280 = 729.
        assertTrue(listDetailFits(rail + 360 + 1 + 280, WindowWidthSizeClass.Medium))
        assertFalse(listDetailFits(rail + 360 + 1 + 279, WindowWidthSizeClass.Medium))
        // A tablet in portrait (800 dp) has the room; the bottom of the Medium range (600 dp) does not.
        assertTrue(listDetailFits(800, WindowWidthSizeClass.Medium))
        assertFalse(listDetailFits(600, WindowWidthSizeClass.Medium))
        // At 840 dp (Expanded) the list is 400 dp and the detail pane still has 351 dp.
        assertTrue(listDetailFits(840, WindowWidthSizeClass.Expanded))
    }
}
