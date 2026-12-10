package fyi.arlo.gander.ui.browser

import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.browse.FileTypeGroup
import fyi.arlo.gander.core.data.browse.InMemoryRecentSearches
import fyi.arlo.gander.core.data.browse.SearchFilters
import fyi.arlo.gander.core.data.hosts.InMemoryHostRepository
import fyi.arlo.gander.core.net.GanderError
import fyi.arlo.gander.core.net.protocol.EntryKind
import fyi.arlo.gander.core.net.protocol.Permission
import fyi.arlo.gander.testing.FakeBrowseRepository
import fyi.arlo.gander.testing.MainDispatcherRule
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.testing.SampleData.dir
import fyi.arlo.gander.testing.SampleData.file
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** Search everywhere on the shares screen (spec 2026-12-10, Part 3 item 2). */
@OptIn(ExperimentalCoroutinesApi::class)
class SearchEverywhereViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val here = SampleData.host(name = "studio-pc", id = "host-here")
    private val other = SampleData.host(name = "attic-nas", id = "host-other")
    private val hosts = InMemoryHostRepository(listOf(other, here))
    private val repository = FakeBrowseRepository(
        shares = listOf(
            SampleData.share(id = "shr_projects", name = "Projects"),
            SampleData.share(id = "shr_photos", name = "Photos"),
            SampleData.share(id = "shr_locked", name = "Locked", permissions = listOf(Permission.PREVIEW)),
        ),
        folders = mutableMapOf(
            "" to listOf(dir("Budget"), file("budget.xlsx"), file("notes.txt")),
            "Budget" to listOf(file("budget-2026.pdf")),
        ),
    )
    private val recent = InMemoryRecentSearches()

    private fun viewModel() = SearchEverywhereViewModel(here.id, hosts, repository, recent)

    @Test
    fun everyListableShareOfEveryComputerIsSearchedAndGroupedHereFirst() = runTest {
        val vm = viewModel()
        vm.open()
        vm.onTextChange("budget")
        advanceTimeBy(301)
        runCurrent()
        val state = vm.uiState.value
        assertEquals("budget", state.searchedText)
        assertFalse(state.searching)
        assertEquals(
            listOf("host-here/shr_projects", "host-here/shr_photos", "host-other/shr_projects", "host-other/shr_photos"),
            state.groups.map { it.key },
        )
        assertEquals(setOf("Budget", "budget.xlsx", "budget-2026.pdf"), state.groups.first().entries.map { it.name }.toSet())
        assertEquals(4, repository.searchFilters.size)
    }

    @Test
    fun typingWaitsForAPauseAndAnEmptyFieldShowsRecentSearches() = runTest {
        val vm = viewModel()
        vm.open()
        assertTrue(vm.uiState.value.showRecent)
        vm.onTextChange("bud")
        advanceTimeBy(200)
        runCurrent()
        assertEquals(0, repository.searchFilters.size)
        vm.onTextChange("budg")
        advanceTimeBy(301)
        runCurrent()
        assertEquals(4, repository.searchFilters.size)
        vm.onTextChange("")
        runCurrent()
        assertNull(vm.uiState.value.searchedText)
        assertTrue(vm.uiState.value.groups.isEmpty())
    }

    @Test
    fun oneShareFailingDoesNotHideTheOthers() = runTest {
        repository.failure = GanderError.Unreachable(listOf("100.101.102.103"), null)
        repository.failingSearchShares = setOf("shr_photos")
        val vm = viewModel()
        vm.open()
        vm.onTextChange("notes")
        advanceTimeBy(301)
        runCurrent()
        val photos = vm.uiState.value.groups.first { it.key == "host-here/shr_photos" }
        assertEquals(UiErrorKind.OFFLINE, photos.error?.kind)
        assertEquals(listOf("notes.txt"), vm.uiState.value.groups.first().entries.map { it.name })
        assertFalse(vm.uiState.value.noMatches)
    }

    @Test
    fun filtersGoToEveryShareAndRerunAtOnce() = runTest {
        val vm = viewModel()
        vm.open()
        vm.onTextChange("budget")
        advanceTimeBy(301)
        runCurrent()
        val pdf = SearchFilters(types = setOf(FileTypeGroup.PDF))
        vm.setFilters(pdf)
        runCurrent()
        assertEquals(8, repository.searchFilters.size)
        assertEquals(pdf, repository.searchFilters.last())
        assertEquals(listOf("budget-2026.pdf"), vm.uiState.value.groups.first().entries.map { it.name })
    }

    @Test
    fun submittingAndOpeningAResultAreRememberedForThisComputer() = runTest {
        val vm = viewModel()
        vm.open()
        vm.onTextChange("notes")
        vm.submit()
        runCurrent()
        assertEquals(listOf("notes"), vm.uiState.value.recent)
        val group = vm.uiState.value.groups.first()
        val target = vm.targetOf(group, group.entries.single())
        assertEquals("host-here", target.hostId)
        assertEquals("shr_projects", target.shareId)
        assertEquals("notes.txt", target.path)
        assertEquals(EntryKind.FILE, target.entry.kind)

        vm.useRecent("budget")
        runCurrent()
        assertEquals("budget", vm.uiState.value.searchedText)
        assertEquals(listOf("budget", "notes"), vm.uiState.value.recent)
        vm.removeRecent("notes")
        runCurrent()
        assertEquals(listOf("budget"), vm.uiState.value.recent)
        vm.clearRecent()
        runCurrent()
        assertTrue(vm.uiState.value.recent.isEmpty())
    }

    @Test
    fun openWithStartsASearchHandedOverFromAFolder() = runTest {
        val vm = viewModel()
        vm.openWith("budget")
        runCurrent()
        assertTrue(vm.uiState.value.active)
        assertEquals("budget", vm.uiState.value.text)
        assertEquals("budget", vm.uiState.value.searchedText)
        vm.close()
        runCurrent()
        assertFalse(vm.uiState.value.active)
        assertTrue(vm.uiState.value.groups.isEmpty())
        assertEquals("the recent list survives closing", listOf("budget"), vm.uiState.value.recent)
    }

    @Test
    fun aGroupShowsFiveUntilExpanded() = runTest {
        repository.folders[""] = (1..8).map { file("match-$it.txt") }
        repository.folders.remove("Budget")
        val vm = viewModel()
        vm.openWith("match")
        runCurrent()
        val group = vm.uiState.value.groups.first()
        assertEquals(5, group.shown.size)
        assertEquals(3, group.hiddenCount)
        vm.toggleExpanded(group.key)
        assertEquals(8, vm.uiState.value.groups.first().shown.size)
    }
}
