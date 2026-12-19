package fyi.arlo.gander.ui.components

import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.grid.LazyGridItemScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import fyi.arlo.gander.ui.theme.GanderTheme

// `Modifier.animateItem()` with the app's motion scheme (design document 5.2): items that appear,
// disappear or change place move on the default spatial spring and fade on the effects spec; with
// "Remove animations" they snap and cross-fade in 100 ms. Apply it to every keyed item of a list.

/** Item animations for a keyed item of a lazy list. */
@Composable
fun LazyItemScope.itemMotion(): Modifier {
    val motion = GanderTheme.motion
    return Modifier.animateItem(
        fadeInSpec = motion.defaultEffectsSpec(),
        placementSpec = motion.defaultSpatialSpec(),
        fadeOutSpec = motion.defaultEffectsSpec(),
    )
}

/** Item animations for a keyed item of a lazy grid. */
@Composable
fun LazyGridItemScope.itemMotion(): Modifier {
    val motion = GanderTheme.motion
    return Modifier.animateItem(
        fadeInSpec = motion.defaultEffectsSpec(),
        placementSpec = motion.defaultSpatialSpec(),
        fadeOutSpec = motion.defaultEffectsSpec(),
    )
}
