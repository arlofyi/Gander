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
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fyi.arlo.gander.core.data.actions.ActionInput
import fyi.arlo.gander.core.data.actions.ActionRules
import fyi.arlo.gander.core.data.actions.FileAction
import fyi.arlo.gander.core.data.actions.HostStateInfo
import fyi.arlo.gander.core.data.actions.NetworkState
import fyi.arlo.gander.core.data.actions.extension
import fyi.arlo.gander.core.data.browse.EntryTarget
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.core.net.protocol.EntryFlag
import fyi.arlo.gander.core.net.protocol.EntryMeta
import fyi.arlo.gander.core.net.protocol.PdfMeta
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.core.net.protocol.PreviewKind
import fyi.arlo.gander.core.net.protocol.StreamDecision
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.filesheet.DetailsState
import fyi.arlo.gander.ui.filesheet.FileSheetActions
import fyi.arlo.gander.ui.filesheet.FileDetailContent
import fyi.arlo.gander.ui.filesheet.FileSheetContent
import fyi.arlo.gander.ui.filesheet.FileSheetUiState
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Test

@OptIn(ExperimentalMaterial3Api::class)
class FileSheetShotTest : ScreenshotTest() {
    private val host = SampleData.host()
    private val caps = SampleData.me().capabilities

    private fun state(
        entry: Entry,
        network: NetworkState = NetworkState.UNMETERED,
        permissions: Set<Permission>? = null,
        hostState: HostStateInfo? = null,
    ): FileSheetUiState {
        val plan = ActionRules().plan(
            ActionInput(
                entry = entry,
                capabilities = caps,
                permissions = permissions,
                network = network,
                remembered = null,
                hostState = hostState,
            ),
        )
        return FileSheetUiState(
            target = EntryTarget(host.id, "shr_projects", "Clients/${entry.name}", entry),
            entry = entry,
            extension = entry.extension(),
            hostName = host.name,
            shareName = "Projects",
            details = DetailsState.Loaded,
            network = network,
            plan = plan,
            remembered = null,
            rememberChoice = false,
        )
    }

    private val actions = FileSheetActions(onAction = {}, onRememberChange = {}, onResetDefault = {}, onRetry = {})

    private val deck = SampleData.file("Q3 review deck.pptx", size = 48_213_001, preview = PreviewKind.OFFICE)
        .copy(stream = StreamDecision.ALLOWED, mime = "application/vnd.openxmlformats-officedocument.presentationml.presentation")
    private val pdf = SampleData.file("Site plan.pdf", size = 2 * 1024 * 1024, preview = PreviewKind.PDF)
        .copy(stream = StreamDecision.ALLOWED, mime = "application/pdf", meta = EntryMeta(pdf = PdfMeta(pages = 42)), flags = listOf(EntryFlag.READONLY))

    private val blend = SampleData.file("Kestrel house.blend", size = 212L * 1024 * 1024).copy(stream = StreamDecision.ALLOWED)

    private fun sheet(name: String, ui: FileSheetUiState) = shoot("filesheet", name) {
        // The sheet sits at the bottom of the screen on a scrim, like the ModalBottomSheet it is shown in.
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
        shoot("filedetail", "pdf") { FileDetailContent(state(pdf), actions) }
    }
}
