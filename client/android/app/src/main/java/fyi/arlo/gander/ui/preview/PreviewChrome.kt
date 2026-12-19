package fyi.arlo.gander.ui.preview

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.composed
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import fyi.arlo.gander.ui.common.controlTimeoutMillis
import fyi.arlo.gander.ui.common.rememberTouchExploration
import fyi.arlo.gander.ui.navigation.rememberSharedThumbModifier
import fyi.arlo.gander.ui.theme.GanderTheme
import kotlinx.coroutines.delay

// The viewers open from a thumbnail and keep out of the picture's way (design document 5.2): the
// cached thumbnail is the first frame and the element that flies in from the browser, and the top
// and bottom bars fade out after a few seconds and come back with a tap. Both are switched on by
// `PreviewDestination` only: a viewer drawn on its own (the instrumented tests) keeps its bars.

/** True where the bars of an immersive viewer may fade out by themselves (set by `PreviewDestination`). */
val LocalPreviewChromeAutoHide = staticCompositionLocalOf { false }

/** What a viewer opens with: the thumbnail the browser drew, shared under [sharedKey]. */
@Stable
class PreviewHeroSpec(val sharedKey: String, val bitmap: ImageBitmap) {
    /** False once the viewer is on a page that is not the one the thumbnail shows. */
    var visible by mutableStateOf(true)
}

val LocalPreviewHero = compositionLocalOf<PreviewHeroSpec?> { null }

/** Base of the idle time before the bars fade (the platform may lengthen it for accessibility services). */
private const val CHROME_HIDE_MILLIS = 3_000L

/** Whether the bars are showing; [interactions] restarts the idle timer. */
@Stable
class PreviewChromeState {
    var visible by mutableStateOf(true)
        private set
    var interactions by mutableIntStateOf(0)
        private set

    fun toggle() {
        visible = !visible
        interactions++
    }

    internal fun show() {
        visible = true
    }

    internal fun hide() {
        visible = false
    }
}

/**
 * The bars' visibility; with [autoHide] they fade out after the idle time and a tap on the picture, or
 * on the empty place where a bar was, brings them back. They stay while touch exploration (TalkBack) is
 * on, and come back at once if it is turned on while they are hidden.
 */
@Composable
fun rememberPreviewChrome(autoHide: Boolean): PreviewChromeState {
    val state = remember { PreviewChromeState() }
    val context = LocalContext.current
    val exploring = rememberTouchExploration()
    if (autoHide) {
        LaunchedEffect(state.visible, state.interactions, exploring) {
            if (exploring) {
                state.show()
            } else if (state.visible) {
                delay(controlTimeoutMillis(context, CHROME_HIDE_MILLIS))
                state.hide()
            }
        }
    }
    return state
}

/**
 * Fades a bar with [state]. While it is hidden it takes no touches, so a tap that wakes the bars cannot
 * also press a button in them; the tap itself is not lost: a plain tap on a hidden bar brings the bars
 * back, as a tap on the picture does.
 */
fun Modifier.chromeFade(state: PreviewChromeState): Modifier = composed {
    val alpha by animateFloatAsState(
        targetValue = if (state.visible) 1f else 0f,
        animationSpec = GanderTheme.motion.defaultEffectsSpec(),
        label = "preview-chrome",
    )
    graphicsLayer { this.alpha = alpha }.then(
        if (state.visible) {
            Modifier
        } else {
            Modifier
                .onPlainTap { state.toggle() }
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
                        }
                    }
                }
        },
    )
}

/**
 * Calls [onTap] for a single short touch that did not move, without consuming anything: the zoom,
 * pager and player underneath see every touch as before. It looks at the touch before they do.
 */
fun Modifier.onPlainTap(onTap: () -> Unit): Modifier = composed {
    val slop = LocalViewConfiguration.current.touchSlop
    pointerInput(onTap) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            var moved = false
            var up = false
            while (!up) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                if (event.changes.size > 1) moved = true
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if ((change.position - down.position).getDistance() > slop) moved = true
                if (change.changedToUpIgnoreConsumed()) up = true
            }
            if (up && !moved) onTap()
        }
    }
}

/**
 * The thumbnail as the viewer's first frame, under the viewer's own content: it is the shared
 * element the browser's tile grows into, drawn at the picture's own proportions so the tile's crop
 * opens up to exactly where the real picture will be. The viewer draws over it once its picture has
 * loaded.
 */
@Composable
internal fun PreviewHero(spec: PreviewHeroSpec, modifier: Modifier = Modifier) {
    if (!spec.visible) return
    val shared = rememberSharedThumbModifier(spec.sharedKey)
    val ratio = spec.bitmap.width.toFloat() / spec.bitmap.height.coerceAtLeast(1)
    BoxWithConstraints(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        val narrower = maxWidth.value / maxHeight.value < ratio
        Image(
            bitmap = spec.bitmap,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .then(shared)
                .then(if (narrower) Modifier.fillMaxWidth() else Modifier.fillMaxHeight())
                .aspectRatio(ratio),
        )
    }
}
