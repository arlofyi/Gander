package fyi.arlo.gander.screenshots

import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import fyi.arlo.gander.core.data.actions.FileAction
import fyi.arlo.gander.core.data.fetch.CachedFile
import fyi.arlo.gander.core.data.fetch.FileKey
import fyi.arlo.gander.core.data.update.UpdateOffer
import fyi.arlo.gander.core.data.update.UpdateState
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.navigation.Routes
import fyi.arlo.gander.ui.settings.DefaultActionRow
import fyi.arlo.gander.ui.settings.HostDetailsContent
import fyi.arlo.gander.ui.settings.HostDetailsTags
import fyi.arlo.gander.ui.settings.HostDetailsUiState
import fyi.arlo.gander.ui.settings.HostStorage
import fyi.arlo.gander.ui.settings.LicencesScreen
import fyi.arlo.gander.ui.settings.RotateOutcome
import fyi.arlo.gander.ui.settings.RowChevron
import fyi.arlo.gander.ui.settings.SettingsContent
import fyi.arlo.gander.ui.settings.SettingsRow
import fyi.arlo.gander.ui.settings.SettingsUiState
import fyi.arlo.gander.ui.settings.StorageContent
import fyi.arlo.gander.ui.settings.StorageUiState
import fyi.arlo.gander.ui.update.AboutUpdatesContent
import fyi.arlo.gander.ui.update.AboutUpdatesUiState
import fyi.arlo.gander.ui.update.UpdateActivity
import org.junit.Test

class SettingsShotTest : ScreenshotTest() {
    private val mib = 1024L * 1024
    private val now = System.currentTimeMillis()

    @Test
    fun settings() {
        val hosts = listOf(SampleData.host(), SampleData.host(name = "home-nas", id = "other-host-id-2"))
        val ui = SettingsUiState(
            hosts = hosts,
            defaultActions = listOf(DefaultActionRow("pdf", FileAction.PREVIEW), DefaultActionRow("zip", FileAction.FETCH)),
            loaded = true,
        )
        shoot("settings", "main", Variant.WITH_MEDIUM + Variant.NARROW_LIGHT) { variant ->
            Shelled(Routes.SETTINGS, variant) {
                SettingsContent(
                    state = ui,
                    updatesRow = {
                        SettingsRow(
                            title = "About & updates",
                            supporting = "Gander 0.2.0",
                            trailing = { RowChevron() },
                            onClick = {},
                        )
                    },
                )
            }
        }
    }

    @Test
    fun storage() {
        fun file(name: String, size: Long, pinned: Boolean = false) = CachedFile(
            key = FileKey(SampleData.HOST_ID, "shr_projects", name),
            name = name,
            mime = null,
            localPath = "fetched/j1/$name",
            size = size,
            mtime = "2026-11-01T00:00:00Z",
            etag = null,
            pinned = pinned,
            lastUsed = now - 3_600_000,
            fetchedAt = now - 7_200_000,
        )
        val ui = StorageUiState(
            loaded = true,
            capBytes = 2048 * mib,
            usedBytes = 640 * mib,
            pinnedBytes = 240 * mib,
            derivedBytes = 38 * mib,
            hosts = listOf(
                HostStorage(
                    hostId = SampleData.HOST_ID,
                    hostName = "studio-pc",
                    files = listOf(
                        file("Q3 review deck.pptx", 46 * mib),
                        file("render.mp4", 200 * mib),
                        file("brief.pdf", 240 * mib, pinned = true),
                    ),
                ),
            ),
        )
        shoot("storage", "main") { variant ->
            Shelled(Routes.STORAGE, variant) {
                StorageContent(
                    state = ui,
                    onBack = {},
                    onOpenFile = {},
                    onShowDownloads = {},
                    onKeepOffline = { _, _ -> },
                    onRemove = {},
                    onClearUnpinned = {},
                    onClearDerived = {},
                )
            }
        }
        shoot("storage", "empty") { variant ->
            Shelled(Routes.STORAGE, variant) {
                StorageContent(
                    state = StorageUiState(loaded = true),
                    onBack = {},
                    onOpenFile = {},
                    onShowDownloads = {},
                    onKeepOffline = { _, _ -> },
                    onRemove = {},
                    onClearUnpinned = {},
                    onClearDerived = {},
                )
            }
        }
    }

    @Test
    fun licences() {
        shoot("licences", "main") { LicencesScreen(onBack = {}) }
        shoot("licences", "open") { LicencesScreen(onBack = {}, initiallyOpen = "inter") }
    }

    @Test
    fun hostDetails() {
        val host = SampleData.host(lastSeenAtMillis = now - 600_000)
        shoot("hostdetails", "main") {
            HostDetailsContent(HostDetailsUiState(host = host, loaded = true, rotate = RotateOutcome.None))
        }
        // The foot of the screen: the token, its result and the quiet way into forgetting the computer.
        shoot(
            "hostdetails",
            "forget",
            beforeCapture = {
                composeRule.onNodeWithTag(HostDetailsTags.FORGET).performScrollTo()
                composeRule.onRoot().performTouchInput { swipeUp() } // to the very end, past the button's own margin
            },
        ) {
            HostDetailsContent(HostDetailsUiState(host = host, loaded = true, rotate = RotateOutcome.None))
        }
        shoot("hostdetails", "rotated", beforeCapture = { composeRule.onNodeWithTag(HostDetailsTags.ROTATE_STATUS).performScrollTo() }) {
            HostDetailsContent(HostDetailsUiState(host = host, loaded = true, rotate = RotateOutcome.Done))
        }
    }

    @Test
    fun aboutUpdates() {
        val offer = UpdateOffer(
            version = "0.3.0",
            versionCode = 300,
            notes = "A calmer look, faster folders and a new way to pick Preview, Fetch or Stream.",
            apkUrl = "https://example.invalid/gander-android-0.3.0.apk",
            size = 31L * mib,
            sha256 = "00",
            signerSha256 = "00",
        )
        fun about(name: String, state: UpdateState, activity: UpdateActivity = UpdateActivity.Idle) = shoot("about", name) { variant ->
            Shelled(Routes.SETTINGS, variant) { AboutUpdatesContent(aboutState(state, activity)) }
        }
        about("up-to-date", UpdateState(consent = true, lastCheckMillis = now - 3_600_000), UpdateActivity.UpToDate)
        about("offer", UpdateState(consent = true, offer = offer, lastCheckMillis = now - 600_000))
        about("downloading", UpdateState(consent = true, offer = offer), UpdateActivity.Downloading(done = 12L * mib, total = 31L * mib))
    }

    private fun aboutState(state: UpdateState, activity: UpdateActivity) =
        AboutUpdatesUiState(version = "0.2.0", state = state, activity = activity, canSelfInstall = true)
}
