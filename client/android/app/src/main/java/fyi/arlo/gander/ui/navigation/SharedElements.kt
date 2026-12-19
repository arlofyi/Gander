package fyi.arlo.gander.ui.navigation

import androidx.compose.animation.AnimatedContentScope
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.navigation.NamedNavArgument
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

// The thumbnail that grows into its preview (design document 5.2): the tile of a file in the
// browser and the first frame of the viewer are one shared element, keyed by the file. The
// `SharedTransitionLayout` wraps the NavHost; each destination that takes part publishes its own
// `AnimatedVisibilityScope`. Where either is missing (a screen drawn on its own, a test) the
// modifier does nothing, so every screen still draws the same without a navigation host.

/** The scope of the `SharedTransitionLayout` around the navigation host, or null outside one. */
@OptIn(ExperimentalSharedTransitionApi::class)
val LocalSharedTransitionScope = staticCompositionLocalOf<SharedTransitionScope?> { null }

/** The enter/exit scope of the destination being drawn, or null outside a [sharedComposable]. */
val LocalNavVisibilityScope = staticCompositionLocalOf<AnimatedVisibilityScope?> { null }

/** Which cached thumbnails the browser has drawn, so the viewer can open with the same picture. */
val LocalThumbHandoff = staticCompositionLocalOf<ThumbHandoff?> { null }

/** The shared-element key of the thumbnail of a file: the same string in the browser and the viewer. */
fun thumbSharedKey(hostId: String, shareId: String, path: String): String = "thumb:$hostId:$shareId:$path"

/**
 * Remembers, per shared-element key, the memory-cache key of the thumbnail the browser drew for it.
 * The viewer looks the picture up in Coil's memory cache by that key and shows it as its first frame.
 * Bounded; only keys, never bytes, never a token.
 */
class ThumbHandoff(private val capacity: Int = 128) {
    private val keys = LinkedHashMap<String, String>()

    @Synchronized
    fun note(sharedKey: String, cacheKey: String) {
        keys.remove(sharedKey)
        keys[sharedKey] = cacheKey
        while (keys.size > capacity) keys.remove(keys.keys.first())
    }

    @Synchronized
    fun cacheKeyFor(sharedKey: String): String? = keys[sharedKey]
}

/**
 * The shared-element modifier for [key] (tile radius 12 while it flies), or a plain [Modifier] when
 * [key] is null or there is no shared transition around. Springs from the motion scheme, which snap
 * with reduced motion.
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun rememberSharedThumbModifier(key: String?): Modifier {
    val shared = LocalSharedTransitionScope.current
    val visibility = LocalNavVisibilityScope.current
    if (key == null || shared == null || visibility == null) return Modifier
    val motion = GanderTheme.motion
    with(shared) {
        return Modifier.sharedElement(
            sharedContentState = rememberSharedContentState(key),
            animatedVisibilityScope = visibility,
            boundsTransform = { _, _ -> motion.defaultSpatialSpec<Rect>() },
            clipInOverlayDuringTransition = OverlayClip(GanderShape.Tile),
        )
    }
}

/** `composable` whose content can take part in shared-element transitions ([LocalNavVisibilityScope]). */
fun NavGraphBuilder.sharedComposable(
    route: String,
    arguments: List<NamedNavArgument> = emptyList(),
    content: @Composable AnimatedContentScope.(NavBackStackEntry) -> Unit,
) {
    composable(route, arguments) { entry ->
        CompositionLocalProvider(LocalNavVisibilityScope provides this) { content(entry) }
    }
}
