package fyi.arlo.gander.screenshots

import fyi.arlo.gander.core.data.UiError
import fyi.arlo.gander.core.data.UiErrorKind
import fyi.arlo.gander.core.data.hosts.HostStatus
import fyi.arlo.gander.core.net.protocol.RelayPath
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.hosts.HostCard
import fyi.arlo.gander.ui.hosts.HostsContent
import fyi.arlo.gander.ui.hosts.HostsUiState
import fyi.arlo.gander.ui.navigation.Routes
import org.junit.Test

class HostsShotTest : ScreenshotTest() {
    private fun show(
        state: String,
        ui: HostsUiState,
        settleMillis: Long = 0,
        variants: List<Variant> = Variant.STANDARD,
    ) = shoot("hosts", state, variants, settleMillis) { variant ->
        Shelled(Routes.HOSTS, variant) {
            HostsContent(
                state = ui,
                onOpenHost = {},
                onAddHost = {},
                onRefresh = {},
                onRename = { _, _ -> },
                onForget = {},
            )
        }
    }

    private val now = System.currentTimeMillis()

    @Test
    fun hosts() {
        val studio = SampleData.host(name = "studio-pc")
        val laptop = SampleData.host(name = "kitchen-laptop", id = "other-host-id-1").copy(lastSeenAtMillis = now - 3 * 3_600_000L)
        val nas = SampleData.host(name = "home-nas", id = "other-host-id-2")
        show(
            "list",
            variants = Variant.WITH_MEDIUM + Variant.NARROW_LIGHT,
            ui = HostsUiState(
                loaded = true,
                privateNetworkUp = true,
                cards = listOf(
                    HostCard(studio, HostStatus.Online(relay = RelayPath.DIRECT)),
                    HostCard(nas, HostStatus.Online(relay = RelayPath.DERP)),
                    HostCard(laptop, HostStatus.Unavailable(UiError(UiErrorKind.OFFLINE))),
                ),
            ),
        )
        show("checking", HostsUiState(loaded = true, cards = listOf(HostCard(studio, HostStatus.Checking))))
        show("empty", HostsUiState(loaded = true, privateNetworkUp = false))
        show("loading", HostsUiState(loaded = false), settleMillis = 400)
    }
}
