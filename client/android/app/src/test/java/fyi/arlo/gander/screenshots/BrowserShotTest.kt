package fyi.arlo.gander.screenshots

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalContext
import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.browse.ViewMode
import fyi.arlo.gander.ui.browser.BrowserActions
import fyi.arlo.gander.ui.browser.BrowserContent
import fyi.arlo.gander.ui.browser.BrowserUiState
import fyi.arlo.gander.ui.browser.FolderSummaryPane
import fyi.arlo.gander.ui.browser.ListingState
import fyi.arlo.gander.ui.browser.LocalThumbnailScope
import fyi.arlo.gander.ui.filesheet.FileDetailContent
import fyi.arlo.gander.ui.navigation.Routes
import fyi.arlo.gander.ui.shell.ListDetailLayout
import fyi.arlo.gander.ui.shell.isTwoPane
import org.junit.Test

class BrowserShotTest : ScreenshotTest() {
    private val entries = ShotSamples.entries
    private val base = ShotSamples.browser

    /**
     * The browser as the app lays it out: alone on a phone (and in the narrowest tablets), in the shell
     * with the list beside [detail] where there is room. [highlighted] is the file the pane shows.
     */
    @Composable
    private fun Browser(
        variant: Variant,
        ui: BrowserUiState,
        highlighted: String? = null,
        detail: @Composable () -> Unit = { FolderSummaryPane(ui) },
    ) {
        val scope = fakeThumbnailScope(LocalContext.current)
        CompositionLocalProvider(LocalThumbnailScope provides scope) {
            Shelled(Routes.BROWSER, variant) {
                val actions = BrowserActions(onFetchSelected = {})
                if (isTwoPane()) {
                    ListDetailLayout(list = { BrowserContent(ui, actions, highlightedPath = highlighted) }, detail = detail)
                } else {
                    BrowserContent(ui, actions)
                }
            }
        }
    }

    /** Rows and tiles show thumbnails drawn by [fakeThumbnailScope], as they do once the computer has rendered them. */
    private fun show(
        state: String,
        ui: BrowserUiState,
        settleMillis: Long = 0,
        variants: List<Variant> = Variant.STANDARD,
    ) = shoot("browser", state, variants, settleMillis) { variant -> Browser(variant, ui) }

    @Test
    fun browser() {
        show("list", base, variants = Variant.WITH_MEDIUM + Variant.NARROW_LIGHT)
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

    /** A file chosen in the list: its details in the pane beside it, the file marked in the list. */
    @Test
    fun withDetail() {
        shoot("browser", "detail", Variant.TABLETS) { variant ->
            Browser(variant, base, highlighted = "Site plan.pdf") {
                FileDetailContent(ShotSamples.sheetState(ShotSamples.pdf, folder = ""), ShotSamples.sheetActions)
            }
        }
    }
}
