package fyi.arlo.gander.screenshots

import fyi.arlo.gander.core.data.hosts.HostStatus
import fyi.arlo.gander.core.net.protocol.RelayPath
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.hosts.HostCard
import fyi.arlo.gander.ui.hosts.HostsContent
import fyi.arlo.gander.ui.hosts.HostsUiState
import fyi.arlo.gander.ui.shell.GanderAppShell
import fyi.arlo.gander.ui.navigation.Routes
import fyi.arlo.gander.ui.shell.shellChrome
import org.junit.Test

/** The navigation chrome around a top-level screen: bottom bar on phones, rail on tablets. */
class ShellShotTest : ScreenshotTest() {
    @Test
    fun shell() {
        val ui = HostsUiState(
            loaded = true,
            privateNetworkUp = true,
            cards = listOf(
                HostCard(SampleData.host(), HostStatus.Online(relay = RelayPath.DIRECT)),
                HostCard(SampleData.host(name = "home-nas", id = "other-host-id-2"), HostStatus.Online(relay = RelayPath.DERP)),
            ),
        )
        for (busy in listOf(false, true)) {
            shoot("shell", if (busy) "downloads-busy" else "computers") { variant ->
                // The chrome the app gives the Computers screen: the bar on a phone, the rail from Medium width up.
                val chrome = shellChrome(Routes.HOSTS)
                GanderAppShell(
                    chrome = chrome.copy(bottomBar = chrome.bottomBar && !variant.tablet, rail = chrome.rail && variant.tablet),
                    downloadsBusy = busy,
                    onNavigate = {},
                ) {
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
        }
    }
}
