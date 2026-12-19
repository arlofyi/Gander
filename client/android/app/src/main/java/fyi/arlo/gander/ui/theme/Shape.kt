package fyi.arlo.gander.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp

// Shapes and spacing from docs/design/2026-12-19-slate-and-signal.md sections 3.3 and 3.5: card 16,
// sheet and dialog 28, list tile and thumbnail 12, chip 8, buttons fully rounded.

/** M3 shape scale: extraSmall 8, small 8, medium 12, large 16, extraLarge 28. */
val GanderShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/** Named radii for the components that are not M3 roles. */
object GanderShape {
    val Chip = RoundedCornerShape(8.dp)
    val ChipSmall = RoundedCornerShape(8.dp)
    val Tag = RoundedCornerShape(8.dp)
    val Tile = RoundedCornerShape(12.dp)
    val TileLarge = RoundedCornerShape(16.dp)
    val Banner = RoundedCornerShape(16.dp)
    val Panel = RoundedCornerShape(16.dp)
    val Card = RoundedCornerShape(16.dp)
    val Sheet = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    val Dialog = RoundedCornerShape(28.dp)
    val Key = RoundedCornerShape(12.dp)

    /** Fully rounded: buttons, the stream toolbar, status pills. */
    val Pill = RoundedCornerShape(percent = 50)
}

/** The 4 dp grid. Screen gutters are 16 dp on a phone and 24 dp on a tablet; touch targets at least 48 dp. */
object GanderSpacing {
    val XXS = 2.dp
    val XS = 4.dp
    val S = 8.dp
    val M = 12.dp
    val L = 16.dp
    val Gutter = 16.dp
    val GutterTablet = 24.dp
    val XL = 24.dp
    val XXL = 32.dp
    val TouchTarget = 48.dp
    val RowMinHeight = 64.dp

    /** Settings, Storage and About rows: 56 dp. */
    val Row56 = 56.dp

    /** Content width of the phone layouts when they are shown on a tablet. */
    val ReadableMaxWidth = 600.dp

    /** Width of the folder pane in the two-pane browser: Medium windows (600 to 839 dp wide). */
    val ListPaneMedium = 360.dp

    /** Width of the folder pane in the two-pane browser: Expanded windows (840 dp and wider). */
    val ListPaneExpanded = 400.dp

    /** The detail pane never gets narrower than this; below it the browser stays one pane. */
    val DetailPaneMin = 280.dp

    /** Width of the tablet navigation rail: wide enough for "Downloads" and "Computers" at the label size. */
    val RailWidth = 96.dp
}
