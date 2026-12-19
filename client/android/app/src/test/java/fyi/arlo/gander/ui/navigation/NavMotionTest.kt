package fyi.arlo.gander.ui.navigation

import fyi.arlo.gander.ui.preview.PreviewRoutes
import fyi.arlo.gander.ui.stream.StreamRoutes
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which transition runs between two screens: depth slides, sections fade through, viewers cross-fade. */
class NavMotionTest {
    @Test
    fun goingDeeperInOneSectionIsASharedAxis() {
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.HOSTS, Routes.SHARES))
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.SHARES, Routes.BROWSER))
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.BROWSER, Routes.HOSTS))
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.HOSTS, Routes.ADD_HOST))
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.SETTINGS, Routes.STORAGE))
        assertEquals(NavTransitionKind.SHARED_AXIS, navTransitionKind(Routes.BROWSER, StreamRoutes.STREAM))
    }

    @Test
    fun switchingSectionIsAFadeThrough() {
        assertEquals(NavTransitionKind.FADE_THROUGH, navTransitionKind(Routes.HOSTS, Routes.DOWNLOADS))
        assertEquals(NavTransitionKind.FADE_THROUGH, navTransitionKind(Routes.DOWNLOADS, Routes.SETTINGS))
        assertEquals(NavTransitionKind.FADE_THROUGH, navTransitionKind(Routes.SETTINGS, Routes.HOSTS))
        // The bottom bar is also there on a computer's shares.
        assertEquals(NavTransitionKind.FADE_THROUGH, navTransitionKind(Routes.SHARES, Routes.SETTINGS))
        assertEquals(NavTransitionKind.FADE_THROUGH, navTransitionKind(Routes.STORAGE, Routes.DOWNLOADS))
    }

    @Test
    fun viewersCrossFadeSoTheThumbnailIsTheOnlyThingThatMoves() {
        assertEquals(NavTransitionKind.FADE, navTransitionKind(Routes.BROWSER, PreviewRoutes.PREVIEW))
        assertEquals(NavTransitionKind.FADE, navTransitionKind(PreviewRoutes.PREVIEW, Routes.BROWSER))
    }
}
