package fyi.arlo.gander.core.data.browse

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import java.util.Locale

/**
 * The last searches per computer (spec 2026-12-10, Part 3 item 4): stored on the phone only,
 * newest first, at most [RecentSearches.MAX], shown when the search field is empty.
 */
interface RecentSearchStore {
    fun observe(hostId: String): Flow<List<String>>

    suspend fun add(hostId: String, query: String)

    suspend fun remove(hostId: String, query: String)

    suspend fun clear(hostId: String)
}

/** The list rules, apart from storage, so they are tested once. */
object RecentSearches {
    const val MAX = 10

    /** [query] trimmed goes first; an earlier copy (any case) is dropped; the list is cut at [max]. */
    fun push(list: List<String>, query: String, max: Int = MAX): List<String> {
        val q = query.trim()
        if (q.isEmpty()) return list.take(max)
        val key = q.lowercase(Locale.ROOT)
        return (listOf(q) + list.filter { it.lowercase(Locale.ROOT) != key }).take(max)
    }

    fun remove(list: List<String>, query: String): List<String> = list.filter { it != query }
}

/**
 * [RecentSearchStore] on the settings DataStore: one JSON array per computer under
 * `browser.<hostId>.~searches`. The `browser.<hostId>.` prefix is the one
 * [BrowserPrefsRepository.forgetHost] clears, so forgetting a computer forgets its searches too.
 */
class DataStoreRecentSearches(private val store: DataStore<Preferences>) : RecentSearchStore {
    override fun observe(hostId: String): Flow<List<String>> {
        val key = key(hostId)
        return store.data.map { decode(it[key]) }.distinctUntilChanged()
    }

    override suspend fun add(hostId: String, query: String) = change(hostId) { RecentSearches.push(it, query) }

    override suspend fun remove(hostId: String, query: String) = change(hostId) { RecentSearches.remove(it, query) }

    override suspend fun clear(hostId: String) {
        store.edit { it.remove(key(hostId)) }
    }

    private suspend fun change(hostId: String, f: (List<String>) -> List<String>) {
        val key = key(hostId)
        store.edit { prefs -> prefs[key] = encode(f(decode(prefs[key]))) }
    }

    internal companion object {
        private val codec = ListSerializer(String.serializer())

        fun key(hostId: String) = stringPreferencesKey("browser.$hostId.~searches")

        fun encode(list: List<String>): String = Json.encodeToString(codec, list)

        /** Anything unreadable is an empty list; storage never breaks search. */
        fun decode(raw: String?): List<String> =
            raw?.let { runCatching { Json.decodeFromString(codec, it) }.getOrNull() }.orEmpty().take(RecentSearches.MAX)
    }
}

/** Test and preview implementation. */
class InMemoryRecentSearches : RecentSearchStore {
    private val state = MutableStateFlow<Map<String, List<String>>>(emptyMap())

    override fun observe(hostId: String): Flow<List<String>> = state.map { it[hostId].orEmpty() }.distinctUntilChanged()

    override suspend fun add(hostId: String, query: String) = change(hostId) { RecentSearches.push(it, query) }

    override suspend fun remove(hostId: String, query: String) = change(hostId) { RecentSearches.remove(it, query) }

    override suspend fun clear(hostId: String) = change(hostId) { emptyList() }

    private fun change(hostId: String, f: (List<String>) -> List<String>) {
        state.update { it + (hostId to f(it[hostId].orEmpty())) }
    }
}
