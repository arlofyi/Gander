package fyi.arlo.gander.screenshots

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalContext
import fyi.arlo.gander.core.data.UiError
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalContext
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.browse.ViewMode
import fyi.arlo.gander.core.net.protocol.EntryFlag
import fyi.arlo.gander.core.net.protocol.PreviewKind
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.testing.SampleData.dir
import fyi.arlo.gander.testing.SampleData.file
import fyi.arlo.gander.ui.browser.BrowserActions
import fyi.arlo.gander.ui.browser.BrowserContent
import fyi.arlo.gander.ui.browser.BrowserUiState
import fyi.arlo.gander.ui.browser.ListingState
import fyi.arlo.gander.ui.browser.LocalThumbnailScope
import org.junit.Test

class BrowserShotTest : ScreenshotTest() {
    private val entries = listOf(
        dir("Clients"),
        dir("Invoices"),
        dir("Archive 2025", flags = listOf(EntryFlag.CLOUD_ONLY)),
        file("Q3 review deck.pptx", size = 48_213_001, preview = PreviewKind.OFFICE).copy(thumb = true),
        file("Site plan.pdf", size = 2_412_033, preview = PreviewKind.PDF).copy(thumb = true),
        file("Launch photo.jpg", size = 4_812_300, preview = PreviewKind.IMAGE),
        file("notes.md", size = 2_048, preview = PreviewKind.TEXT),
        file("budget-2026.xlsx", size = 188_201, flags = listOf(EntryFlag.READONLY)),
        file("render.blend", size = 212_402_881),
    )

    private val base = BrowserUiState(
        hostName = "studio-pc",
        shareName = "Projects",
        share = SampleData.share(),
        ready = true,
        listing = ListingState(entries = entries, loaded = true),
    )

    /** Rows and tiles show thumbnails drawn by [fakeThumbnailScope], as they do once the computer has rendered them. */
    private fun show(state: String, ui: BrowserUiState, settleMillis: Long = 0) = shoot("browser", state, settleMillis = settleMillis) {
        val scope = fakeThumbnailScope(LocalContext.current)
        CompositionLocalProvider(LocalThumbnailScope provides scope) {
            BrowserContent(ui, BrowserActions(onFetchSelected = {}))
        }
    }

    @Test
    fun browser() {
        show("list", base)
        show("grid", base.copy(viewMode = ViewMode.GRID))
        show("folder", base.copy(path = "Clients/Acme", listing = ListingState(entries = entries.drop(3).take(4), loaded = true)))
        show("selecting", base.copy(selection = setOf("Q3 review deck.pptx", "Site plan.pdf")))
        show("loading", base.copy(listing = ListingState(refreshing = true)), settleMillis = 400)
        show("empty", base.copy(path = "Clients/Acme", listing = ListingState(loaded = true)))
        show(
            "offline",
            base.copy(listing = ListingState(entries = entries, loaded = true, cachedAtMillis = System.currentTimeMillis() - 2 * 3_600_000L)),
        )
        show("error", base.copy(listing = ListingState(error = UiError(UiErrorKind.OFFLINE))))
    }
}
