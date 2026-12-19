package fyi.arlo.gander.screenshots

import fyi.arlo.gander.core.data.actions.ActionInput
import fyi.arlo.gander.core.data.actions.ActionRules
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
import fyi.arlo.gander.testing.SampleData.dir
import fyi.arlo.gander.testing.SampleData.file
import fyi.arlo.gander.ui.browser.BrowserUiState
import fyi.arlo.gander.ui.browser.ListingState
import fyi.arlo.gander.ui.filesheet.DetailsState
import fyi.arlo.gander.ui.filesheet.FileSheetActions
import fyi.arlo.gander.ui.filesheet.FileSheetUiState

/** Fixed data the browser and file-sheet screenshots share, so a file looks the same in the list and in its sheet. */
internal object ShotSamples {
    val entries = listOf(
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

    /** The root of the "Projects" share with [entries] listed. */
    val browser = BrowserUiState(
        hostName = "studio-pc",
        shareName = "Projects",
        share = SampleData.share(),
        ready = true,
        listing = ListingState(entries = entries, loaded = true),
    )

    val host = SampleData.host()

    // The same size and thumbnail as the row of the same name in [entries]: a file is one thing in the list and in its sheet.
    val deck = file("Q3 review deck.pptx", size = 48_213_001, preview = PreviewKind.OFFICE)
        .copy(
            thumb = true,
            stream = StreamDecision.ALLOWED,
            mime = "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        )

    val pdf = file("Site plan.pdf", size = 2_412_033, preview = PreviewKind.PDF)
        .copy(
            thumb = true,
            stream = StreamDecision.ALLOWED,
            mime = "application/pdf",
            meta = EntryMeta(pdf = PdfMeta(pages = 42)),
            flags = listOf(EntryFlag.READONLY),
        )

    val blend = file("Kestrel house.blend", size = 212L * 1024 * 1024).copy(stream = StreamDecision.ALLOWED)

    val sheetActions = FileSheetActions(onAction = {}, onRememberChange = {}, onResetDefault = {}, onRetry = {})

    /** The state of the file sheet (or the tablet's detail pane) for [entry] with the rules applied. */
    fun sheetState(
        entry: Entry,
        network: NetworkState = NetworkState.UNMETERED,
        permissions: Set<Permission>? = null,
        hostState: HostStateInfo? = null,
        folder: String = "Clients",
    ): FileSheetUiState {
        val plan = ActionRules().plan(
            ActionInput(
                entry = entry,
                capabilities = SampleData.me().capabilities,
                permissions = permissions,
                network = network,
                remembered = null,
                hostState = hostState,
            ),
        )
        return FileSheetUiState(
            target = EntryTarget(host.id, "shr_projects", if (folder.isEmpty()) entry.name else "$folder/${entry.name}", entry),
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
}
