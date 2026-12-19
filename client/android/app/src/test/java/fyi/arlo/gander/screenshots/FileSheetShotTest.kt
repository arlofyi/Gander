package fyi.arlo.gander.screenshots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Surface
import androidx.compose.ui.Alignment
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.core.data.actions.HostStateInfo
import fyi.arlo.gander.core.data.actions.NetworkState
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.ui.browser.LocalThumbnailScope
import fyi.arlo.gander.ui.filesheet.FileDetailContent
import fyi.arlo.gander.ui.filesheet.FileSheetContent
import fyi.arlo.gander.ui.filesheet.FileSheetUiState
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Test

@OptIn(ExperimentalMaterial3Api::class)
class FileSheetShotTest : ScreenshotTest() {
    private val actions = ShotSamples.sheetActions
    private val deck = ShotSamples.deck
    private val pdf = ShotSamples.pdf
    private val blend = ShotSamples.blend

    private fun state(
        entry: Entry,
        network: NetworkState = NetworkState.UNMETERED,
        permissions: Set<Permission>? = null,
        hostState: HostStateInfo? = null,
    ) = ShotSamples.sheetState(entry, network, permissions, hostState)

    private fun sheet(name: String, ui: FileSheetUiState) = shoot("filesheet", name) {
        // The sheet sits at the bottom of the screen on a scrim, like the ModalBottomSheet it is shown in
        // (which brings its own thumbnail scope; here it is the same fake one the browser shots use).
        val thumbnails = fakeThumbnailScope(LocalContext.current)
        CompositionLocalProvider(LocalThumbnailScope provides thumbnails) {
            Box(Modifier.fillMaxSize().background(GanderTheme.colors.scrim), contentAlignment = Alignment.BottomCenter) {
                Surface(
                    color = GanderTheme.colors.surface,
                    shape = GanderShape.Sheet,
                    modifier = Modifier.widthIn(max = 640.dp).fillMaxWidth(),
                ) {
                    Column {
                        // The 48 dp drag handle of the real ModalBottomSheet.
                        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { BottomSheetDefaults.DragHandle() }
                        FileSheetContent(ui, actions)
                    }
                }
            }
        }
    }

    @Test
    fun fileSheet() {
        sheet("preview-default", state(pdf))
        sheet("deck", state(deck))
        sheet("stream-default", state(blend))
        sheet("metered", state(pdf.copy(size = 80L * 1024 * 1024), network = NetworkState.METERED))
        sheet("stream-unavailable", state(pdf, hostState = HostStateInfo(locked = true, attended = true, streamAvailable = true)))
        sheet("no-fetch-permission", state(pdf, permissions = setOf(Permission.LIST, Permission.PREVIEW)))
    }

    @Test
    fun fileDetail() {
        shoot("filedetail", "pdf") {
            CompositionLocalProvider(LocalThumbnailScope provides fakeThumbnailScope(LocalContext.current)) {
                FileDetailContent(state(pdf), actions)
            }
        }
    }
}
