package fyi.arlo.gander.screenshots

import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.browser.SharesContent
import fyi.arlo.gander.ui.browser.SharesUiState
import fyi.arlo.gander.ui.navigation.Routes
import org.junit.Test

class SharesShotTest : ScreenshotTest() {
    private fun show(state: String, ui: SharesUiState, settleMillis: Long = 0) = shoot("shares", state, settleMillis = settleMillis) { variant ->
        Shelled(Routes.SHARES, variant) {
            SharesContent(ui, onBack = {}, onOpenShare = {}, onRefresh = {})
        }
    }

    @Test
    fun shares() {
        val shares = listOf(
            SampleData.share(name = "Projects", pathDisplay = "D:\\Projects"),
            SampleData.share(id = "shr_photos", name = "Photos", permissions = listOf(Permission.LIST, Permission.PREVIEW), pathDisplay = "E:\\Photos"),
            SampleData.share(id = "shr_docs", name = "Documents", permissions = listOf(Permission.LIST, Permission.PREVIEW, Permission.FETCH)),
        )
        show("list", SharesUiState(hostName = "studio-pc", loading = false, shares = shares))
        show("cached", SharesUiState(hostName = "studio-pc", loading = false, shares = shares, cachedAtMillis = System.currentTimeMillis() - 2 * 3_600_000L))
        show("loading", SharesUiState(hostName = "studio-pc", loading = true), settleMillis = 400)
        show("empty", SharesUiState(hostName = "studio-pc", loading = false))
        show("offline", SharesUiState(hostName = "studio-pc", loading = false, error = UiError(UiErrorKind.OFFLINE)))
    }
}
