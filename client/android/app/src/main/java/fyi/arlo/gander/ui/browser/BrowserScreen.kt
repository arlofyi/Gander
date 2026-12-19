package fyi.arlo.gander.ui.browser

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items as listItems
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRowDefaults
import androidx.compose.material3.TabRowDefaults.tabIndicatorOffset
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.browse.EntryTarget
import fyi.arlo.gander.core.data.browse.KindsFilter
import fyi.arlo.gander.core.data.browse.SearchFilters
import fyi.arlo.gander.core.data.browse.SortField
import fyi.arlo.gander.core.data.browse.SortOrder
import fyi.arlo.gander.core.data.browse.SortSpec
import fyi.arlo.gander.core.data.browse.ViewMode
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.ui.common.ErrorPanel
import fyi.arlo.gander.ui.common.relativeTimeText
import fyi.arlo.gander.ui.common.text
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerAction
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.ButtonKind
import fyi.arlo.gander.ui.components.ChipStyle
import fyi.arlo.gander.ui.components.ChoiceChip
import fyi.arlo.gander.ui.components.DelayedSkeleton
import fyi.arlo.gander.ui.components.GanderButton
import fyi.arlo.gander.ui.components.GanderChip
import fyi.arlo.gander.ui.components.GanderIconButton
import fyi.arlo.gander.ui.components.GanderProgress
import fyi.arlo.gander.ui.components.GanderTopBar
import fyi.arlo.gander.ui.components.SectionHeader
import fyi.arlo.gander.ui.components.SegmentOption
import fyi.arlo.gander.ui.components.Segmented
import fyi.arlo.gander.ui.components.SkeletonRow
import fyi.arlo.gander.ui.components.itemMotion
import fyi.arlo.gander.ui.components.rememberGanderHaptics
import fyi.arlo.gander.ui.navigation.GanderNavMotion
import fyi.arlo.gander.ui.theme.GanderDurations
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme
import fyi.arlo.gander.ui.theme.isReducedMotion

/** Test tags for the browser (instrumented tests, WP-29). */
object BrowserTags {
    const val LIST = "browser-list"
    const val GRID = "browser-grid"
    const val BREADCRUMB = "browser-breadcrumb"
    const val SEARCH_FIELD = "browser-search-field"
    const val CACHED = "browser-cached"
    const val PARTIAL = "browser-partial"
    const val SEARCH_INSIDE = "browser-search-inside"
    const val NAMES_ONLY = "browser-names-only"
    const val SORT_SHEET = "browser-sort-sheet"
    const val FETCH_SELECTED = "browser-fetch-selected"
    const val MORE = "browser-more"
    const val ZIP = "browser-zip"
    const val NEVER_SAVED = "browser-never-saved"

    fun entry(path: String) = "entry-$path"
}

/** Everything the browser can be asked to do; the ViewModel provides it, tests pass their own. */
class BrowserActions(
    val onNavigateUp: () -> Unit = {},
    val onEntryClick: (Entry) -> Unit = {},
    val onEntryLongClick: (Entry) -> Unit = {},
    val onCrumbClick: (String) -> Unit = {},
    val onSelectTab: (BrowserTab) -> Unit = {},
    val onOpenSearch: () -> Unit = {},
    val onCloseSearch: () -> Unit = {},
    val onSearchText: (String) -> Unit = {},
    /** The "Search inside files" switch, offered when the share is indexed (WP-66). */
    val onSearchInFiles: (Boolean) -> Unit = {},
    val onSortField: (SortField) -> Unit = {},
    val onKinds: (KindsFilter) -> Unit = {},
    val onViewMode: (ViewMode) -> Unit = {},
    val onRefresh: () -> Unit = {},
    val onLoadMore: () -> Unit = {},
    val onRetryLoadMore: () -> Unit = {},
    val onClearSelection: () -> Unit = {},
    val onSelectAll: () -> Unit = {},
    /** Null while nothing consumes the fetch queue (WP-27): the Fetch action is then not offered. */
    val onFetchSelected: (() -> Unit)? = null,
    /** Null while nothing consumes the folder download (WP-68): the overflow item is then not offered. */
    val onDownloadZip: (() -> Unit)? = null,
    /** Search filter chips changed (spec 2026-12-10). */
    val onSearchFilters: (SearchFilters) -> Unit = {},
    /** The keyboard's Search key. */
    val onSubmitSearch: () -> Unit = {},
    val onUseRecentSearch: (String) -> Unit = {},
    val onRemoveRecentSearch: (String) -> Unit = {},
    val onClearRecentSearches: () -> Unit = {},
    /** "Search all shares" with the current text; null hides the chip. */
    val onSearchAllShares: ((String) -> Unit)? = null,
    /** "Connection help" when the computer can't be reached; null hides the link. */
    val onConnectionHelp: (() -> Unit)? = null,
)

/**
 * The browser of one share. [onOpenFile] receives a tapped file (the file sheet, WP-25);
 * [onFetchSelected] receives the multi-selection (the fetch queue, WP-27) and, while it is null,
 * the Fetch action is hidden. [highlightedPath] is the file shown in the tablet's detail pane.
 */
@Composable
fun BrowserScreen(
    viewModel: BrowserViewModel,
    onNavigateUp: () -> Unit,
    onOpenFile: (EntryTarget) -> Unit,
    onFetchSelected: ((List<EntryTarget>) -> Unit)?,
    modifier: Modifier = Modifier,
    highlightedPath: String? = null,
    onZipFolder: ((EntryTarget) -> Unit)? = null,
    onSearchAllShares: ((String) -> Unit)? = null,
    onConnectionHelp: (() -> Unit)? = null,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(viewModel, lifecycleOwner) {
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { viewModel.watchEvents() }
    }
    BackHandler(enabled = state.handlesBack) { viewModel.onBack() }

    val currentOpenFile by rememberUpdatedState(onOpenFile)
    val currentFetch by rememberUpdatedState(onFetchSelected)
    val currentZip by rememberUpdatedState(onZipFolder)
    val currentSearchAll by rememberUpdatedState(onSearchAllShares)
    val currentHelp by rememberUpdatedState(onConnectionHelp)
    val actions = remember(viewModel) {
        BrowserActions(
            onNavigateUp = onNavigateUp,
            onEntryClick = { entry -> viewModel.onEntryClick(entry)?.let { currentOpenFile(it) } },
            onEntryLongClick = viewModel::onEntryLongClick,
            onCrumbClick = viewModel::openPath,
            onSelectTab = viewModel::selectTab,
            onOpenSearch = viewModel::openSearch,
            onCloseSearch = viewModel::closeSearch,
            onSearchText = viewModel::onSearchTextChange,
            onSearchInFiles = viewModel::setSearchInFiles,
            onSortField = viewModel::selectSortField,
            onKinds = viewModel::setKinds,
            onViewMode = viewModel::setViewMode,
            onRefresh = viewModel::refresh,
            onLoadMore = viewModel::loadMore,
            onRetryLoadMore = viewModel::retryLoadMore,
            onClearSelection = viewModel::clearSelection,
            onSelectAll = viewModel::selectAll,
            onFetchSelected = if (onFetchSelected == null) {
                null
            } else {
                { currentFetch?.invoke(viewModel.selectedTargets()) }
            },
            onDownloadZip = if (onZipFolder == null) {
                null
            } else {
                { currentZip?.invoke(viewModel.currentFolderTarget()) }
            },
            onSearchFilters = viewModel::setSearchFilters,
            onSubmitSearch = viewModel::submitSearch,
            onUseRecentSearch = viewModel::useRecentSearch,
            onRemoveRecentSearch = viewModel::removeRecentSearch,
            onClearRecentSearches = viewModel::clearRecentSearches,
            onSearchAllShares = if (onSearchAllShares == null) null else { text -> currentSearchAll?.invoke(text) },
            onConnectionHelp = if (onConnectionHelp == null) null else { { currentHelp?.invoke() } },
        )
    }
    BrowserContent(state, actions, modifier, highlightedPath)
}

/** Stateless browser (mockups 12 to 16); the Compose UI tests render it with a fixed [BrowserUiState]. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BrowserContent(
    state: BrowserUiState,
    actions: BrowserActions,
    modifier: Modifier = Modifier,
    highlightedPath: String? = null,
) {
    var sortSheet by remember { mutableStateOf(false) }
    // The bar slides away as the list scrolls up and comes back at the first scroll down. Selecting
    // and searching replace the bar, so only the plain bar is wired to the scroll.
    val scrollBehavior = TopAppBarDefaults.enterAlwaysScrollBehavior()
    val plainBar = !state.selecting && !state.search.active
    val barModifier = if (plainBar) Modifier.nestedScroll(scrollBehavior.nestedScrollConnection) else Modifier
    Scaffold(
        modifier = modifier.then(barModifier),
        containerColor = GanderTheme.colors.bg,
        topBar = { BrowserTopBar(state, actions, scrollBehavior) },
        bottomBar = {
            val motion = GanderTheme.motion
            AnimatedVisibility(
                visible = state.selecting && actions.onFetchSelected != null,
                enter = slideInVertically(motion.defaultSpatialSpec()) { it } + fadeIn(motion.defaultEffectsSpec()),
                exit = slideOutVertically(motion.fastSpatialSpec()) { it } + fadeOut(motion.fastEffectsSpec()),
            ) { SelectionBar(state, actions) }
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            if (state.ready && state.fatal == null) {
                if (state.showTabs && !state.selecting) BrowserTabs(state, actions)
                if (state.tab == BrowserTab.FILES && !state.search.active && !state.selecting) {
                    SortChips(state, onOpen = { sortSheet = true })
                }
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                FolderTransition(state) { shown ->
                    when {
                        shown.fatal != null -> ErrorPanel(
                            error = shown.fatal,
                            onRetry = if (shown.fatal.kind == UiErrorKind.REVOKED ||
                                shown.fatal.kind == UiErrorKind.WRONG_COMPUTER ||
                                shown.fatal.kind == UiErrorKind.NOT_PAIRED
                            ) {
                                null
                            } else {
                                actions.onRefresh
                            },
                            modifier = Modifier.fillMaxSize(),
                        )
                        !shown.ready -> LoadingRows()
                        shown.search.active -> SearchBody(shown, actions, highlightedPath)
                        shown.tab == BrowserTab.RECENT -> RecentBody(shown, actions, highlightedPath)
                        else -> FilesBody(shown, actions, highlightedPath)
                    }
                }
            }
        }
    }
    if (sortSheet) SortSheet(state, actions, onDismiss = { sortSheet = false })
}

/** How many folders deep [path] is: the root is 0. */
internal fun folderDepth(path: String): Int = if (path.isEmpty()) 0 else path.count { it == '/' } + 1

/**
 * Draws [content] for the open folder and moves between folders the way navigation moves between
 * screens: opening a folder slides the new list in from the right and the old one out to the left,
 * going up does the reverse (a shared axis, 30 dp, 300 ms), and with reduced motion it is a
 * 100 ms cross-fade. The list that is leaving keeps showing the folder it belonged to, not the
 * one that replaced it, so it holds its own last state while it fades.
 */
@Composable
private fun FolderTransition(state: BrowserUiState, content: @Composable (BrowserUiState) -> Unit) {
    val reduced = isReducedMotion()
    val slidePx = with(LocalDensity.current) { GanderNavMotion.SlideDistance.roundToPx() }
    val frames = remember { HashMap<String, BrowserUiState>() }
    frames[state.path] = state
    if (frames.size > 4) frames.keys.retainAll(setOf(state.path))
    AnimatedContent(
        targetState = state.path,
        transitionSpec = {
            if (reduced) {
                fadeIn(tween(GanderDurations.Micro)) togetherWith fadeOut(tween(GanderDurations.Micro))
            } else {
                val deeper = folderDepth(targetState) >= folderDepth(initialState)
                val enter = fadeIn(tween(GanderNavMotion.FadeInMillis, GanderNavMotion.FadeOutMillis, GanderNavMotion.Decelerate)) +
                    slideInHorizontally(tween(GanderDurations.Screen, easing = GanderNavMotion.Decelerate)) { if (deeper) slidePx else -slidePx }
                val exit = fadeOut(tween(GanderNavMotion.FadeOutMillis)) +
                    slideOutHorizontally(tween(GanderDurations.Screen, easing = GanderNavMotion.Decelerate)) { if (deeper) -slidePx else slidePx }
                enter togetherWith exit
            }
        },
        label = "folder",
    ) { path ->
        content(if (path == state.path) state else frames[path] ?: state)
    }
}

// Top bar -------------------------------------------------------------------------------------------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BrowserTopBar(state: BrowserUiState, actions: BrowserActions, scrollBehavior: TopAppBarScrollBehavior) {
    val c = GanderTheme.colors
    when {
        state.selecting -> {
            val bytes = state.visibleEntries.filter { state.pathOf(it) in state.selection }.sumOf { it.size }
            GanderTopBar(
                title = pluralStringResource(R.plurals.selection_count, state.selection.size, state.selection.size),
                subtitle = formatFileSize(bytes),
                navigationIcon = GanderIcons.Close,
                navigationDescription = stringResource(R.string.selection_clear),
                onNavigate = actions.onClearSelection,
                containerColor = c.surface3,
                contentColor = c.text,
                subtitleColor = c.text2,
                modifier = Modifier.background(c.surface3).statusBarsPadding(),
            ) {
                GanderIconButton(
                    icon = GanderIcons.Check,
                    contentDescription = stringResource(R.string.selection_all),
                    onClick = actions.onSelectAll,
                    tint = c.text,
                )
            }
        }

        state.search.active -> Row(
            modifier = Modifier
                .statusBarsPadding()
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GanderIconButton(
                icon = GanderIcons.Back,
                contentDescription = stringResource(R.string.browser_search_close),
                onClick = actions.onCloseSearch,
            )
            SearchField(state, actions, Modifier.weight(1f))
        }

        else -> TopAppBar(
            title = { BarTitle(state, actions) },
            navigationIcon = {
                GanderIconButton(
                    icon = GanderIcons.Back,
                    contentDescription = stringResource(R.string.action_back),
                    onClick = actions.onNavigateUp,
                    tint = c.text,
                )
            },
            actions = {
                if (state.ready && state.fatal == null) {
                    GanderIconButton(GanderIcons.Search, stringResource(R.string.browser_search), actions.onOpenSearch)
                    if (state.tab == BrowserTab.FILES) {
                        val toGrid = state.viewMode == ViewMode.LIST
                        GanderIconButton(
                            icon = if (toGrid) GanderIcons.Grid else GanderIcons.List,
                            contentDescription = stringResource(if (toGrid) R.string.browser_view_grid else R.string.browser_view_list),
                            onClick = { actions.onViewMode(if (toGrid) ViewMode.GRID else ViewMode.LIST) },
                        )
                        val zip = actions.onDownloadZip
                        if (zip != null && state.canZip) FolderMenu(onDownloadZip = zip)
                    }
                }
            },
            colors = TopAppBarDefaults.topAppBarColors(
                containerColor = c.bg,
                scrolledContainerColor = c.surface2,
                titleContentColor = c.text,
                actionIconContentColor = c.text2,
            ),
            scrollBehavior = scrollBehavior,
        )
    }
}

/** The open folder's overflow menu (WP-68): "Download folder as zip", explicit and confirmed next. */
@Composable
private fun FolderMenu(onDownloadZip: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        GanderIconButton(
            GanderIcons.More,
            stringResource(R.string.action_more),
            { open = true },
            modifier = Modifier.testTag(BrowserTags.MORE),
        )
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = GanderTheme.colors.surface2) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.zip_menu)) },
                leadingIcon = { Icon(GanderIcons.Archive, contentDescription = null) },
                onClick = {
                    open = false
                    onDownloadZip()
                },
                modifier = Modifier.testTag(BrowserTags.ZIP),
            )
        }
    }
}

@Composable
private fun SearchField(state: BrowserUiState, actions: BrowserActions, modifier: Modifier = Modifier) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val scopeLabel = state.crumbs.lastOrNull { it.path == state.search.scopePath }?.label ?: state.shareName
    val c = GanderTheme.colors
    TextField(
        value = state.search.text,
        onValueChange = actions.onSearchText,
        modifier = modifier
            .focusRequester(focus)
            .testTag(BrowserTags.SEARCH_FIELD),
        placeholder = { Text(stringResource(R.string.browser_search_hint, scopeLabel), color = c.text3) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { actions.onSubmitSearch() }),
        trailingIcon = {
            if (state.search.text.isNotEmpty()) {
                IconButton(onClick = { actions.onSearchText("") }) {
                    Icon(GanderIcons.Close, contentDescription = stringResource(R.string.browser_search_clear))
                }
            }
        },
        shape = MaterialTheme.shapes.extraLarge,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = c.surface2,
            unfocusedContainerColor = c.surface2,
            focusedIndicatorColor = c.surface2,
            unfocusedIndicatorColor = c.surface2,
            cursorColor = c.text,
        ),
    )
}

// Tabs, breadcrumb, sort chips -----------------------------------------------------------------------

@Composable
private fun BrowserTabs(state: BrowserUiState, actions: BrowserActions) {
    val c = GanderTheme.colors
    PrimaryTabRow(
        selectedTabIndex = state.tab.ordinal,
        containerColor = c.bg,
        contentColor = c.text,
        indicator = {
            TabRowDefaults.PrimaryIndicator(
                modifier = Modifier.tabIndicatorOffset(state.tab.ordinal, matchContentSize = true),
                color = c.primary,
                width = androidx.compose.ui.unit.Dp.Unspecified,
                height = 3.dp,
            )
        },
        divider = { HorizontalDivider(color = c.line) },
    ) {
        listOf(BrowserTab.FILES to R.string.tab_files, BrowserTab.RECENT to R.string.tab_recent).forEach { (tab, label) ->
            val on = state.tab == tab
            Tab(
                selected = on,
                onClick = { actions.onSelectTab(tab) },
                selectedContentColor = c.text,
                unselectedContentColor = c.text2,
                text = { Text(stringResource(label), fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal) },
            )
        }
    }
}

/**
 * The bar's title: the open folder's name, and under it where it sits, as a path you can jump along:
 * the computer (a plain label, the share list is one Back away), then the share and each folder above
 * this one. The folder itself is the title, so it is not repeated as the last crumb; at the root of a
 * share only the computer is left.
 *
 * The bar is 64 dp and the path must still be 48 dp to touch, so the two share the height: the name sits
 * at the top and the crumbs' 48 dp boxes run up to the foot of the bar, reaching behind the name's lower
 * edge (the name is not interactive); the crumb text itself sits below the name.
 */
@Composable
private fun BarTitle(state: BrowserUiState, actions: BrowserActions) {
    val title = state.crumbs.lastOrNull()?.label ?: state.shareName
    val hasPath = state.tab == BrowserTab.FILES && (state.hostName.isNotEmpty() || state.crumbs.size > 1)
    Box(Modifier.fillMaxWidth().height(BAR_HEIGHT)) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .align(if (hasPath) Alignment.TopStart else Alignment.CenterStart)
                .padding(top = if (hasPath) 6.dp else 0.dp),
        )
        if (hasPath) Breadcrumb(state, actions, Modifier.align(Alignment.BottomStart))
    }
}

/** What a [TopAppBar] is high: the title block fills it. */
private val BAR_HEIGHT = 64.dp

/** The text of the path sits this far above the foot of its 48 dp boxes, clear of the name above it. */
private val CRUMB_BASELINE_GAP = 6.dp

@Composable
private fun Breadcrumb(state: BrowserUiState, actions: BrowserActions, modifier: Modifier = Modifier) {
    val c = GanderTheme.colors
    // Every crumb but the last: the last is the title above.
    val crumbs = state.crumbs.dropLast(1)
    val hasHost = state.hostName.isNotEmpty()
    val listState = rememberLazyListState()
    LaunchedEffect(crumbs.size) { listState.scrollToItem(if (hasHost) crumbs.size else crumbs.lastIndex.coerceAtLeast(0)) }
    LazyRow(
        state = listState,
        modifier = modifier
            .fillMaxWidth()
            .testTag(BrowserTags.BREADCRUMB),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (hasHost) {
            item(key = "host") {
                Box(Modifier.height(48.dp), contentAlignment = Alignment.BottomStart) {
                    Row(
                        modifier = Modifier.padding(bottom = CRUMB_BASELINE_GAP).height(20.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(GanderIcons.Desktop, contentDescription = null, tint = c.text3, modifier = Modifier.size(16.dp))
                        Text(
                            text = state.hostName,
                            style = MaterialTheme.typography.labelLarge,
                            color = c.text3,
                            maxLines = 1,
                            modifier = Modifier.padding(start = 6.dp),
                        )
                    }
                }
            }
        }
        itemsIndexed(crumbs, key = { _, crumb -> crumb.path }) { index, crumb ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (index > 0 || hasHost) {
                    Box(Modifier.height(48.dp), contentAlignment = Alignment.BottomStart) {
                        Icon(
                            GanderIcons.Chevron,
                            contentDescription = null,
                            tint = c.text3,
                            modifier = Modifier.padding(bottom = CRUMB_BASELINE_GAP + 2.dp).size(16.dp),
                        )
                    }
                }
                // A 48 x 48 dp (at least) box to touch, a compact word to look at.
                Box(
                    modifier = Modifier
                        .height(48.dp)
                        .widthIn(min = 48.dp)
                        .clickable(role = Role.Button) { actions.onCrumbClick(crumb.path) }
                        .padding(horizontal = 6.dp),
                    contentAlignment = Alignment.BottomStart,
                ) {
                    Text(
                        text = crumb.label,
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.Medium,
                        color = c.text2,
                        maxLines = 1,
                        modifier = Modifier.padding(bottom = CRUMB_BASELINE_GAP).height(20.dp).wrapContentHeight(Alignment.CenterVertically),
                    )
                }
            }
        }
    }
}

@Composable
private fun sortOrderLabel(sort: SortSpec): String {
    val asc = sort.order == SortOrder.ASC
    return stringResource(
        when (sort.field) {
            SortField.NAME, SortField.KIND -> if (asc) R.string.sort_order_az else R.string.sort_order_za
            SortField.MTIME -> if (asc) R.string.sort_order_oldest else R.string.sort_order_newest
            SortField.SIZE -> if (asc) R.string.sort_order_smallest else R.string.sort_order_largest
        },
    )
}

private fun sortLabel(field: SortField): Int = when (field) {
    SortField.NAME -> R.string.sort_name
    SortField.MTIME -> R.string.sort_modified
    SortField.SIZE -> R.string.sort_size
    SortField.KIND -> R.string.sort_kind
}

private fun kindsLabel(kinds: KindsFilter): Int = when (kinds) {
    KindsFilter.ALL -> R.string.filter_all
    KindsFilter.FILES -> R.string.filter_files
    KindsFilter.FOLDERS -> R.string.filter_folders
}

/** "Name, A to Z" and the kinds filter, both opening the sort and filter sheet (mockup 14). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SortChips(state: BrowserUiState, onOpen: () -> Unit) {
    val sortText = stringResource(R.string.browser_sort_chip, stringResource(sortLabel(state.sort.field)), sortOrderLabel(state.sort))
    val sortDescription = stringResource(R.string.browser_sort)
    val filterText = stringResource(kindsLabel(state.kinds))
    val filterDescription = stringResource(R.string.browser_filter)
    // A row that wraps, not one that scrolls: a long label or a large font must not run a chip off the edge.
    FlowRow(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        GanderChip(
            text = sortText,
            icon = GanderIcons.Sort,
            style = ChipStyle.OUTLINED,
            selected = false,
            onClick = onOpen,
            modifier = Modifier.semantics {
                contentDescription = sortDescription
                stateDescription = sortText
            },
        )
        GanderChip(
            text = filterText,
            icon = GanderIcons.Filter,
            style = if (state.kinds == KindsFilter.ALL) ChipStyle.OUTLINED else ChipStyle.SELECTED,
            selected = state.kinds != KindsFilter.ALL,
            onClick = onOpen,
            modifier = Modifier.semantics {
                contentDescription = filterDescription
                stateDescription = filterText
            },
        )
    }
}

/** Sort and filter (mockup 14): sort field radios, the order, files and folders. Remembered per share. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
private fun SortSheet(state: BrowserUiState, actions: BrowserActions, onDismiss: () -> Unit) {
    val c = GanderTheme.colors
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = c.surface,
        scrimColor = c.scrim,
        modifier = Modifier.testTag(BrowserTags.SORT_SHEET),
    ) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 16.dp)) {
            Text(
                stringResource(R.string.browser_sort_title),
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 4.dp),
            )
            SectionHeader(stringResource(R.string.browser_sort_by), padding = PaddingValues(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 4.dp))
            SortField.entries.forEach { field ->
                val on = field == state.sort.field
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .selectable(selected = on, role = Role.RadioButton) { actions.onSortField(field) }
                        .heightIn(min = 48.dp)
                        .padding(horizontal = 20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    RadioButton(
                        selected = on,
                        onClick = null,
                        colors = RadioButtonDefaults.colors(selectedColor = c.primary, unselectedColor = c.outline),
                    )
                    Text(stringResource(sortLabel(field)), style = MaterialTheme.typography.bodyLarge)
                }
            }
            val asc = state.sort.order == SortOrder.ASC
            val ascLabel = sortOrderLabel(state.sort.copy(order = SortOrder.ASC))
            val descLabel = sortOrderLabel(state.sort.copy(order = SortOrder.DESC))
            Segmented(
                options = listOf(SegmentOption(ascLabel, if (asc) GanderIcons.Check else null), SegmentOption(descLabel, if (!asc) GanderIcons.Check else null)),
                selectedIndex = if (asc) 0 else 1,
                // Choosing the current field again flips the order (the ViewModel's rule).
                onSelect = { index -> if ((index == 0) != asc) actions.onSortField(state.sort.field) },
                modifier = Modifier.padding(start = 20.dp),
            )
            SectionHeader(stringResource(R.string.browser_show))
            FlowRow(
                modifier = Modifier.padding(horizontal = 20.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                KindsFilter.entries.forEach { kinds ->
                    ChoiceChip(
                        text = stringResource(kindsLabel(kinds)),
                        selected = kinds == state.kinds,
                        onClick = { actions.onKinds(kinds) },
                    )
                }
            }
            Text(
                stringResource(R.string.browser_sort_note),
                style = MaterialTheme.typography.bodySmall,
                color = c.text3,
                modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 12.dp),
            )
        }
    }
}

/** The multi-select bar (mockup 15): what cannot be selected, and Fetch with the count. */
@Composable
private fun SelectionBar(state: BrowserUiState, actions: BrowserActions) {
    val c = GanderTheme.colors
    val fetch = actions.onFetchSelected ?: return
    Surface(color = c.surface2) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                stringResource(if (state.canFetch) R.string.selection_folders_note else R.string.selection_fetch_denied),
                style = MaterialTheme.typography.bodySmall,
                color = if (state.canFetch) c.text2 else c.bad,
                modifier = Modifier.weight(1f),
            )
            GanderButton(
                text = pluralStringResource(R.plurals.selection_fetch_count, state.selection.size, state.selection.size),
                icon = GanderIcons.Fetch,
                onClick = fetch,
                enabled = state.canFetch,
                kind = ButtonKind.PRIMARY,
                modifier = Modifier.testTag(BrowserTags.FETCH_SELECTED),
            )
        }
    }
}

// Bodies --------------------------------------------------------------------------------------------

/**
 * Loading (mockup 12, loading state): skeleton rows that match the real rows, and nothing at all
 * for the first 300 ms, so a quick answer never flashes a placeholder. This is the screen's only
 * loading signal.
 */
@Composable
private fun LoadingRows() {
    DelayedSkeleton(modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            val titles = listOf(168.dp, 132.dp, 200.dp, 148.dp, 184.dp, 120.dp, 160.dp, 140.dp)
            repeat(titles.size) { index ->
                SkeletonRow(titleWidth = titles[index], detailWidth = if (index % 3 == 0) 96.dp else 120.dp)
            }
        }
    }
}

/** A banner line inside the browser: muted info, or an error with Retry. */
@Composable
private fun InlineNote(text: String, modifier: Modifier = Modifier, isError: Boolean = false, retry: (() -> Unit)? = null) {
    Banner(
        tone = if (isError) BannerTone.BAD else BannerTone.INFO,
        modifier = modifier.padding(horizontal = 16.dp, vertical = 4.dp),
    ) {
        Text(text, style = MaterialTheme.typography.bodyMedium)
        if (retry != null) BannerAction(stringResource(R.string.action_retry), retry)
    }
}

/** The Files tab: the open folder with its snapshot, error and paging states. */
@Composable
private fun FilesBody(state: BrowserUiState, actions: BrowserActions, highlightedPath: String?) {
    val listing = state.listing
    val notice = listing.notice
    val hostLabel = state.hostName.ifEmpty { state.shareName }
    Column(modifier = Modifier.fillMaxSize()) {
        if (notice is FolderNotice.Offline) {
            // Offline is visible (spec 2026-12-10): this is the saved copy, with its age and Retry.
            Banner(
                tone = BannerTone.WARN,
                icon = GanderIcons.Cloud,
                // "Cached 2 hr. ago · Can't reach studio-pc": the same words as the shared folders' banner.
                title = stringResource(R.string.browser_offline_cached_title, relativeTimeText(notice.cachedAtMillis), hostLabel),
                modifier = Modifier
                    .padding(horizontal = 16.dp, vertical = 4.dp)
                    .testTag(BrowserTags.CACHED),
            ) {
                Text(stringResource(R.string.browser_offline_fix), style = MaterialTheme.typography.bodyMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    BannerAction(stringResource(R.string.action_retry), actions.onRefresh)
                    actions.onConnectionHelp?.let { help -> BannerAction(stringResource(R.string.connection_help), help) }
                }
            }
        }
        // A failed refresh over entries that are already on screen: keep them, say why.
        if (notice is FolderNotice.RefreshFailed) {
            InlineNote(
                text = stringResource(R.string.browser_refresh_failed) + " " + notice.error.text(),
                isError = true,
                retry = actions.onRefresh,
            )
        }
        Box(modifier = Modifier.weight(1f)) {
            when {
                notice is FolderNotice.NeverSaved -> ErrorPanel(
                    error = listing.error ?: UiError(UiErrorKind.OFFLINE),
                    onRetry = actions.onRefresh,
                    onHelp = actions.onConnectionHelp,
                    message = stringResource(R.string.offline_never_saved, hostLabel),
                    modifier = Modifier.fillMaxSize().testTag(BrowserTags.NEVER_SAVED),
                )
                listing.error != null && !listing.loaded ->
                    ErrorPanel(listing.error, onRetry = actions.onRefresh, modifier = Modifier.fillMaxSize())
                !listing.loaded -> LoadingRows()
                listing.entries.isEmpty() -> EmptyMessage(
                    stringResource(
                        if (state.kinds == KindsFilter.ALL) R.string.browser_empty_folder else R.string.browser_empty_filtered,
                    ),
                    onRefresh = actions.onRefresh,
                )
                else -> EntryCollection(
                    state = state,
                    entries = listing.entries,
                    showFolder = false,
                    canLoadMore = listing.nextCursor != null && listing.appendError == null,
                    actions = actions,
                    highlightedPath = highlightedPath,
                    footer = { ListingFooter(state, actions) },
                )
            }
        }
    }
}

@Composable
private fun ListingFooter(state: BrowserUiState, actions: BrowserActions) {
    val listing = state.listing
    Column(modifier = Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        if (listing.loadingMore) {
            GanderProgress(fraction = null, modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp))
        }
        listing.appendError?.let {
            InlineNote(
                text = stringResource(R.string.browser_page_failed) + " " + it.text(),
                isError = true,
                retry = actions.onRetryLoadMore,
            )
        }
        if (listing.truncated) {
            InlineNote(pluralStringResource(R.plurals.browser_truncated, listing.entries.size, listing.entries.size))
        }
        if (listing.unlistable > 0) {
            InlineNote(pluralStringResource(R.plurals.browser_unlistable, listing.unlistable, listing.unlistable))
        }
        if (listing.cacheIncomplete && listing.cachedAtMillis != null) {
            Text(
                stringResource(R.string.browser_cache_incomplete),
                style = MaterialTheme.typography.bodySmall,
                color = GanderTheme.colors.text3,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            )
        }
    }
}

@Composable
private fun RecentBody(state: BrowserUiState, actions: BrowserActions, highlightedPath: String?) {
    val recent = state.recent
    Column(modifier = Modifier.fillMaxSize()) {
        if (recent.partial) {
            InlineNote(stringResource(R.string.browser_recent_partial), modifier = Modifier.testTag(BrowserTags.PARTIAL))
        }
        Box(modifier = Modifier.weight(1f)) {
            when {
                recent.error != null && !recent.loaded ->
                    ErrorPanel(recent.error, onRetry = actions.onRefresh, modifier = Modifier.fillMaxSize())
                !recent.loaded -> LoadingRows()
                recent.entries.isEmpty() ->
                    EmptyMessage(stringResource(R.string.browser_recent_empty), onRefresh = actions.onRefresh)
                else -> EntryCollection(
                    state = state,
                    entries = recent.entries,
                    showFolder = true,
                    canLoadMore = false,
                    actions = actions,
                    highlightedPath = highlightedPath,
                    footer = {},
                )
            }
        }
    }
}

@Composable
private fun SearchBody(state: BrowserUiState, actions: BrowserActions, highlightedPath: String?) {
    val search = state.search
    Column(modifier = Modifier.fillMaxSize()) {
        SearchFilterBar(
            filters = search.filters,
            onChange = actions.onSearchFilters,
            leading = {
                val all = actions.onSearchAllShares
                if (all != null) {
                    GanderChip(
                        text = stringResource(R.string.search_all_shares),
                        icon = GanderIcons.Search,
                        style = ChipStyle.OUTLINED,
                        selected = false,
                        onClick = { all(search.text.trim()) },
                        modifier = Modifier.testTag(SearchTags.ALL_SHARES),
                    )
                }
                if (state.canSearchInside) SearchInsideChip(search.inFiles, actions.onSearchInFiles)
            },
        )
        if (search.searching || search.loadingMore) GanderProgress(fraction = null)
        if (search.searchedText != null && search.filteredOnPhone) FilteredOnPhoneNote()
        if (search.searchedText != null && search.namesOnly) {
            InlineNote(stringResource(R.string.browser_search_names_only), modifier = Modifier.testTag(BrowserTags.NAMES_ONLY))
        }
        if (search.searchedText != null && search.partial) {
            InlineNote(stringResource(R.string.browser_search_partial), modifier = Modifier.testTag(BrowserTags.PARTIAL))
        }
        Box(modifier = Modifier.weight(1f)) {
            when {
                search.error != null && search.searchedText == null ->
                    ErrorPanel(search.error, onRetry = actions.onRefresh, modifier = Modifier.fillMaxSize())
                search.text.isBlank() && state.recentSearches.isNotEmpty() ->
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                        RecentSearchList(
                            recent = state.recentSearches,
                            onUse = actions.onUseRecentSearch,
                            onRemove = actions.onRemoveRecentSearch,
                            onClear = actions.onClearRecentSearches,
                        )
                    }
                search.searchedText == null && search.text.isBlank() ->
                    EmptyMessage(
                        stringResource(if (search.inFiles) R.string.browser_search_prompt_inside else R.string.browser_search_prompt),
                        onRefresh = null,
                    )
                search.searchedText == null -> EmptyMessage(stringResource(R.string.browser_searching), onRefresh = null)
                search.entries.isEmpty() ->
                    EmptyMessage(stringResource(R.string.browser_search_empty, search.searchedText), onRefresh = null)
                else -> EntryCollection(
                    state = state,
                    entries = search.entries,
                    showFolder = true,
                    canLoadMore = search.nextCursor != null && search.error == null,
                    actions = actions,
                    highlightedPath = highlightedPath,
                    footer = { SearchFooter(search.error, actions) },
                )
            }
        }
    }
}

/** "Search inside files" (WP-66): a chip under the search field, selected while it is on. */
@Composable
private fun SearchInsideChip(on: Boolean, onChange: (Boolean) -> Unit) {
    GanderChip(
        text = stringResource(R.string.browser_search_inside),
        icon = GanderIcons.Doc,
        style = if (on) ChipStyle.SELECTED else ChipStyle.OUTLINED,
        selected = on,
        onClick = { onChange(!on) },
        modifier = Modifier.testTag(BrowserTags.SEARCH_INSIDE),
    )
}

@Composable
private fun SearchFooter(error: UiError?, actions: BrowserActions) {
    if (error != null) {
        InlineNote(
            text = stringResource(R.string.browser_page_failed) + " " + error.text(),
            isError = true,
            retry = actions.onLoadMore,
        )
    }
}

/** One sentence on a resting tile; pulling down asks the computer again (the empty path is refreshable too). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EmptyMessage(text: String, onRefresh: (() -> Unit)?) {
    val haptics = rememberGanderHaptics()
    val c = GanderTheme.colors
    val content: @Composable () -> Unit = {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(32.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                modifier = Modifier
                    .size(72.dp)
                    .clip(GanderShape.TileLarge)
                    .background(c.surface2),
                contentAlignment = Alignment.Center,
            ) {
                Icon(GanderIcons.Folder, contentDescription = null, tint = c.text3, modifier = Modifier.size(32.dp))
            }
            Text(
                text,
                style = MaterialTheme.typography.bodyLarge,
                color = c.text2,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 16.dp),
            )
        }
    }
    if (onRefresh == null) {
        content()
    } else {
        PullToRefreshBox(
            isRefreshing = false,
            onRefresh = {
                haptics.tick()
                onRefresh()
            },
            modifier = Modifier.fillMaxSize(),
        ) { content() }
    }
}

// The list and the grid -----------------------------------------------------------------------------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EntryCollection(
    state: BrowserUiState,
    entries: List<Entry>,
    showFolder: Boolean,
    canLoadMore: Boolean,
    actions: BrowserActions,
    highlightedPath: String?,
    footer: @Composable () -> Unit,
) {
    var pulled by remember { mutableStateOf(false) }
    val haptics = rememberGanderHaptics()
    val busy = state.listing.refreshing || state.recent.loading || state.search.searching
    LaunchedEffect(busy) { if (!busy) pulled = false }

    val displays = remember(entries, state.path, state.selection, showFolder, highlightedPath) {
        entries.map { entry ->
            val path = state.pathOf(entry)
            EntryDisplay(
                entry,
                path,
                selected = path in state.selection,
                selecting = state.selecting,
                showFolder = showFolder,
                highlighted = path == highlightedPath,
            )
        }
    }
    val grid = state.viewMode == ViewMode.GRID

    PullToRefreshBox(
        isRefreshing = pulled && busy,
        onRefresh = {
            pulled = true
            haptics.tick()
            actions.onRefresh()
        },
        modifier = Modifier.fillMaxSize(),
    ) {
        if (grid) {
            val gridState = rememberLazyGridState()
            LoadMoreEffect(
                key = displays.size,
                enabled = canLoadMore,
                threshold = loadMoreThreshold(displays.size),
                lastVisibleIndex = { gridState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1 },
                onLoadMore = actions.onLoadMore,
            )
            ThumbnailPrefetchEffect(displays, CELL_GLYPH_SIZE) {
                gridState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1
            }
            LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 156.dp),
                state = gridState,
                modifier = Modifier
                    .fillMaxSize()
                    .testTag(BrowserTags.GRID),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(displays, key = { it.path }) { display ->
                    EntryGridCell(
                        display = display,
                        onClick = { actions.onEntryClick(display.entry) },
                        onLongClick = { actions.onEntryLongClick(display.entry) },
                        modifier = itemMotion(),
                    )
                }
                item(span = { GridItemSpan(maxLineSpan) }) { footer() }
            }
        } else {
            val listState = rememberLazyListState()
            LoadMoreEffect(
                key = displays.size,
                enabled = canLoadMore,
                threshold = loadMoreThreshold(displays.size),
                lastVisibleIndex = { listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1 },
                onLoadMore = actions.onLoadMore,
            )
            ThumbnailPrefetchEffect(displays, ROW_GLYPH_SIZE) {
                listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1
            }
            LazyColumn(
                state = listState,
                modifier = Modifier
                    .fillMaxSize()
                    .testTag(BrowserTags.LIST),
            ) {
                listItems(displays, key = { it.path }) { display ->
                    EntryRow(
                        display = display,
                        onClick = { actions.onEntryClick(display.entry) },
                        onLongClick = { actions.onEntryLongClick(display.entry) },
                        modifier = itemMotion(),
                    )
                }
                item { footer() }
            }
        }
    }
}

/**
 * Calls [onLoadMore] once the last visible item passes [threshold], 70 % of what is loaded
 * ([loadMoreThreshold], cursor paging). Re-evaluates when [key] (the item count) changes, so a page that leaves the end still
 * in view asks for the next one.
 */
@Composable
private fun LoadMoreEffect(
    key: Any?,
    enabled: Boolean,
    threshold: Int,
    lastVisibleIndex: () -> Int,
    onLoadMore: () -> Unit,
) {
    val currentLoadMore by rememberUpdatedState(onLoadMore)
    LaunchedEffect(key, enabled, threshold) {
        if (!enabled) return@LaunchedEffect
        snapshotFlow(lastVisibleIndex).collect { last ->
            if (last >= threshold.coerceAtLeast(0)) currentLoadMore()
        }
    }
}
