package fyi.arlo.gander.ui.browser

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fyi.arlo.gander.R
import fyi.arlo.gander.core.data.browse.FileTypeGroup
import fyi.arlo.gander.core.data.browse.KindsFilter
import fyi.arlo.gander.core.data.browse.ModifiedWithin
import fyi.arlo.gander.core.data.browse.SearchFilters
import fyi.arlo.gander.core.data.browse.SearchSort
import fyi.arlo.gander.ui.components.ChipStyle
import fyi.arlo.gander.ui.components.GanderChip
import fyi.arlo.gander.ui.components.GanderIconButton
import fyi.arlo.gander.ui.components.SectionHeader
import fyi.arlo.gander.ui.theme.GanderIcons
import fyi.arlo.gander.ui.theme.GanderTheme

/** Test tags of the search filters and recent searches (spec 2026-12-10, Part 3). */
object SearchTags {
    const val FILTER_TYPE = "search-filter-type"
    const val FILTER_MODIFIED = "search-filter-modified"
    const val FILTER_KIND = "search-filter-kind"
    const val FILTER_SORT = "search-filter-sort"
    const val FILTERED_ON_PHONE = "search-filtered-on-phone"
    const val RECENT = "search-recent"
    const val RECENT_CLEAR = "search-recent-clear"
    const val ALL_SHARES = "search-all-shares"
    const val EVERYWHERE_FIELD = "search-everywhere-field"

    fun recent(text: String) = "search-recent-$text"
    fun group(key: String) = "search-group-$key"
}

fun FileTypeGroup.label(): Int = when (this) {
    FileTypeGroup.IMAGE -> R.string.type_image
    FileTypeGroup.VIDEO -> R.string.type_video
    FileTypeGroup.AUDIO -> R.string.type_audio
    FileTypeGroup.DOCUMENT -> R.string.type_document
    FileTypeGroup.PDF -> R.string.type_pdf
    FileTypeGroup.SPREADSHEET -> R.string.type_spreadsheet
    FileTypeGroup.PRESENTATION -> R.string.type_presentation
    FileTypeGroup.TEXT -> R.string.type_text
    FileTypeGroup.CODE -> R.string.type_code
    FileTypeGroup.ARCHIVE -> R.string.type_archive
}

private fun ModifiedWithin.label(): Int = when (this) {
    ModifiedWithin.ANY -> R.string.modified_any
    ModifiedWithin.TODAY -> R.string.modified_today
    ModifiedWithin.DAYS_7 -> R.string.modified_7_days
    ModifiedWithin.DAYS_30 -> R.string.modified_30_days
    ModifiedWithin.THIS_YEAR -> R.string.modified_this_year
}

private fun SearchSort.label(): Int = when (this) {
    SearchSort.RELEVANCE -> R.string.search_sort_relevance
    SearchSort.MODIFIED -> R.string.search_sort_modified
    SearchSort.NAME -> R.string.search_sort_name
    SearchSort.SIZE -> R.string.search_sort_size
}

private fun KindsFilter.searchLabel(): Int = when (this) {
    KindsFilter.ALL -> R.string.filter_all
    KindsFilter.FILES -> R.string.filter_files
    KindsFilter.FOLDERS -> R.string.filter_folders
}

/**
 * The search filter chips: Type (several groups), Modified, Folders only / Files only, and Sort.
 * Each chip opens a short menu; a chip that narrows the search is drawn selected.
 */
@Composable
fun SearchFilterBar(
    filters: SearchFilters,
    onChange: (SearchFilters) -> Unit,
    modifier: Modifier = Modifier,
    leading: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, top = 6.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading?.invoke()
        TypeChip(filters, onChange)
        val modifiedText = if (filters.modified == ModifiedWithin.ANY) {
            stringResource(R.string.search_filter_modified)
        } else {
            stringResource(filters.modified.label())
        }
        MenuChip(
            text = modifiedText,
            icon = GanderIcons.Clock,
            active = filters.modified != ModifiedWithin.ANY,
            description = stringResource(R.string.search_filter_modified),
            tag = SearchTags.FILTER_MODIFIED,
            options = ModifiedWithin.entries,
            isSelected = { it == filters.modified },
            optionLabel = { stringResource(it.label()) },
            onPick = { onChange(filters.copy(modified = it)) },
        )
        MenuChip(
            text = stringResource(filters.kinds.searchLabel()),
            icon = GanderIcons.Filter,
            active = filters.kinds != KindsFilter.ALL,
            description = stringResource(R.string.browser_filter),
            tag = SearchTags.FILTER_KIND,
            options = KindsFilter.entries,
            isSelected = { it == filters.kinds },
            optionLabel = { stringResource(it.searchLabel()) },
            onPick = { onChange(filters.copy(kinds = it)) },
        )
        MenuChip(
            text = stringResource(filters.sort.label()),
            icon = GanderIcons.Sort,
            active = false,
            description = stringResource(R.string.browser_sort),
            tag = SearchTags.FILTER_SORT,
            options = SearchSort.entries,
            isSelected = { it == filters.sort },
            optionLabel = { stringResource(it.label()) },
            onPick = { onChange(filters.copy(sort = it)) },
        )
    }
}

@Composable
private fun TypeChip(filters: SearchFilters, onChange: (SearchFilters) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val types = filters.types
    val text = when (types.size) {
        0 -> stringResource(R.string.search_filter_type)
        1 -> stringResource(types.first().label())
        else -> pluralStringResource(R.plurals.search_filter_type_count, types.size, types.size)
    }
    val description = stringResource(R.string.search_filter_type)
    Box {
        GanderChip(
            text = text,
            icon = GanderIcons.File,
            style = if (types.isEmpty()) ChipStyle.OUTLINED else ChipStyle.SELECTED,
            selected = types.isNotEmpty(),
            onClick = { open = true },
            modifier = Modifier
                .testTag(SearchTags.FILTER_TYPE)
                .semantics {
                    stateDescription = text
                    contentDescription = description
                },
        )
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = GanderTheme.colors.surface2) {
            FileTypeGroup.entries.forEach { group ->
                val on = group in types
                DropdownMenuItem(
                    text = { Text(stringResource(group.label())) },
                    leadingIcon = { CheckSlot(on) },
                    // Several groups can be picked: the menu stays open.
                    onClick = { onChange(filters.copy(types = if (on) types - group else types + group)) },
                    modifier = Modifier.semantics {
                        role = Role.Checkbox
                        selected = on
                    },
                )
            }
            if (types.isNotEmpty()) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.search_filter_any_type)) },
                    leadingIcon = { CheckSlot(false) },
                    onClick = {
                        onChange(filters.copy(types = emptySet()))
                        open = false
                    },
                )
            }
        }
    }
}

@Composable
private fun <T> MenuChip(
    text: String,
    icon: ImageVector,
    active: Boolean,
    description: String,
    tag: String,
    options: List<T>,
    isSelected: (T) -> Boolean,
    optionLabel: @Composable (T) -> String,
    onPick: (T) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        GanderChip(
            text = text,
            icon = icon,
            style = if (active) ChipStyle.SELECTED else ChipStyle.OUTLINED,
            selected = active,
            onClick = { open = true },
            modifier = Modifier
                .testTag(tag)
                .semantics {
                    stateDescription = text
                    contentDescription = description
                },
        )
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, containerColor = GanderTheme.colors.surface2) {
            options.forEach { option ->
                val on = isSelected(option)
                DropdownMenuItem(
                    text = { Text(optionLabel(option)) },
                    leadingIcon = { CheckSlot(on) },
                    onClick = {
                        open = false
                        onPick(option)
                    },
                    modifier = Modifier.semantics {
                        role = Role.RadioButton
                        selected = on
                    },
                )
            }
        }
    }
}

@Composable
private fun CheckSlot(on: Boolean) {
    if (on) {
        Icon(GanderIcons.Check, contentDescription = null, tint = GanderTheme.colors.primary)
    } else {
        Spacer(Modifier.size(24.dp))
    }
}

/** "The computer can't filter searches yet": the phone filtered the results itself (older host). */
@Composable
fun FilteredOnPhoneNote(modifier: Modifier = Modifier) {
    Text(
        stringResource(R.string.search_filtered_on_phone),
        style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.5.sp),
        color = GanderTheme.colors.text3,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 4.dp)
            .testTag(SearchTags.FILTERED_ON_PHONE),
    )
}

/** Recent searches (spec 2026-12-10, Part 3 item 4), shown while the search field is empty. */
@Composable
fun RecentSearchList(
    recent: List<String>,
    onUse: (String) -> Unit,
    onRemove: (String) -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (recent.isEmpty()) return
    Column(modifier = modifier.fillMaxWidth().testTag(SearchTags.RECENT)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 0.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SectionHeader(stringResource(R.string.search_recent), modifier = Modifier.weight(1f))
            TextButton(onClick = onClear, modifier = Modifier.testTag(SearchTags.RECENT_CLEAR)) {
                Text(stringResource(R.string.search_recent_clear), fontWeight = FontWeight.SemiBold)
            }
        }
        recent.forEach { text ->
            val removeLabel = stringResource(R.string.search_recent_remove, text)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .testTag(SearchTags.recent(text)),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(
                    onClick = { onUse(text) },
                    modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                    shape = MaterialTheme.shapes.extraSmall,
                ) {
                    Icon(GanderIcons.Clock, contentDescription = null, tint = GanderTheme.colors.text3, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(14.dp))
                    Text(
                        text,
                        style = MaterialTheme.typography.bodyLarge,
                        color = GanderTheme.colors.text,
                        maxLines = 1,
                        modifier = Modifier.weight(1f),
                    )
                }
                GanderIconButton(GanderIcons.Close, removeLabel, { onRemove(text) })
            }
        }
    }
}
