package fyi.arlo.gander.ui.update

import fyi.arlo.gander.core.data.update.CheckFailure
import fyi.arlo.gander.core.data.update.CheckResult
import fyi.arlo.gander.core.data.update.InMemoryUpdateState
import fyi.arlo.gander.core.data.update.UpdateMismatchException
import fyi.arlo.gander.core.data.update.UpdateOffer
import fyi.arlo.gander.core.data.update.UpdateState
import fyi.arlo.gander.testing.MainDispatcherRule
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import java.io.File

class AboutUpdatesViewModelTest {
    @get:Rule val main = MainDispatcherRule()

    private val offer = UpdateOffer("0.3.0", 300, "notes", "https://github.com/x.apk", 10, "a".repeat(64), "b".repeat(64))
    private val store = InMemoryUpdateState(UpdateState(consent = true))
    private var result: CheckResult = CheckResult.Available(offer)
    private var downloadError: Exception? = null
    private var installs = 0

    private val steps = object : UpdateInstallSteps {
        override suspend fun download(offer: UpdateOffer, onProgress: (Long) -> Unit): File {
            downloadError?.let { throw it }
            onProgress(offer.size)
            return File("x.apk")
        }

        override suspend fun install(apk: File, offer: UpdateOffer): InstallStart {
            installs++
            return InstallStart.NEEDS_PERMISSION
        }
    }

    private fun viewModel(selfInstall: Boolean = true) = AboutUpdatesViewModel(
        store = store,
        check = {
            if (result is CheckResult.Available) store.setOffer((result as CheckResult.Available).offer)
            result
        },
        steps = steps,
        version = "0.2.0",
        canSelfInstall = selfInstall,
    )

    @Test
    fun checkNowShowsFailuresAndUpToDate() = runTest {
        val vm = viewModel()
        result = CheckResult.Failed(CheckFailure.NETWORK)
        vm.checkNow()
        assertEquals(UpdateActivity.CheckFailed(CheckFailure.NETWORK), vm.uiState.value.activity)
        result = CheckResult.UpToDate
        vm.checkNow()
        assertEquals(UpdateActivity.UpToDate, vm.uiState.value.activity)
    }

    @Test
    fun laterHidesUntilCheckNowFindsItAgain() = runTest {
        val vm = viewModel()
        vm.checkNow()
        assertEquals(offer, vm.uiState.value.state.visibleOffer)
        vm.later()
        assertNull(vm.uiState.value.state.visibleOffer)
        assertEquals("0.3.0", store.state.first().laterVersion)
        vm.checkNow()
        assertEquals(offer, vm.uiState.value.state.visibleOffer)
    }

    @Test
    fun installGoesThroughDownloadThenInstaller() = runTest {
        val vm = viewModel()
        vm.checkNow()
        vm.install()
        assertEquals(UpdateActivity.NeedsPermission, vm.uiState.value.activity)
        assertEquals(1, installs)

        downloadError = UpdateMismatchException("bad")
        vm.install()
        assertEquals(UpdateActivity.Mismatch, vm.uiState.value.activity)
        assertEquals(1, installs)
    }

    @Test
    fun debugBuildsNeverInstall() = runTest {
        val vm = viewModel(selfInstall = false)
        vm.checkNow()
        vm.install()
        assertEquals(0, installs)
        assertEquals(UpdateActivity.Idle, vm.uiState.value.activity)
    }
}
