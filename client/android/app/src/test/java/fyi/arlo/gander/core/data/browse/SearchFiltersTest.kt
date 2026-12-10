package fyi.arlo.gander.core.data.browse

import fyi.arlo.gander.testing.SampleData.dir
import fyi.arlo.gander.testing.SampleData.file
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneId
import java.time.ZonedDateTime

/** Filter chips to query parameters, and the same filters applied on the phone (older hosts). */
class SearchFiltersTest {
    private val zone = ZoneId.of("Europe/Berlin")

    /** 2026-12-10 15:30 in Berlin (UTC+1). */
    private val now = ZonedDateTime.of(2026, 12, 10, 15, 30, 12, 0, zone)

    @Test
    fun defaultFiltersSendNoParameters() {
        val params = SearchFilters().params(now)
        assertTrue(params.isEmpty)
        assertTrue(SearchFilters().isDefault)
    }

    @Test
    fun chipsMapToTheProtocolParameters() {
        val filters = SearchFilters(
            types = setOf(FileTypeGroup.PDF, FileTypeGroup.IMAGE),
            modified = ModifiedWithin.DAYS_7,
            kinds = KindsFilter.FILES,
            sort = SearchSort.MODIFIED,
        )
        val params = filters.params(now)
        // Groups in table order, so the same chips always give the same URL.
        assertEquals("image,pdf", params.type)
        assertEquals("2026-12-03T14:30:12Z", params.modifiedAfter)
        assertNull(params.modifiedBefore)
        assertEquals("file", params.kind)
        assertEquals("modified", params.sort)
    }

    @Test
    fun modifiedWindowsFollowTheLocalCalendar() {
        fun after(m: ModifiedWithin) = SearchFilters(modified = m).params(now).modifiedAfter
        assertEquals("2026-12-09T23:00:00Z", after(ModifiedWithin.TODAY))
        assertEquals("2026-11-10T14:30:12Z", after(ModifiedWithin.DAYS_30))
        assertEquals("2025-12-31T23:00:00Z", after(ModifiedWithin.THIS_YEAR))
        assertNull(after(ModifiedWithin.ANY))
    }

    @Test
    fun foldersOnlyAndRelevanceAreSentOrLeftOutAsTheProtocolSays() {
        val params = SearchFilters(kinds = KindsFilter.FOLDERS).params(now)
        assertEquals("dir", params.kind)
        assertNull("relevance is the default and not sent", params.sort)
        assertFalse(SearchFilters(sort = SearchSort.NAME).narrows)
        assertFalse(SearchFilters(sort = SearchSort.NAME).isDefault)
    }

    @Test
    fun aTypeFilterKeepsFilesOfThoseGroupsOnly() {
        val filters = SearchFilters(types = setOf(FileTypeGroup.SPREADSHEET))
        assertTrue(filters.matches(file("Budget.XLSX"), now))
        assertTrue(filters.matches(file("export.csv"), now))
        assertFalse(filters.matches(file("Deck.pptx"), now))
        assertFalse(filters.matches(file("README"), now))
        assertFalse("folders have no type", filters.matches(dir("Sheets.xlsx"), now))
    }

    @Test
    fun kindsAndDatesFilterOnThePhone() {
        val recent = file("new.txt", mtime = "2026-12-10T08:00:00+01:00")
        val old = file("old.txt", mtime = "2026-01-02T08:00:00Z")
        val folder = dir("Docs", mtime = "2026-12-10T09:00:00Z")
        val today = SearchFilters(modified = ModifiedWithin.TODAY)
        assertEquals(listOf(recent, folder), today.apply(listOf(recent, old, folder), now))
        assertEquals(listOf(folder), SearchFilters(kinds = KindsFilter.FOLDERS).apply(listOf(recent, folder), now))
        assertEquals(listOf(recent, old), SearchFilters(kinds = KindsFilter.FILES).apply(listOf(recent, folder, old), now))
        assertFalse("an unreadable date never passes a date filter", today.matches(file("x", mtime = "yesterday"), now))
    }

    @Test
    fun sortOnThePhoneMatchesTheHostOrders() {
        val a = file("a.txt", size = 10, mtime = "2026-12-01T00:00:00Z")
        val b = file("B.txt", size = 30, mtime = "2026-12-05T00:00:00Z")
        val c = file("c10.txt", size = 20, mtime = "2026-11-01T00:00:00Z")
        val c2 = file("c2.txt", size = 20, mtime = "2026-11-01T00:00:00Z")
        val all = listOf(c, a, c2, b)
        assertEquals(all, SearchFilters().apply(all, now))
        assertEquals(listOf(a, b, c2, c), SearchFilters(sort = SearchSort.NAME).apply(all, now))
        assertEquals(listOf(b, a, c2, c), SearchFilters(sort = SearchSort.MODIFIED).apply(all, now))
        assertEquals(listOf(b, c2, c, a), SearchFilters(sort = SearchSort.SIZE).apply(all, now))
    }

    @Test
    fun everyGroupHasItsWireNameAndNoExtensionIsInTwoGroups() {
        assertEquals(
            listOf("image", "video", "audio", "document", "pdf", "spreadsheet", "presentation", "text", "code", "archive"),
            FileTypeGroup.entries.map { it.wire },
        )
        val seen = mutableMapOf<String, FileTypeGroup>()
        for (group in FileTypeGroup.entries) {
            for (ext in group.extensions) {
                assertEquals("lower case, no dot: $ext", ext.lowercase().removePrefix("."), ext)
                val before = seen.put(ext, group)
                assertNull("$ext is in ${before?.wire} and ${group.wire}", before)
            }
        }
        assertEquals(FileTypeGroup.PDF, FileTypeGroup.of(".PDF"))
        assertNull(FileTypeGroup.of("exe"))
    }
}
