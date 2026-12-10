package fyi.arlo.gander.core.data.browse

import fyi.arlo.gander.testing.InMemoryPreferencesDataStore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/** Recent searches: last 10 per computer, newest first, on the phone only (spec 2026-12-10, Part 3 item 4). */
class RecentSearchesTest {

    @Test
    fun theNewestComesFirstAndARepeatMovesUp() {
        var list = emptyList<String>()
        list = RecentSearches.push(list, "invoice")
        list = RecentSearches.push(list, "  deck ")
        list = RecentSearches.push(list, "Invoice")
        assertEquals(listOf("Invoice", "deck"), list)
        assertEquals("blank text is not kept", list, RecentSearches.push(list, "   "))
    }

    @Test
    fun theListKeepsTen() {
        val list = (1..15).fold(emptyList<String>()) { acc, i -> RecentSearches.push(acc, "q$i") }
        assertEquals(10, list.size)
        assertEquals("q15", list.first())
        assertEquals("q6", list.last())
    }

    @Test
    fun storedPerComputerRemovableAndClearable() = runTest {
        val store = InMemoryPreferencesDataStore()
        val recent = DataStoreRecentSearches(store)
        recent.add("host-a", "plans")
        recent.add("host-a", "budget")
        recent.add("host-b", "photos")
        assertEquals(listOf("budget", "plans"), recent.observe("host-a").first())
        assertEquals(listOf("photos"), recent.observe("host-b").first())

        recent.remove("host-a", "budget")
        assertEquals(listOf("plans"), recent.observe("host-a").first())
        recent.clear("host-a")
        assertEquals(emptyList<String>(), recent.observe("host-a").first())
        assertEquals(listOf("photos"), DataStoreRecentSearches(store).observe("host-b").first())
    }

    @Test
    fun forgettingAComputerForgetsItsSearches() = runTest {
        val store = InMemoryPreferencesDataStore()
        val recent = DataStoreRecentSearches(store)
        recent.add("host-a", "plans")
        recent.add("host-b", "photos")
        DataStoreBrowserPrefs(store).forgetHost("host-a")
        assertEquals(emptyList<String>(), recent.observe("host-a").first())
        assertEquals(listOf("photos"), recent.observe("host-b").first())
    }

    @Test
    fun unreadableStorageIsAnEmptyList() {
        assertEquals(emptyList<String>(), DataStoreRecentSearches.decode("not json"))
        assertEquals(emptyList<String>(), DataStoreRecentSearches.decode(null))
        assertEquals(listOf("a", "b"), DataStoreRecentSearches.decode(DataStoreRecentSearches.encode(listOf("a", "b"))))
    }
}
