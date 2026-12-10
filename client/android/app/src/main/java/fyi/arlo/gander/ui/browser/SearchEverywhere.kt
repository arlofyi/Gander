package fyi.arlo.gander.ui.browser

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.browse.SearchFilters
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.ui.common.text
import fyi.arlo.gander.ui.components.Banner
import fyi.arlo.gander.ui.components.BannerTone
import fyi.arlo.gander.ui.components.GanderIconButton
import fyi.arlo.gander.ui.components.GanderProgress
import fyi.arlo.gander.ui.components.SectionHeader
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderTheme

/** What the "search everywhere" UI can ask for; [SearchEverywhereViewModel] provides it. */
class EverywhereActions(
    val onOpen: () -> Unit = {},
    val onClose: () -> Unit = {},
    val onText: (String) -> Unit = {},
    val onSubmit: () -> Unit = {},
    val onFilters: (SearchFilters) -> Unit = {},
    val onUseRecent: (String) -> Unit = {},
    val onRemoveRecent: (String) -> Unit = {},
    val onClearRecent: () -> Unit = {},
    val onRetry: () -> Unit = {},
    val onToggleGroup: (String) -> Unit = {},
    val onLoadMore: (String) -> Unit = {},
    val onOpenResult: (ShareResults, Entry) -> Unit = { _, _ -> },
) {
    companion object {
        fun of(viewModel: SearchEverywhereViewModel, onOpenResult: (ShareResults, Entry) -> Unit) = EverywhereActions(
            onOpen = viewModel::open,
            onClose = viewModel::close,
            onText = viewModel::onTextChange,
            onSubmit = viewModel::submit,
            onFilters = viewModel::setFilters,
            onUseRecent = viewModel::useRecent,
            onRemoveRecent = viewModel::removeRecent,
            onClearRecent = viewModel::clearRecent,
            onRetry = viewModel::retry,
            onToggleGroup = viewModel::toggleExpanded,
            onLoadMore = viewModel::loadMore,
            onOpenResult = onOpenResult,
        )
    }
}

/** Wraps the rows of one share so they can draw that share's thumbnails; the default draws glyphs only. */
typealias ShareRowScope = @Composable (hostId: String, shareId: String, content: @Composable () -> Unit) -> Unit

private val NoRowScope: ShareRowScope = { _, _, content -> content() }

/** The top bar while searching everywhere: back closes the search, the field has focus. */
@Composable
fun EverywhereSearchBar(state: EverywhereState, actions: EverywhereActions) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val c = GanderTheme.colors
    Row(
        modifier = Modifier
            .statusBarsPadding()
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        GanderIconButton(GanderIcons.Back, stringResource(R.string.browser_search_close), actions.onClose)
        TextField(
            value = state.text,
            onValueChange = actions.onText,
            modifier = Modifier
                .weight(1f)
                .focusRequester(focus)
                .testTag(SearchTags.EVERYWHERE_FIELD),
            placeholder = { Text(stringResource(R.string.search_all_shares), color = c.text3) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { actions.onSubmit() }),
            trailingIcon = {
                if (state.text.isNotEmpty()) {
                    IconButton(onClick = { actions.onText("") }) {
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
}

/** Results of a search of every share, grouped by share and filled in as each one answers. */
@Composable
fun EverywhereBody(
    state: EverywhereState,
    actions: EverywhereActions,
    modifier: Modifier = Modifier,
    rowScope: ShareRowScope = NoRowScope,
) {
    val hosts = remember(state.groups) { state.groups.map { it.hostId }.toSet().size }
    Column(modifier = modifier.fillMaxSize()) {
        SearchFilterBar(state.filters, actions.onFilters)
        if (state.searching) GanderProgress(fraction = null)
        when {
            state.showRecent && state.recent.isNotEmpty() -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                RecentSearchList(state.recent, actions.onUseRecent, actions.onRemoveRecent, actions.onClearRecent)
            }
            state.searchedText == null -> CenteredNote(stringResource(R.string.search_everywhere_prompt))
            state.noMatches && state.hostFailures.isEmpty() ->
                CenteredNote(stringResource(R.string.search_everywhere_empty, state.searchedText))
            else -> LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
                items(state.hostFailures, key = { "fail-${it.hostId}" }) { failure ->
                    Banner(
                        tone = BannerTone.WARN,
                        title = stringResource(R.string.search_host_failed, failure.hostName),
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                    ) {
                        Text(failure.error.text(), style = MaterialTheme.typography.bodyMedium)
                        TextButton(onClick = actions.onRetry, contentPadding = PaddingValues(horizontal = 0.dp)) {
                            Text(stringResource(R.string.action_retry), fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
                if (state.noMatches) {
                    item(key = "none") { CenteredNote(stringResource(R.string.search_everywhere_empty, state.searchedText)) }
                }
                state.visibleGroups.forEach { group ->
                    item(key = "head-${group.key}") {
                        SectionHeader(
                            text = if (hosts > 1) stringResource(R.string.search_group_title, group.shareName, group.hostName) else group.shareName,
                            trailing = if (group.searching) null else group.entries.size.toString() + if (group.nextCursor != null) "+" else "",
                            modifier = Modifier.testTag(SearchTags.group(group.key)),
                        )
                    }
                    items(group.shown, key = { "${group.key}|${it.path ?: it.name}" }) { entry ->
                        rowScope(group.hostId, group.shareId) {
                            EntryRow(
                                display = EntryDisplay(entry, entry.path ?: entry.name, showFolder = true),
                                onClick = { actions.onOpenResult(group, entry) },
                                onLongClick = {},
                            )
                        }
                    }
                    item(key = "foot-${group.key}") { GroupFooter(group, actions) }
                }
            }
        }
    }
}

@Composable
private fun GroupFooter(group: ShareResults, actions: EverywhereActions) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
        if (group.searching || group.loadingMore) {
            GanderProgress(fraction = null, modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp))
        }
        group.error?.let { error ->
            Banner(tone = BannerTone.BAD, modifier = Modifier.padding(vertical = 4.dp)) {
                Text(error.text(), style = MaterialTheme.typography.bodyMedium)
                TextButton(onClick = actions.onRetry, contentPadding = PaddingValues(horizontal = 0.dp)) {
                    Text(stringResource(R.string.action_retry), fontWeight = FontWeight.SemiBold)
                }
            }
        }
        if (group.filteredOnPhone) FilteredOnPhoneNote(Modifier.padding(horizontal = 0.dp))
        if (group.partial) {
            Text(
                stringResource(R.string.search_group_partial),
                style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.5.sp),
                color = GanderTheme.colors.text3,
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            when {
                group.hiddenCount > 0 -> TextButton(onClick = { actions.onToggleGroup(group.key) }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(pluralStringResource(R.plurals.search_group_more, group.hiddenCount, group.hiddenCount))
                }
                group.expanded && group.entries.size > ShareResults.COLLAPSED ->
                    TextButton(onClick = { actions.onToggleGroup(group.key) }, modifier = Modifier.heightIn(min = 48.dp)) {
                        Text(stringResource(R.string.search_group_less))
                    }
            }
            if (group.hiddenCount == 0 && group.nextCursor != null && !group.loadingMore && group.error == null) {
                TextButton(onClick = { actions.onLoadMore(group.key) }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.search_group_load_more))
                }
            }
        }
    }
}

@Composable
private fun CenteredNote(text: String) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(GanderIcons.Search, contentDescription = null, tint = GanderTheme.colors.text3, modifier = Modifier.size(40.dp))
        Text(
            text,
            style = MaterialTheme.typography.bodyLarge,
            color = GanderTheme.colors.text2,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 12.dp),
        )
    }
}
