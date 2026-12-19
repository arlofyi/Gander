package fyi.arlo.gander.ui.navigation

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.navigation.NavBackStackEntry
import fyi.arlo.gander.ui.shell.shellChrome
import fyi.arlo.gander.ui.theme.GanderDurations
import fyi.arlo.gander.ui.theme.isReducedMotion

// Screen-to-screen motion (design document 5.2, rulebook 29 to 33): depth is a shared axis on X
// (the new screen slides in 30 dp and fades, the old one slides out a little and fades; mirrored
// when going back), switching between the top-level sections is a fade through, and a viewer that
// grows out of a thumbnail only cross-fades so the shared element is the one thing that moves.
// With "Remove animations" every transition is a 100 ms cross-fade.

/** How two screens relate; decides which transition runs between them. */
enum class NavTransitionKind {
    /** Going deeper into one section, or back out of it: slide 30 dp on X and fade. */
    SHARED_AXIS,

    /** Switching between Computers, Downloads and Settings: the old screen fades out, the new one in. */
    FADE_THROUGH,

    /** Into or out of a preview viewer: a plain cross-fade, the thumbnail moves as a shared element. */
    FADE,
}

/** The kind of transition between the screens of two route patterns (`destination.route`). */
fun navTransitionKind(from: String?, to: String?): NavTransitionKind {
    if (isViewerRoute(from) || isViewerRoute(to)) return NavTransitionKind.FADE
    val a = shellChrome(from).selected
    val b = shellChrome(to).selected
    return if (a != null && b != null && a != b) NavTransitionKind.FADE_THROUGH else NavTransitionKind.SHARED_AXIS
}

private fun isViewerRoute(route: String?): Boolean = route?.startsWith("preview/") == true

/** Distances and curves of the navigation transitions. */
object GanderNavMotion {
    /** How far a screen slides on the shared axis. */
    val SlideDistance: Dp = 30.dp

    /** The outgoing screen is gone after this; the incoming one fades in over the rest of the 300 ms. */
    const val FadeOutMillis = 90
    const val FadeInMillis = GanderDurations.Screen - FadeOutMillis

    /** Ease-out (the Material emphasized decelerate curve): things that enter or move settle softly. */
    val Decelerate = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)

    /** The incoming screen of a fade through starts at this scale. */
    const val FadeThroughScale = 0.92f
}

typealias NavEnter = AnimatedContentTransitionScope<NavBackStackEntry>.() -> EnterTransition
typealias NavExit = AnimatedContentTransitionScope<NavBackStackEntry>.() -> ExitTransition

/** The four transitions a `NavHost` takes, built for one reduced-motion setting and slide distance. */
class NavTransitions internal constructor(private val reduced: Boolean, private val slidePx: Int) {
    val enter: NavEnter = { enterFor(navTransitionKind(initialState.destination.route, targetState.destination.route), pop = false) }
    val exit: NavExit = { exitFor(navTransitionKind(initialState.destination.route, targetState.destination.route), pop = false) }
    val popEnter: NavEnter = { enterFor(navTransitionKind(initialState.destination.route, targetState.destination.route), pop = true) }
    val popExit: NavExit = { exitFor(navTransitionKind(initialState.destination.route, targetState.destination.route), pop = true) }

    internal fun enterFor(kind: NavTransitionKind, pop: Boolean): EnterTransition {
        if (reduced) return fadeIn(tween(GanderDurations.Micro))
        val delayedFadeIn = fadeIn(tween(GanderNavMotion.FadeInMillis, GanderNavMotion.FadeOutMillis, GanderNavMotion.Decelerate))
        return when (kind) {
            NavTransitionKind.SHARED_AXIS -> delayedFadeIn + slideInHorizontally(
                tween(GanderDurations.Screen, easing = GanderNavMotion.Decelerate),
            ) { if (pop) -slidePx else slidePx }

            NavTransitionKind.FADE_THROUGH -> delayedFadeIn + scaleIn(
                tween(GanderNavMotion.FadeInMillis, GanderNavMotion.FadeOutMillis, GanderNavMotion.Decelerate),
                initialScale = GanderNavMotion.FadeThroughScale,
            )

            NavTransitionKind.FADE -> fadeIn(tween(GanderDurations.Component, easing = GanderNavMotion.Decelerate))
        }
    }

    internal fun exitFor(kind: NavTransitionKind, pop: Boolean): ExitTransition {
        if (reduced) return fadeOut(tween(GanderDurations.Micro))
        return when (kind) {
            NavTransitionKind.SHARED_AXIS ->
                fadeOut(tween(GanderNavMotion.FadeOutMillis)) + slideOutHorizontally(
                    tween(GanderDurations.Screen, easing = GanderNavMotion.Decelerate),
                ) { if (pop) slidePx else -slidePx }

            NavTransitionKind.FADE_THROUGH -> fadeOut(tween(GanderNavMotion.FadeOutMillis))
            NavTransitionKind.FADE -> fadeOut(tween(GanderDurations.Component, easing = GanderNavMotion.Decelerate))
        }
    }
}

/** The transitions for the current density and reduced-motion setting, rebuilt only when either changes. */
@Composable
fun rememberNavTransitions(): NavTransitions {
    val reduced = isReducedMotion()
    val slidePx = with(LocalDensity.current) { GanderNavMotion.SlideDistance.roundToPx() }
    return remember(reduced, slidePx) { NavTransitions(reduced, slidePx) }
}
