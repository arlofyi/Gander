package fyi.arlo.gander.core.data.browse

import fyi.arlo.gander.core.net.GanderError
import fyi.arlo.gander.core.net.protocol.SearchResponse
import fyi.arlo.gander.core.net.protocol.SearchVia
import fyi.arlo.gander.testing.FakeHostConnector
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.testing.SampleData.dir
import fyi.arlo.gander.testing.SampleData.file
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.time.ZoneOffset

/**
 * Search filters against new and older hosts (spec 2026-12-10, Part 3 item 3): the parameters go
 * out; a host that answers them with 400 is asked again without them and the phone filters; a
 * host that ignores them is filtered on the phone too.
 */
class SearchFallbackTest {
    private val host = SampleData.host()
    private val connector = FakeHostConnector()
    private val api get() = connector.api
    private val snapshots = InMemorySnapshotStore()

    /** 2026-12-10T12:00:00Z. */
    private val now = 1_796_904_000_000L
    private val repository = DefaultBrowseRepository(
        connector = connector,
        listings = snapshots,
        sharesStore = snapshots,
        clock = { now },
        zone = { ZoneOffset.UTC },
    )
    private val share = "shr_projects"

    private val hits = listOf(
        dir("Reports", path = "Reports"),
        file("Q4.pdf", mtime = "2026-12-09T10:00:00Z", path = "Reports/Q4.pdf"),
        file("Q1.pdf", mtime = "2026-02-01T10:00:00Z", path = "Reports/Q1.pdf"),
        file("photo.jpg", mtime = "2026-12-09T10:00:00Z", path = "photo.jpg"),
    )
    private val filters = SearchFilters(types = setOf(FileTypeGroup.PDF), modified = ModifiedWithin.DAYS_30)

    private fun badRequest() =
        GanderError.fromResponse(400, """{"error":{"code":"bad_request","message":"Unknown parameter.","retry_after_ms":0}}""")

    @Test
    fun theFiltersGoOutAsTheNewParameters() = runTest {
        api.searchHandler = { SearchResponse(hits.filter { it.name == "Q4.pdf" }, partial = false, nextCursor = null, via = SearchVia.INDEX) }
        val page = repository.search(host, share, "", "q", filters = filters)
        val sent = api.searchCalls.single().filters
        assertEquals("pdf", sent.type)
        assertEquals("2026-11-10T12:00:00Z", sent.modifiedAfter)
        assertEquals(listOf("Q4.pdf"), page.entries.map { it.name })
        assertFalse(page.filteredOnPhone)
    }

    @Test
    fun anOlderHostThatRefusesTheParametersIsAskedAgainAndFilteredOnThePhone() = runTest {
        api.searchHandler = { call ->
            if (!call.filters.isEmpty) throw badRequest()
            SearchResponse(hits, partial = false, nextCursor = null)
        }
        val page = repository.search(host, share, "", "q", filters = filters)
        assertEquals(listOf("Q4.pdf"), page.entries.map { it.name })
        assertTrue(page.filteredOnPhone)
        assertEquals(2, api.searchCalls.size)

        // Remembered: the next search does not try the parameters again.
        repository.search(host, share, "", "other", filters = filters)
        assertEquals(3, api.searchCalls.size)
        assertTrue(api.searchCalls.last().filters.isEmpty)
    }

    @Test
    fun aHostThatIgnoresTheParametersIsStillFilteredOnThePhone() = runTest {
        api.searchHandler = { SearchResponse(hits, partial = false, nextCursor = null) }
        val page = repository.search(host, share, "", "q", filters = SearchFilters(kinds = KindsFilter.FOLDERS))
        assertEquals(listOf("Reports"), page.entries.map { it.name })
    }

    @Test
    fun aBadRequestThatIsNotAboutTheFiltersIsReported() = runTest {
        api.searchHandler = { throw badRequest() }
        try {
            repository.search(host, share, "", "q", filters = filters)
            fail("expected the 400")
        } catch (_: GanderError.Host.BadRequest) {
        }
        // Not remembered as an older host: the parameters are tried again next time.
        api.searchHandler = { SearchResponse(emptyList(), partial = false, nextCursor = null) }
        repository.search(host, share, "", "q", filters = filters)
        assertFalse(api.searchCalls.last().filters.isEmpty)
    }

    @Test
    fun withoutFiltersNothingNewIsSent() = runTest {
        repository.search(host, share, "", "q")
        assertTrue(api.searchCalls.single().filters.isEmpty)
    }

    @Test
    fun contentUnavailableAndTheNewViaValuesComeThrough() = runTest {
        api.searchHandler = { SearchResponse(hits, partial = false, nextCursor = null, via = SearchVia.LOCALSEARCH, contentUnavailable = true) }
        val page = repository.search(host, share, "", "q", inside = true)
        assertEquals(SearchVia.LOCALSEARCH, page.via)
        assertTrue(page.contentUnavailable)
    }

    @Test
    fun aPageEmptiedByTheFiltersFollowsTheCursor() = runTest {
        api.searchHandler = { call ->
            when (call.cursor) {
                null -> SearchResponse(listOf(hits[3]), partial = false, nextCursor = "c1")
                "c1" -> SearchResponse(listOf(hits[0]), partial = true, nextCursor = "c2")
                else -> SearchResponse(listOf(hits[1]), partial = false, nextCursor = null)
            }
        }
        val page = repository.searchFilled(host, share, "", "q", filters = SearchFilters(types = setOf(FileTypeGroup.PDF)))
        assertEquals(listOf("Q4.pdf"), page.entries.map { it.name })
        assertTrue("partial from an earlier page is kept", page.partial)
        assertEquals(listOf(null, "c1", "c2"), api.searchCalls.map { it.cursor })
    }
}
