package fyi.arlo.gander.ui.browser

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.browse.BrowseRepository
import fyi.arlo.gander.core.data.browse.EntryTarget
import fyi.arlo.gander.core.data.browse.InMemoryRecentSearches
import fyi.arlo.gander.core.data.browse.RecentSearchStore
import fyi.arlo.gander.core.data.browse.SearchFilters
import fyi.arlo.gander.core.data.browse.searchFilled
import fyi.arlo.gander.core.data.hosts.HostRepository
import fyi.arlo.gander.core.data.hosts.PairedHost
import fyi.arlo.gander.core.data.toUiError
import fyi.arlo.gander.core.net.GanderError
import fyi.arlo.gander.core.net.protocol.Entry
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.core.net.protocol.ShareInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The results of one share in a search of every share (one group on screen). */
data class ShareResults(
    val hostId: String,
    val hostName: String,
    val shareId: String,
    val shareName: String,
    val entries: List<Entry> = emptyList(),
    val searching: Boolean = true,
    val partial: Boolean = false,
    val nextCursor: String? = null,
    val loadingMore: Boolean = false,
    val error: UiError? = null,
    /** The computer does not take the filters; the phone applied them (older host). */
    val filteredOnPhone: Boolean = false,
    /** The group shows every entry it has, not just the first few. */
    val expanded: Boolean = false,
) {
    val key: String get() = groupKey(hostId, shareId)

    /** What the group shows now: the first [COLLAPSED] entries until expanded. */
    val shown: List<Entry> get() = if (expanded) entries else entries.take(COLLAPSED)

    val hiddenCount: Int get() = entries.size - shown.size

    companion object {
        const val COLLAPSED = 5

        fun groupKey(hostId: String, shareId: String) = "$hostId/$shareId"
    }
}

/** A computer whose shares could not be read at all (offline with nothing saved, revoked). */
data class HostFailure(val hostId: String, val hostName: String, val error: UiError)

data class EverywhereState(
    /** The search field is open on the shares screen. */
    val active: Boolean = false,
    val text: String = "",
    /** The query the groups answer; null while there is nothing to show. */
    val searchedText: String? = null,
    val filters: SearchFilters = SearchFilters(),
    /** One group per share that has answered or is still searching, in a stable order. */
    val groups: List<ShareResults> = emptyList(),
    val hostFailures: List<HostFailure> = emptyList(),
    /** The last searches on this screen's computer, newest first. */
    val recent: List<String> = emptyList(),
) {
    val searching: Boolean get() = groups.any { it.searching }

    /** Groups with something to show (results or an error); empty groups that finished are left out. */
    val visibleGroups: List<ShareResults> get() = groups.filter { it.searching || it.entries.isNotEmpty() || it.error != null }

    /** Every share answered and none had a match. */
    val noMatches: Boolean get() = searchedText != null && !searching && groups.all { it.entries.isEmpty() && it.error == null }

    /** The field is empty: recent searches are shown instead of results. */
    val showRecent: Boolean get() = active && text.isBlank()
}

/**
 * "Search everywhere" on the shares screen (spec 2026-12-10, Part 3 item 2): one query to every
 * share of every paired computer, in parallel; each share's answer is shown as it arrives,
 * grouped by share. The screen's own computer comes first. Shares are read from the saved list
 * when there is one (no extra round trip), else from the computer.
 */
@OptIn(FlowPreview::class)
class SearchEverywhereViewModel(
    private val hostId: String,
    private val hosts: HostRepository,
    private val repository: BrowseRepository,
    private val recentSearches: RecentSearchStore = InMemoryRecentSearches(),
    private val debounceMs: Long = BrowserViewModel.SEARCH_DEBOUNCE_MS,
) : ViewModel() {

    private val _state = MutableStateFlow(EverywhereState())
    val uiState: StateFlow<EverywhereState> = _state.asStateFlow()

    private data class Request(val text: String, val filters: SearchFilters, val nonce: Int)

    private val request = MutableStateFlow(Request("", SearchFilters(), 0))
    private val hostsById = mutableMapOf<String, PairedHost>()
    private val moreJobs = mutableMapOf<String, Job>()

    init {
        viewModelScope.launch {
            request
                .debounce { if (it.text.isEmpty() || it.nonce > 0) 0L else debounceMs }
                .distinctUntilChanged()
                .collectLatest { run(it.text, it.filters) }
        }
        viewModelScope.launch {
            recentSearches.observe(hostId).collect { list -> _state.update { it.copy(recent = list) } }
        }
    }

    fun open() {
        _state.update { if (it.active) it else it.copy(active = true) }
    }

    /** Opens the search with [text] already in the field and runs it ("Search all shares" in a folder). */
    fun openWith(text: String, filters: SearchFilters = SearchFilters()) {
        _state.update { it.copy(active = true, text = text, filters = filters) }
        rememberSearch(text)
        runNow()
    }

    fun close() {
        moreJobs.values.forEach { it.cancel() }
        moreJobs.clear()
        _state.value = EverywhereState(recent = _state.value.recent)
        request.value = Request("", SearchFilters(), 0)
    }

    fun onTextChange(text: String) {
        if (!_state.value.active) return
        _state.update { it.copy(text = text) }
        request.update { Request(text.trim(), it.filters, 0) }
    }

    fun setFilters(filters: SearchFilters) {
        if (!_state.value.active || _state.value.filters == filters) return
        _state.update { it.copy(filters = filters) }
        runNow()
    }

    /** The keyboard's Search key. */
    fun submit() {
        val text = _state.value.text.trim()
        if (text.isEmpty()) return
        rememberSearch(text)
        runNow()
    }

    fun useRecent(text: String) {
        _state.update { it.copy(active = true, text = text) }
        rememberSearch(text)
        runNow()
    }

    fun removeRecent(text: String) {
        viewModelScope.launch { recentSearches.remove(hostId, text) }
    }

    fun clearRecent() {
        viewModelScope.launch { recentSearches.clear(hostId) }
    }

    /** Pull to refresh / Retry: asks every share again. */
    fun retry() = runNow()

    fun toggleExpanded(key: String) {
        updateGroup(key) { it.copy(expanded = !it.expanded) }
    }

    /** The next page of one share's results. */
    fun loadMore(key: String) {
        val group = _state.value.groups.firstOrNull { it.key == key } ?: return
        val cursor = group.nextCursor ?: return
        val text = _state.value.searchedText ?: return
        val host = hostsById[group.hostId] ?: return
        if (group.loadingMore || moreJobs[key]?.isActive == true) return
        val filters = _state.value.filters
        moreJobs[key] = viewModelScope.launch {
            updateGroup(key) { it.copy(loadingMore = true, error = null) }
            try {
                val page = repository.searchFilled(host, group.shareId, "", text, cursor, filters = filters)
                updateGroup(key) { g ->
                    val known = g.entries.mapTo(HashSet()) { it.path ?: it.name }
                    g.copy(
                        entries = g.entries + page.entries.filter { known.add(it.path ?: it.name) },
                        nextCursor = page.nextCursor,
                        partial = g.partial || page.partial,
                        loadingMore = false,
                        expanded = true,
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: GanderError) {
                updateGroup(key) { it.copy(loadingMore = false, error = e.toUiError()) }
            }
        }
    }

    /** A tapped result: remembers the query and returns what to open (a folder or the file sheet). */
    fun targetOf(group: ShareResults, entry: Entry): EntryTarget {
        _state.value.searchedText?.let(::rememberSearch)
        return EntryTarget(group.hostId, group.shareId, entry.path ?: entry.name, entry)
    }

    // Running ----------------------------------------------------------------------------------

    private fun runNow() {
        val s = _state.value
        request.update { Request(s.text.trim(), s.filters, it.nonce + 1) }
    }

    private fun rememberSearch(text: String) {
        if (text.isBlank()) return
        viewModelScope.launch { recentSearches.add(hostId, text.trim()) }
    }

    private suspend fun run(text: String, filters: SearchFilters) {
        moreJobs.values.forEach { it.cancel() }
        moreJobs.clear()
        if (text.isEmpty()) {
            _state.update { it.copy(searchedText = null, groups = emptyList(), hostFailures = emptyList()) }
            return
        }
        _state.update { it.copy(searchedText = text, groups = emptyList(), hostFailures = emptyList()) }
        val all = hosts.hosts.first().sortedWith(compareBy<PairedHost> { it.id != hostId }.thenBy { it.name.lowercase() })
        all.forEach { hostsById[it.id] = it }
        coroutineScope {
            for (host in all) {
                launch { searchHost(host, text, filters) }
            }
        }
    }

    private suspend fun searchHost(host: PairedHost, text: String, filters: SearchFilters) {
        val shares: List<ShareInfo> = try {
            repository.cachedShares(host)?.value ?: repository.shares(host).value
        } catch (e: CancellationException) {
            throw e
        } catch (e: GanderError) {
            _state.update { it.copy(hostFailures = it.hostFailures + HostFailure(host.id, host.name, e.toUiError())) }
            return
        }
        val searchable = shares.filter { Permission.LIST in it.permissions }
        _state.update { s ->
            s.copy(groups = s.groups + searchable.map { ShareResults(host.id, host.name, it.id, it.name) })
        }
        coroutineScope {
            for (share in searchable) {
                launch { searchShare(host, share, text, filters) }
            }
        }
    }

    private suspend fun searchShare(host: PairedHost, share: ShareInfo, text: String, filters: SearchFilters) {
        val key = ShareResults.groupKey(host.id, share.id)
        try {
            val page = repository.searchFilled(host, share.id, "", text, filters = filters)
            updateGroup(key) {
                it.copy(
                    entries = page.entries,
                    searching = false,
                    partial = page.partial,
                    nextCursor = page.nextCursor,
                    filteredOnPhone = page.filteredOnPhone,
                )
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: GanderError) {
            updateGroup(key) { it.copy(searching = false, error = e.toUiError()) }
        }
    }

    private fun updateGroup(key: String, change: (ShareResults) -> ShareResults) {
        _state.update { s -> s.copy(groups = s.groups.map { if (it.key == key) change(it) else it }) }
    }
}
