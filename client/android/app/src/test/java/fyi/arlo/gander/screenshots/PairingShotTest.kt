package fyi.arlo.gander.screenshots

import fyi.arlo.gander.core.data.pairing.PairingFailure
import fyi.arlo.gander.core.data.pairing.PairingMethod
import fyi.arlo.gander.testing.SampleData
import fyi.arlo.gander.ui.pairing.AddHostActions
import fyi.arlo.gander.ui.pairing.AddHostContent
import fyi.arlo.gander.ui.pairing.AddHostUiState
import org.junit.Before
import org.junit.Test
import org.robolectric.shadows.ShadowBuild

class PairingShotTest : ScreenshotTest() {
    private val actions = AddHostActions(
        onScan = {}, onManual = {}, onQrScanned = {}, onAddressChanged = {}, onManualSubmit = {},
        onRetry = {}, onCancel = {}, onBack = {}, onOpenHost = {}, onClose = {},
    )

    // The pairing summary names this device from Build.MODEL, which Robolectric sets to "robolectric".
    @Before
    fun deviceModel() = ShadowBuild.setModel("Pixel 9")

    private fun show(state: String, ui: AddHostUiState) = shoot("addhost", state) { AddHostContent(ui, actions) }

    @Test
    fun addHost() {
        show("choose", AddHostUiState.Choose)
        show("manual", AddHostUiState.Manual(address = "100.101.102.103"))
        show("manual-invalid", AddHostUiState.Manual(address = "nope nope", invalid = true))
        show("connecting", AddHostUiState.Connecting(hostLabel = "studio-pc"))
        show("waiting", AddHostUiState.Waiting(hostLabel = "studio-pc", sas = "482 913", method = PairingMethod.QR))
        show("failed", AddHostUiState.Failed(PairingFailure.Kind.CLOSED, null, PairingMethod.QR, retrySame = false))
        show("done", AddHostUiState.Done(SampleData.host()))
    }
}
