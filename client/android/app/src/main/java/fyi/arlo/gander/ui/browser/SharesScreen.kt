package fyi.arlo.gander.ui.browser

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.browse.EntryTarget
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.core.net.protocol.ShareInfo
import fyi.arlo.gander.ui.common.ErrorPanel
import fyi.arlo.gander.ui.common.relativeTimeText
import fyi.arlo.gander.ui.common.text
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerAction
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.CardSurface
import fyi.arlo.gander.ui.components.ChipStyle
import fyi.arlo.gander.ui.components.DelayedSkeleton
import fyi.arlo.gander.ui.components.EmptyState
import fyi.arlo.gander.ui.components.GanderChip
import fyi.arlo.gander.ui.components.GanderIconButton
import fyi.arlo.gander.ui.components.GanderTopBar
import fyi.arlo.gander.ui.components.SectionHeader
import fyi.arlo.gander.ui.components.Shimmer
import fyi.arlo.gander.ui.components.TypeTile
import fyi.arlo.gander.ui.components.itemMotion
import fyi.arlo.gander.ui.shell.screenGutter
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderShape
import fyi.arlo.gander.ui.theme.GanderTheme

object SharesTags {
    fun card(shareId: String) = "share-card-$shareId"
}

/**
 * Shares of one host: the entry point to a browser. `shares.updated` refreshes it while visible.
 * With [search] the top bar offers "Search everywhere" (spec 2026-12-10): every share of every
 * paired computer; a tapped result goes to [onOpenResult] (folders open in the browser, files in
 * the file sheet). [onConnectionHelp] is offered when the computer can't be reached.
 */
@Composable
fun SharesScreen(
    viewModel: SharesViewModel,
    onBack: () -> Unit,
    onOpenShare: (shareId: String) -> Unit,
    modifier: Modifier = Modifier,
    header: @Composable () -> Unit = {},
    search: SearchEverywhereViewModel? = null,
    onOpenResult: (EntryTarget) -> Unit = {},
    onConnectionHelp: (() -> Unit)? = null,
    rowScope: ShareRowScope? = null,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(viewModel, lifecycleOwner) {
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { viewModel.watchEvents() }
    }
    val everywhere = search?.uiState?.collectAsStateWithLifecycle()?.value
    val currentOpenResult by rememberUpdatedState(onOpenResult)
    val everywhereActions = remember(search) {
        search?.let { vm -> EverywhereActions.of(vm) { group, entry -> currentOpenResult(vm.targetOf(group, entry)) } }
    }
    BackHandler(enabled = everywhere?.active == true) { search?.close() }
    SharesContent(
        state = state,
        onBack = onBack,
        onOpenShare = onOpenShare,
        onRefresh = viewModel::refresh,
        modifier = modifier,
        everywhere = everywhere,
        everywhereActions = everywhereActions,
        onConnectionHelp = onConnectionHelp,
        rowScope = rowScope,
        header = header,
    )
}

/** Stateless Shares screen (mockup 11): full-bleed folder rows with their permission chips. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SharesContent(
    state: SharesUiState,
    onBack: () -> Unit,
    onOpenShare: (shareId: String) -> Unit,
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
    /** Drawn above the list (the one-time update question). */
    header: @Composable () -> Unit = {},
    everywhere: EverywhereState? = null,
    everywhereActions: EverywhereActions? = null,
    onConnectionHelp: (() -> Unit)? = null,
    rowScope: ShareRowScope? = null,
) {
    var pulled by remember { mutableStateOf(false) }
    val gutter = screenGutter()
    val searching = everywhere?.active == true && everywhereActions != null
    LaunchedEffect(state.refreshing) { if (!state.refreshing) pulled = false }

    Scaffold(
        modifier = modifier,
        containerColor = GanderTheme.colors.bg,
        topBar = {
            if (searching) {
                EverywhereSearchBar(everywhere!!, everywhereActions!!)
            } else {
                GanderTopBar(
                    title = state.hostName,
                    subtitle = stringResource(R.string.shares_subtitle),
                    navigationIcon = GanderIcons.Back,
                    navigationDescription = stringResource(R.string.action_back),
                    onNavigate = onBack,
                    modifier = Modifier.statusBarsPadding(),
                ) {
                    everywhereActions?.let { GanderIconButton(GanderIcons.Search, stringResource(R.string.search_all_shares), it.onOpen) }
                }
            }
        },
    ) { innerPadding ->
        if (searching) {
            // Search everywhere replaces the list of shares until it is closed.
            val body = Modifier.fillMaxSize().padding(innerPadding)
            if (rowScope != null) {
                EverywhereBody(everywhere!!, everywhereActions!!, body, rowScope)
            } else {
                EverywhereBody(everywhere!!, everywhereActions!!, body)
            }
            return@Scaffold
        }
        PullToRefreshBox(
            isRefreshing = pulled && state.refreshing,
            onRefresh = {
                pulled = true
                onRefresh()
            },
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            when {
                state.loading -> DelayedSkeleton { SharesSkeleton() }

                state.shares.isEmpty() && state.error != null -> Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.Center,
                ) { ErrorPanel(state.error, onRetry = onRefresh, modifier = Modifier.fillMaxWidth(), onHelp = onConnectionHelp) }

                state.shares.isEmpty() -> Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.Center,
                ) {
                    EmptyState(
                        title = stringResource(R.string.shares_empty_title),
                        body = stringResource(R.string.shares_empty_body),
                        visual = { TypeTile(GanderIcons.Folder, folder = true, size = 64.dp, iconSize = 32.dp) },
                    )
                }

                else -> LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    item { header() }
                    state.cachedAtMillis?.let { cachedAt ->
                        item {
                            Banner(
                                tone = BannerTone.WARN,
                                icon = GanderIcons.Cloud,
                                // "Cached 2 hr. ago" is the banner's title, not a chip inside it: a chip
                                // in a banner is a second box with a second set of edges to clip.
                                title = stringResource(R.string.cached_chip, relativeTimeText(cachedAt)),
                                modifier = Modifier.padding(horizontal = gutter, vertical = 4.dp),
                            ) {
                                Text(stringResource(R.string.cached_hint), style = MaterialTheme.typography.bodyMedium)
                                BannerAction(stringResource(R.string.action_retry), onRefresh)
                            }
                        }
                    }
                    state.error?.let { error ->
                        item {
                            Banner(
                                tone = BannerTone.BAD,
                                text = error.text(),
                                modifier = Modifier.padding(horizontal = gutter, vertical = 4.dp),
                            )
                        }
                    }
                    item {
                        SectionHeader(
                            stringResource(R.string.shares_section),
                            padding = PaddingValues(start = gutter + 4.dp, end = gutter + 4.dp, top = 6.dp, bottom = 6.dp),
                        )
                    }
                    items(state.shares, key = { it.id }) { share ->
                        ShareCard(
                            share,
                            onClick = { onOpenShare(share.id) },
                            modifier = Modifier.padding(horizontal = gutter).then(itemMotion()),
                        )
                    }
                    item {
                        Text(
                            stringResource(R.string.shares_footer, state.hostName),
                            style = MaterialTheme.typography.bodySmall,
                            color = GanderTheme.colors.text3,
                            modifier = Modifier.padding(horizontal = gutter + 4.dp, vertical = 4.dp),
                        )
                    }
                }
            }
        }
    }
}

/**
 * One shared folder as a card (radius 16, e1): folder tile, name, the computer's path in mono, and
 * the three permission chips (filled when allowed, crossed out when not).
 */
@Composable
fun ShareCard(share: ShareInfo, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val canList = Permission.LIST in share.permissions
    val c = GanderTheme.colors
    CardSurface(
        modifier = modifier.fillMaxWidth().testTag(SharesTags.card(share.id)),
        onClick = if (canList) onClick else null,
    ) {
        Row(
            modifier = Modifier.padding(start = 16.dp, end = 12.dp, top = 16.dp, bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalAlignment = Alignment.Top,
        ) {
            Box(
                modifier = Modifier.size(48.dp).clip(GanderShape.Tile).background(c.surface3),
                contentAlignment = Alignment.Center,
            ) {
                Icon(GanderIcons.Folder, contentDescription = null, tint = c.text, modifier = Modifier.size(24.dp))
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(share.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                share.pathDisplay?.let {
                    Text(it, style = GanderTheme.type.mono, color = c.text3, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                }
                if (canList) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(top = 8.dp)) {
                        PermissionChip(stringResource(R.string.permission_preview), GanderIcons.Preview, Permission.PREVIEW in share.permissions)
                        PermissionChip(stringResource(R.string.permission_fetch), GanderIcons.Fetch, Permission.FETCH in share.permissions)
                        PermissionChip(stringResource(R.string.permission_stream), GanderIcons.Stream, Permission.STREAM in share.permissions)
                    }
                } else {
                    Text(
                        stringResource(R.string.share_no_list),
                        style = MaterialTheme.typography.bodySmall,
                        color = c.bad,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
            if (canList) {
                Icon(
                    GanderIcons.Chevron,
                    contentDescription = null,
                    tint = c.text3,
                    modifier = Modifier.align(Alignment.CenterVertically),
                )
            }
        }
    }
}

/** What loading looks like: three cards of the real size, shown only if the list takes longer than 300 ms. */
@Composable
private fun SharesSkeleton() {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = screenGutter(), vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        repeat(3) {
            CardSurface(Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier.padding(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Shimmer(Modifier.size(48.dp), GanderShape.Tile)
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Shimmer(Modifier.width(140.dp).height(14.dp))
                        Shimmer(Modifier.width(200.dp).height(10.dp))
                        Shimmer(Modifier.width(120.dp).height(22.dp), GanderShape.ChipSmall)
                    }
                }
            }
        }
    }
}

/** A permission chip: filled when allowed, crossed out (and announced "not allowed") when not. */
@Composable
fun PermissionChip(label: String, icon: ImageVector, allowed: Boolean) {
    val notAllowed = stringResource(R.string.permission_not_allowed, label)
    GanderChip(
        text = label,
        icon = icon,
        small = true,
        style = if (allowed) ChipStyle.FILLED else ChipStyle.NOT_ALLOWED,
        modifier = if (allowed) Modifier else Modifier.semantics { contentDescription = notAllowed },
    )
}
