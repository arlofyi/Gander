package fyi.arlo.gander.ui.filesheet

import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.actions.ActionHint
import fyi.arlo.gander.core.data.actions.ActionOption
import fyi.arlo.gander.core.data.actions.ActionPlan
import fyi.arlo.gander.core.data.actions.ActionReason
import fyi.arlo.gander.core.data.actions.ActionWarning
import fyi.arlo.gander.core.data.actions.FileAction
import fyi.arlo.gander.core.data.browse.parentPath
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.core.net.protocol.EntryFlag
import fyi.arlo.gander.ui.browser.CELL_GLYPH_SIZE
import fyi.arlo.gander.ui.browser.EntryGlyph
import fyi.arlo.gander.ui.browser.formatFileSize
import fyi.arlo.gander.ui.browser.formatModified
import fyi.arlo.gander.ui.common.text
import fyi.arlo.gander.ui.components.ActionNote
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.ChipStyle
import fyi.arlo.gander.ui.components.GanderChip
import fyi.arlo.gander.ui.components.GanderProgress
import fyi.arlo.gander.ui.components.icon
import fyi.arlo.gander.ui.components.rememberGanderHaptics
import fyi.arlo.gander.ui.shell.isTabletDevice
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

/** Test tags for the file sheet (instrumented tests, WP-29). */
object FileSheetTags {
    const val SHEET = "file-sheet"
    const val PANE = "file-detail-pane"
    const val DETAILS_LOADING = "file-sheet-details-loading"
    const val DETAILS_FAILED = "file-sheet-details-failed"
    const val RETRY = "file-sheet-retry"
    const val REMEMBER = "file-sheet-remember"
    const val RESET = "file-sheet-reset"

    /** The one full-width button that runs whichever of the three actions is selected. */
    const val RUN = "file-sheet-run"

    /** The one-line summary under the name: size, pages or duration, and the date. */
    const val META = "file-sheet-meta"

    fun action(action: FileAction) = "file-sheet-action-${action.wire}"
}

/** What the sheet can be asked to do; the screen wires the ViewModel in, tests pass their own. */
class FileSheetActions(
    val onAction: (FileAction) -> Unit = {},
    val onRememberChange: (Boolean) -> Unit = {},
    val onResetDefault: () -> Unit = {},
    val onRetry: () -> Unit = {},
)

@Composable
private fun rememberSheetActions(viewModel: FileSheetViewModel, handlers: FileActionHandlers): FileSheetActions {
    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(viewModel, lifecycleOwner) {
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { viewModel.watchEvents() }
    }
    val currentHandlers by rememberUpdatedState(handlers)
    return remember(viewModel) {
        FileSheetActions(
            onAction = { action -> viewModel.onActionClick(action)?.let { currentHandlers.run(action, it) } },
            onRememberChange = viewModel::setRememberChoice,
            onResetDefault = viewModel::resetDefault,
            onRetry = viewModel::reload,
        )
    }
}

/**
 * The file sheet as a modal bottom sheet (mockups 17 and 18). It stays open when an action is
 * run: the preview, fetch and stream screens are entered through [handlers] and Back returns
 * here. The ViewModel collects `/events` while the sheet is visible (computer locked, share
 * permissions changed, file changed).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FileSheet(
    viewModel: FileSheetViewModel,
    onDismiss: () -> Unit,
    handlers: FileActionHandlers,
    modifier: Modifier = Modifier,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val actions = rememberSheetActions(viewModel, handlers)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        modifier = modifier,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = GanderTheme.colors.surface,
        scrimColor = GanderTheme.colors.scrim,
    ) {
        FileSheetContent(state, actions)
    }
}

/** The same file details and actions inline, for the tablet's detail pane (mockup 35). */
@Composable
fun FileDetailPane(viewModel: FileSheetViewModel, handlers: FileActionHandlers, modifier: Modifier = Modifier) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val actions = rememberSheetActions(viewModel, handlers)
    FileDetailContent(state, actions, modifier)
}

// The choice --------------------------------------------------------------------------------------------

/** Which of the three actions the run button will run, and how a tap on an option changes it. */
@Stable
private class ModeSelection(val selected: FileAction?, val choose: (FileAction) -> Unit)

/**
 * The selection starts on the suggested action ([ActionPlan.default]) and follows it while the user
 * has not chosen. A pick sticks (also across rotation) for as long as that action is usable; if it
 * stops being usable (the computer locked, a permission was withdrawn) the suggestion takes over again.
 */
@Composable
private fun rememberModeSelection(plan: ActionPlan): ModeSelection {
    var picked by rememberSaveable { mutableStateOf<String?>(null) }
    val haptics = rememberGanderHaptics()
    val selected = FileAction.fromWire(picked)
        ?.takeIf { action -> plan.options.firstOrNull { it.action == action }?.enabled == true }
        ?: plan.default
    return remember(selected, haptics) {
        ModeSelection(selected) { action ->
            if (action != selected) haptics.tick()
            picked = action.wire
        }
    }
}

/** Stateless sheet body; the Compose UI tests render it with a fixed [FileSheetUiState]. */
@Composable
fun FileSheetContent(state: FileSheetUiState, actions: FileSheetActions, modifier: Modifier = Modifier) {
    val selection = rememberModeSelection(state.plan)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .testTag(FileSheetTags.SHEET),
    ) {
        Column(
            modifier = Modifier
                .weight(1f, fill = false)
                .verticalScroll(rememberScrollState())
                .padding(top = 8.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Header(state, Modifier.padding(horizontal = SHEET_GUTTER))
            FileFacts(state, Modifier.padding(horizontal = SHEET_GUTTER))
            DetailsBanner(state, actions, Modifier.padding(horizontal = SHEET_GUTTER))
            RememberedUnavailableBanner(state, Modifier.padding(horizontal = SHEET_GUTTER))
            ChooseSection(state, selection, Modifier.padding(horizontal = SHEET_GUTTER))
            RememberSection(state, actions, Modifier.padding(horizontal = SHEET_GUTTER - 12.dp))
        }
        RunButton(
            state = state,
            action = selection.selected,
            onRun = actions.onAction,
            modifier = Modifier.padding(start = SHEET_GUTTER, end = SHEET_GUTTER, top = 12.dp, bottom = 16.dp),
        )
    }
}

/**
 * The tablet detail pane body: title bar, the first-page preview, the facts, the three choices and
 * the run button in one column, so it holds at any pane width.
 */
@Composable
fun FileDetailContent(state: FileSheetUiState, actions: FileSheetActions, modifier: Modifier = Modifier) {
    val selection = rememberModeSelection(state.plan)
    Box(modifier = modifier.fillMaxWidth().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier = Modifier
                .widthIn(max = PANE_MAX_WIDTH)
                .fillMaxWidth()
                .padding(bottom = 24.dp)
                .testTag(FileSheetTags.PANE),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            PaneTitle(state, Modifier.statusBarsPadding().padding(horizontal = PANE_GUTTER))
            EntryGlyph(
                entry = state.entry,
                path = state.target.path,
                size = CELL_GLYPH_SIZE,
                shape = GanderShape.TileLarge,
                glyphSize = 48.dp,
                modifier = Modifier
                    .padding(horizontal = PANE_GUTTER)
                    .fillMaxWidth()
                    .aspectRatio(16f / 9f),
            )
            FileFacts(state, Modifier.padding(horizontal = PANE_GUTTER), showSummary = true)
            DetailsBanner(state, actions, Modifier.padding(horizontal = PANE_GUTTER))
            RememberedUnavailableBanner(state, Modifier.padding(horizontal = PANE_GUTTER))
            ChooseSection(state, selection, Modifier.padding(horizontal = PANE_GUTTER))
            RunButton(
                state = state,
                action = selection.selected,
                onRun = actions.onAction,
                modifier = Modifier.padding(horizontal = PANE_GUTTER),
            )
            RememberSection(state, actions, Modifier.padding(horizontal = PANE_GUTTER - 12.dp))
        }
    }
}

/** The pane's title block: the name and where it lives, on the same left edge as everything below it. */
@Composable
private fun PaneTitle(state: FileSheetUiState, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.fillMaxWidth().heightIn(min = 64.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = state.entry.name,
            style = MaterialTheme.typography.titleLarge,
            maxLines = 2,
            overflow = TextOverflow.MiddleEllipsis,
        )
        Text(
            text = locationLine(state),
            style = MaterialTheme.typography.bodySmall,
            color = GanderTheme.colors.text3,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private val SHEET_GUTTER = 20.dp
private val PANE_GUTTER = 24.dp
private val PANE_MAX_WIDTH = 560.dp
private const val MAX_MIME_CHIP = 32

// Header, facts ---------------------------------------------------------------------------------------

/** "studio-pc › Projects › Clients › Kestrel house". */
@Composable
private fun locationLine(state: FileSheetUiState): String {
    val share = state.shareName.ifEmpty { state.target.shareId }
    val folder = parentPath(state.target.path)
    val location = (listOf(share) + folder.split('/').filter { it.isNotEmpty() }).joinToString(" › ")
    return if (state.hostName.isEmpty()) location else stringResource(R.string.sheet_where, state.hostName, location)
}

/** The thumbnail (or the type glyph until it loads), the name, where it lives, and the one-line summary. */
@Composable
private fun Header(state: FileSheetUiState, modifier: Modifier = Modifier) {
    val c = GanderTheme.colors
    Row(modifier = modifier, horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.Top) {
        EntryGlyph(
            entry = state.entry,
            path = state.target.path,
            size = 72.dp,
            shape = GanderShape.Tile,
            glyphSize = 32.dp,
        )
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                state.entry.name,
                style = MaterialTheme.typography.titleLarge,
                maxLines = 2,
                overflow = TextOverflow.MiddleEllipsis,
            )
            Text(
                text = locationLine(state),
                style = MaterialTheme.typography.labelLarge,
                color = c.text3,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Summary(state.entry, Modifier.padding(top = 4.dp))
        }
    }
}

/** The size, pages or duration and date in one tabular line: "2 MB · 42 pages · Oct 30, 2026". */
@Composable
private fun Summary(entry: Entry, modifier: Modifier = Modifier) {
    val parts = buildList {
        add(formatFileSize(entry.size))
        entry.meta?.let { meta ->
            val pages = meta.pdf?.pages ?: meta.office?.pages
            if (pages != null) add(pluralStringResource(R.plurals.sheet_pages, pages, pages))
            (meta.image?.let { it.width to it.height } ?: meta.video?.let { it.width to it.height })?.let { (w, h) ->
                add(stringResource(R.string.sheet_meta_dimensions_value, w, h))
            }
            (meta.video?.durationMs ?: meta.audio?.durationMs)?.let { add(formatDuration(it)) }
        }
        formatModified(entry.mtime).takeIf { it.isNotEmpty() }?.let(::add)
    }
    Text(
        text = parts.joinToString(" · "),
        style = GanderTheme.type.captionNumeric,
        color = GanderTheme.colors.text2,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier.testTag(FileSheetTags.META),
    )
}

/** What else the host knows (camera, codec, tags), as one muted line, plus the chips for flags and type. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FileFacts(state: FileSheetUiState, modifier: Modifier = Modifier, showSummary: Boolean = false) {
    val chips = factChips(state)
    val extras = extraDetails(state.entry)
    if (chips.isEmpty() && extras.isEmpty() && !showSummary) return
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (showSummary) Summary(state.entry)
        if (chips.isNotEmpty()) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                chips.forEach { chip -> GanderChip(text = chip.label, icon = chip.icon, style = chip.style, small = true) }
            }
        }
        if (extras.isNotEmpty()) {
            Text(extras, style = MaterialTheme.typography.labelLarge, color = GanderTheme.colors.text3)
        }
    }
}

@Composable
private fun extraDetails(entry: Entry): String {
    val meta = entry.meta ?: return ""
    val parts = buildList {
        meta.image?.let { image ->
            image.camera?.takeIf { it.isNotBlank() }?.let(::add)
            formatExifTime(image.takenAt).takeIf { it.isNotEmpty() }?.let { add(stringResource(R.string.sheet_meta_taken_on, it)) }
        }
        meta.video?.codec?.takeIf { it.isNotBlank() }?.let(::add)
        meta.audio?.let { audio ->
            audio.title?.takeIf { it.isNotBlank() }?.let(::add)
            audio.artist?.takeIf { it.isNotBlank() }?.let(::add)
        }
    }
    return parts.joinToString(" · ")
}

@Composable
private fun DetailsBanner(state: FileSheetUiState, actions: FileSheetActions, modifier: Modifier = Modifier) {
    val host = state.hostName.ifEmpty { stringResource(R.string.host_os_unknown) }
    when (val details = state.details) {
        DetailsState.Loaded -> Unit
        DetailsState.Loading -> Column(
            modifier = modifier.testTag(FileSheetTags.DETAILS_LOADING),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            GanderProgress(fraction = null)
            Text(
                stringResource(R.string.sheet_loading_details, host),
                style = MaterialTheme.typography.labelLarge,
                color = GanderTheme.colors.text3,
            )
        }
        is DetailsState.Failed -> Banner(
            tone = BannerTone.BAD,
            modifier = modifier.testTag(FileSheetTags.DETAILS_FAILED),
        ) {
            Text(
                text = if (details.error.kind == UiErrorKind.NOT_FOUND) {
                    stringResource(R.string.reason_file_gone, host)
                } else {
                    details.error.text()
                },
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(stringResource(R.string.sheet_details_failed), style = MaterialTheme.typography.bodySmall)
            if (details.error.kind.canRetry()) {
                TextButton(onClick = actions.onRetry, modifier = Modifier.testTag(FileSheetTags.RETRY)) {
                    Text(stringResource(R.string.action_retry), color = GanderTheme.colors.text, fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

/** Revoked access, a wrong certificate and a forgotten host do not get better by asking again. */
private fun UiErrorKind.canRetry() = this != UiErrorKind.REVOKED &&
    this != UiErrorKind.WRONG_COMPUTER &&
    this != UiErrorKind.NOT_PAIRED &&
    this != UiErrorKind.NOT_FOUND

private data class SheetChip(val label: String, val icon: ImageVector?, val style: ChipStyle = ChipStyle.FILLED)

@Composable
private fun factChips(state: FileSheetUiState): List<SheetChip> = buildList {
    val entry = state.entry
    // The media type when it is short enough to read ("application/pdf"); the long Office ones say ".pptx file".
    (entry.mime?.takeIf { it.isNotBlank() && it.length <= MAX_MIME_CHIP } ?: entry.ext?.let { stringResource(R.string.sheet_type_ext, ".$it") })
        ?.takeIf { it.isNotBlank() }
        ?.let { add(SheetChip(it, null)) }
    entry.flags.forEach { flag ->
        when (flag) {
            EntryFlag.CLOUD_ONLY -> add(SheetChip(stringResource(R.string.sheet_chip_cloud_only), GanderIcons.Cloud))
            EntryFlag.READONLY -> add(SheetChip(stringResource(R.string.sheet_chip_readonly), null))
            EntryFlag.SYSTEM -> add(SheetChip(stringResource(R.string.sheet_chip_system), null))
            EntryFlag.ENCRYPTED -> add(SheetChip(stringResource(R.string.sheet_chip_encrypted), GanderIcons.Lock))
            EntryFlag.LINK -> add(SheetChip(stringResource(R.string.sheet_chip_link), GanderIcons.Link))
            EntryFlag.HIDDEN -> add(SheetChip(stringResource(R.string.entry_flag_hidden), GanderIcons.EyeOff))
            EntryFlag.UNKNOWN -> Unit
        }
    }
    if (state.cachedLocally) add(SheetChip(stringResource(R.string.sheet_chip_saved), GanderIcons.Check, ChipStyle.OK))
    if (state.network.metered) add(SheetChip(stringResource(R.string.sheet_chip_metered), GanderIcons.Cellular, ChipStyle.WARN))
}

// Actions ---------------------------------------------------------------------------------------------

/** "Your usual choice for .blend files (Stream) is not available now, so Fetch is suggested instead." */
@Composable
private fun RememberedUnavailableBanner(state: FileSheetUiState, modifier: Modifier = Modifier) {
    val ext = state.extension ?: return
    val remembered = state.remembered ?: return
    val fallback = state.plan.default ?: return
    if (state.plan.rememberedUnavailable == null) return
    Banner(
        tone = BannerTone.INFO,
        text = stringResource(R.string.sheet_remembered_unavailable, ".$ext", remembered.label(), fallback.label()),
        modifier = modifier,
    )
}

/** "Open it how?" and the three radio rows; the selection lives in [selection], the run button acts on it. */
@Composable
private fun ChooseSection(state: FileSheetUiState, selection: ModeSelection, modifier: Modifier = Modifier) {
    val host = state.hostName.ifEmpty { stringResource(R.string.host_os_unknown) }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            stringResource(R.string.sheet_actions_title),
            style = GanderTheme.type.section,
            color = GanderTheme.colors.text3,
            modifier = Modifier.padding(bottom = 2.dp),
        )
        Column(modifier = Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            state.plan.options.forEach { option ->
                SheetOption(option, host, selected = option.action == selection.selected) { selection.choose(option.action) }
            }
        }
    }
}

/** The rail caption of an action: where the work happens. */
@Composable
fun FileAction.railCaption(host: String): String = when (this) {
    FileAction.PREVIEW -> stringResource(R.string.rail_preview, host)
    FileAction.FETCH -> stringResource(if (isTabletDevice()) R.string.rail_fetch_tablet else R.string.rail_fetch_phone)
    FileAction.STREAM -> stringResource(R.string.rail_stream, host)
}

private fun ActionWarning.icon(): ImageVector = when (this) {
    ActionWarning.OwnerApproval -> GanderIcons.User
    ActionWarning.RelayedConnection -> GanderIcons.Relay
    ActionWarning.CloudOnly -> GanderIcons.Cloud
    else -> GanderIcons.Warn
}

private fun ActionReason.icon(): ImageVector = when (this) {
    ActionReason.HostLocked -> GanderIcons.Lock
    is ActionReason.NoPermission, ActionReason.StreamRefusedByPolicy, is ActionReason.StreamRefused -> GanderIcons.Shield
    ActionReason.HostUnreachable, ActionReason.PhoneOffline -> GanderIcons.Cloud
    else -> GanderIcons.Info
}

@Composable
private fun SheetOption(option: ActionOption, host: String, selected: Boolean, onSelect: () -> Unit) {
    val notes = buildList {
        val reason = option.reason
        if (reason == null) {
            option.warnings.forEach { add(ActionNote(it.text(host), it.icon())) }
        } else {
            add(ActionNote(reason.text(host), reason.icon()))
            option.suggestion?.let { add(ActionNote(stringResource(R.string.sheet_try_instead, it.label()), GanderIcons.Info)) }
        }
    }
    ModeOptionRow(
        title = option.action.label(),
        icon = option.action.icon(),
        mode = option.action,
        selected = selected,
        enabled = option.enabled,
        onSelect = onSelect,
        suggestedTag = if (option.isDefault) stringResource(R.string.sheet_default_tag) else null,
        hint = if (option.reason == null) option.hint?.text(host) else null,
        notes = notes,
        railCaption = option.action.railCaption(host),
        modifier = Modifier.testTag(FileSheetTags.action(option.action)),
    )
}

// The run button -------------------------------------------------------------------------------------

/** "Preview", "Fetch 2 MB", "Open saved copy" or "Stream from studio-pc": what pressing it does, in its own words. */
@Composable
private fun runLabel(state: FileSheetUiState, action: FileAction?): String {
    val host = state.hostName.ifEmpty { stringResource(R.string.host_os_unknown) }
    return when (action) {
        null -> stringResource(R.string.sheet_run_none)
        FileAction.PREVIEW -> stringResource(R.string.sheet_run_preview)
        FileAction.FETCH ->
            if (state.plan.options.firstOrNull { it.action == FileAction.FETCH }?.hint == ActionHint.SavedCopy) {
                stringResource(R.string.sheet_run_fetch_saved)
            } else {
                stringResource(R.string.sheet_run_fetch, formatFileSize(state.entry.size))
            }
        FileAction.STREAM -> stringResource(R.string.sheet_run_stream, host)
    }
}

/**
 * The one primary button of the sheet. Ink for Preview and Fetch; `live` orange when Stream is
 * chosen, because that is the mode in which someone will be looking at the computer's screen.
 * Its label says exactly what it will do, and cross-fades when the choice changes.
 */
@Composable
private fun RunButton(
    state: FileSheetUiState,
    action: FileAction?,
    onRun: (FileAction) -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = GanderTheme.colors
    val motion = GanderTheme.motion
    val live = action == FileAction.STREAM
    val container by animateColorAsState(
        targetValue = if (live) c.live else c.primary,
        animationSpec = motion.defaultEffectsSpec(),
        label = "run-container",
    )
    val content by animateColorAsState(
        targetValue = if (live) c.onLive else c.onPrimary,
        animationSpec = motion.defaultEffectsSpec(),
        label = "run-content",
    )
    val label = runLabel(state, action)
    Button(
        onClick = { action?.let(onRun) },
        enabled = action != null,
        shape = GanderShape.Pill,
        colors = ButtonDefaults.buttonColors(
            containerColor = container,
            contentColor = content,
            disabledContainerColor = c.surface3,
            disabledContentColor = c.text3,
        ),
        contentPadding = ButtonDefaults.ContentPadding,
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .testTag(FileSheetTags.RUN),
    ) {
        Crossfade(targetState = action to label, animationSpec = motion.fastEffectsSpec(), label = "run-label") { (mode, text) ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (mode != null) Icon(mode.icon(), contentDescription = null, modifier = Modifier.size(20.dp))
                Text(text, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

// Remember -------------------------------------------------------------------------------------------

@Composable
private fun RememberSection(state: FileSheetUiState, actions: FileSheetActions, modifier: Modifier = Modifier) {
    val ext = state.extension ?: return
    val shownExt = ".$ext"
    val c = GanderTheme.colors
    Column(modifier = modifier) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .toggleable(
                    value = state.rememberChoice,
                    role = Role.Checkbox,
                    onValueChange = actions.onRememberChange,
                )
                .testTag(FileSheetTags.REMEMBER),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(
                checked = state.rememberChoice,
                onCheckedChange = null,
                colors = CheckboxDefaults.colors(checkedColor = c.primary, checkmarkColor = c.onPrimary, uncheckedColor = c.outline),
                modifier = Modifier.size(48.dp),
            )
            Text(
                stringResource(R.string.sheet_remember, shownExt),
                style = MaterialTheme.typography.bodyMedium,
                color = c.text2,
            )
        }
        val remembered = state.remembered ?: return@Column
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
            // When the remembered action is off, the banner above the actions already says so.
            Text(
                text = if (state.plan.rememberedUnavailable == null) {
                    stringResource(R.string.sheet_remembered, shownExt, remembered.label())
                } else {
                    ""
                },
                style = MaterialTheme.typography.bodySmall,
                color = c.text3,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = actions.onResetDefault, modifier = Modifier.testTag(FileSheetTags.RESET)) {
                Text(stringResource(R.string.sheet_remembered_reset), color = c.text, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}
