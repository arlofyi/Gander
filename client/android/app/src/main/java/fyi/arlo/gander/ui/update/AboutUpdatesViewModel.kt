package fyi.arlo.gander.ui.update

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import fyi.arlo.gander.core.DebugLog
import fyi.arlo.gander.core.data.update.CheckFailure
import fyi.arlo.gander.core.data.update.CheckResult
import fyi.arlo.gander.core.data.update.UpdateMismatchException
import fyi.arlo.gander.core.data.update.UpdateOffer
import fyi.arlo.gander.core.data.update.UpdateState
import fyi.arlo.gander.core.data.update.UpdateStateStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

/** What the About & updates screen shows besides the stored [UpdateState]. */
sealed interface UpdateActivity {
    data object Idle : UpdateActivity
    data object Checking : UpdateActivity

    /** Only after Check now: background failures stay silent (spec). */
    data class CheckFailed(val reason: CheckFailure) : UpdateActivity
    data object UpToDate : UpdateActivity
    data class Downloading(val done: Long, val total: Long) : UpdateActivity
    data object Installing : UpdateActivity
    data object NeedsPermission : UpdateActivity
    data object WrongSigner : UpdateActivity
    data object Mismatch : UpdateActivity
    data object DownloadFailed : UpdateActivity
    data object InstallFailed : UpdateActivity
}

data class AboutUpdatesUiState(
    val version: String,
    val state: UpdateState = UpdateState(),
    val activity: UpdateActivity = UpdateActivity.Idle,
    /** False in debug builds: the update is shown, never installed. */
    val canSelfInstall: Boolean,
)

/** The install step, behind an interface so the screen logic tests without a device. */
interface UpdateInstallSteps {
    suspend fun download(offer: UpdateOffer, onProgress: (Long) -> Unit): File

    /** Returns STARTED, NEEDS_PERMISSION or WRONG_SIGNER. */
    suspend fun install(apk: File, offer: UpdateOffer): InstallStart
}

enum class InstallStart { STARTED, NEEDS_PERMISSION, WRONG_SIGNER }

class AboutUpdatesViewModel(
    private val store: UpdateStateStore,
    private val check: suspend () -> CheckResult,
    private val steps: UpdateInstallSteps,
    version: String,
    canSelfInstall: Boolean,
) : ViewModel() {
    private val activity = MutableStateFlow<UpdateActivity>(UpdateActivity.Idle)
    private var job: Job? = null

    val uiState: StateFlow<AboutUpdatesUiState> = combine(store.state, activity) { state, act ->
        AboutUpdatesUiState(version = version, state = state, activity = act, canSelfInstall = canSelfInstall)
    }.stateIn(viewModelScope, SharingStarted.Eagerly, AboutUpdatesUiState(version, canSelfInstall = canSelfInstall))

    fun setConsent(on: Boolean) {
        viewModelScope.launch { store.setConsent(on) }
    }

    /** Check now: the user asked, so errors are shown and a version put off with Later shows again. */
    fun checkNow() {
        if (job?.isActive == true) return
        job = viewModelScope.launch {
            activity.value = UpdateActivity.Checking
            val result = try {
                check()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                DebugLog.failure("update check", e)
                CheckResult.Failed(CheckFailure.NETWORK)
            }
            activity.value = when (result) {
                is CheckResult.Available -> {
                    store.setLater(null)
                    UpdateActivity.Idle
                }
                is CheckResult.Failed -> UpdateActivity.CheckFailed(result.reason)
                CheckResult.UpToDate, CheckResult.Rollback -> UpdateActivity.UpToDate
            }
        }
    }

    fun later() {
        val offer = uiState.value.state.offer ?: return
        viewModelScope.launch { store.setLater(offer.version) }
        activity.value = UpdateActivity.Idle
    }

    fun install() {
        val ui = uiState.value
        val offer = ui.state.visibleOffer ?: return
        if (!ui.canSelfInstall || job?.isActive == true) return
        job = viewModelScope.launch {
            activity.value = UpdateActivity.Downloading(0, offer.size)
            val apk = try {
                steps.download(offer) { done -> activity.update { UpdateActivity.Downloading(done, offer.size) } }
            } catch (e: CancellationException) {
                throw e
            } catch (e: UpdateMismatchException) {
                activity.value = UpdateActivity.Mismatch
                return@launch
            } catch (e: Exception) {
                DebugLog.failure("update download", e)
                activity.value = UpdateActivity.DownloadFailed
                return@launch
            }
            activity.value = try {
                when (steps.install(apk, offer)) {
                    InstallStart.STARTED -> UpdateActivity.Installing
                    InstallStart.NEEDS_PERMISSION -> UpdateActivity.NeedsPermission
                    InstallStart.WRONG_SIGNER -> UpdateActivity.WrongSigner
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                DebugLog.failure("update install", e)
                UpdateActivity.InstallFailed
            }
        }
    }

    /** The installer session ended without installing (from [UpdateInstallReceiver]). */
    fun installFailed() {
        activity.value = UpdateActivity.InstallFailed
    }
}
