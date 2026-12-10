package fyi.arlo.gander.ui.browser

import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.UiErrorKind
import org.junit.Assert.assertEquals
import org.junit.Test

/** The offline banner and the never-saved message (spec 2026-12-10, Part 3 item 1), and the 70 % prefetch point. */
class FolderNoticeTest {
    private val offline = UiError(UiErrorKind.OFFLINE)

    @Test
    fun aLiveOrLoadingListingHasNoNotice() {
        assertEquals(FolderNotice.None, ListingState().notice)
        assertEquals(FolderNotice.None, ListingState(loaded = true).notice)
    }

    @Test
    fun theSavedCopyIsAnnouncedWithItsAge() {
        val listing = ListingState(loaded = true, cachedAtMillis = 1_000L, cacheIncomplete = true)
        assertEquals(FolderNotice.Offline(1_000L, incomplete = true), listing.notice)
    }

    @Test
    fun anUnreachableComputerWithoutASavedCopyIsExplainedNotShownAsABug() {
        assertEquals(FolderNotice.NeverSaved, ListingState(error = offline).notice)
    }

    @Test
    fun otherFailuresKeepTheirOwnMessages() {
        val revoked = UiError(UiErrorKind.REVOKED)
        assertEquals(FolderNotice.Failed(revoked), ListingState(error = revoked).notice)
        assertEquals(FolderNotice.RefreshFailed(offline), ListingState(loaded = true, error = offline).notice)
    }

    @Test
    fun theNextPageIsAskedForAtSeventyPercent() {
        assertEquals(140, loadMoreThreshold(200))
        assertEquals(280, loadMoreThreshold(400))
        assertEquals(0, loadMoreThreshold(1))
        assertEquals(0, loadMoreThreshold(0))
        assertEquals(7, loadMoreThreshold(10))
    }
}
