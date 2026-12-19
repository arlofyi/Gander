package fyi.arlo.gander.screenshots

import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import fyi.arlo.gander.core.data.hosts.HostStatus
import fyi.arlo.gander.core.net.protocol.RelayPath
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.hosts.HostCard
import fyi.arlo.gander.ui.hosts.HostsContent
import fyi.arlo.gander.ui.hosts.HostsUiState
import fyi.arlo.gander.ui.shell.GanderAppShell
import fyi.arlo.gander.ui.shell.ShellChrome
import fyi.arlo.gander.ui.shell.TopDestination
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
                val tablet = variant.width == WindowWidthSizeClass.Expanded
                GanderAppShell(
                    chrome = ShellChrome(
                        selected = TopDestination.COMPUTERS,
                        bottomBar = !tablet,
                        rail = tablet,
                        readableWidth = tablet,
                    ),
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
