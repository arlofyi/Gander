package fyi.arlo.gander.screenshots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import fyi.arlo.gander.core.data.stream.ControlMode
import fyi.arlo.gander.core.data.stream.EndCause
import fyi.arlo.gander.core.data.stream.FrameSize
import fyi.arlo.gander.core.data.stream.StreamPhase
import fyi.arlo.gander.core.data.stream.StreamUiState
import fyi.arlo.gander.core.net.protocol.InputMessage
import fyi.arlo.gander.core.net.protocol.KeyModifier
import fyi.arlo.gander.core.net.protocol.StreamApp
import fyi.arlo.gander.core.net.protocol.StreamReason
import fyi.arlo.gander.testing.FakeDeviceAuthenticator
import fyi.arlo.gander.ui.lock.LockScreen
import fyi.arlo.gander.ui.stream.GestureOutput
import fyi.arlo.gander.ui.stream.StreamChromeHandle
import fyi.arlo.gander.ui.stream.StreamControls
import fyi.arlo.gander.ui.stream.StreamScreenContent
import fyi.arlo.gander.ui.stream.StreamScreenState
import fyi.arlo.gander.ui.theme.Immersive
import org.junit.Test

class LockShotTest : ScreenshotTest() {
    @Test
    fun lock() {
        // The prompt never answers, so the screen stays as the user sees it while the prompt is up.
        val authenticator = FakeDeviceAuthenticator(autoAnswer = null)
        shoot("lock", "main") { LockScreen(authenticator = authenticator, onUnlocked = {}, onTurnOffLock = {}) }
    }
}

class StreamShotTest : ScreenshotTest() {
    private object NoControls : StreamControls {
        override fun onViewSize(width: Int, height: Int, dpr: Double) {}
        override fun setMode(mode: ControlMode) {}
        override fun zoomPan(step: GestureOutput.ZoomPan) {}
        override fun resetZoom() {}
        override fun send(message: InputMessage): Boolean = true
        override fun toggleSticky(modifier: KeyModifier) {}
        override fun toggleFunctionRow() {}
        override fun pressKey(code: String, extra: Set<KeyModifier>) {}
        override fun typed(text: String) {}
        override fun end(closeApp: Boolean) {}
        override fun cancelBeforeStart() {}
        override fun answerRelayWarning(continueStreaming: Boolean) {}
        override fun retry() {}
        override fun pickWindow(index: Int) {}
        override fun bringToFront() {}
    }

    private fun state(phase: StreamPhase) = StreamScreenState(
        session = StreamUiState(phase = phase, app = StreamApp("powerpoint", "Microsoft PowerPoint"), session = "ses_1"),
        title = "Q3 review deck.pptx",
        hostName = "studio-pc",
        mode = ControlMode.DIRECT,
        frame = FrameSize(0, 0),
    )

    private fun show(name: String, phase: StreamPhase) = shoot("stream", name) {
        StreamScreenContent(
            state = state(phase),
            controls = NoControls,
            output = null,
            onBack = {},
            onFetchSaved = {},
            autoHideChrome = false,
            elapsedSeconds = 252,
            pickSecondsLeft = 22,
        )
    }

    @Test
    fun stream() {
        show("launching", StreamPhase.Launching)
        show("streaming", StreamPhase.Streaming)
        show("paused", StreamPhase.Paused(StreamReason.FOCUS_LOST))
        show("pick-window", StreamPhase.PickWindow(listOf("Q3 review deck.pptx - PowerPoint", "Q3 review deck (2).pptx - PowerPoint")))
    }

    /** What stands in for the toolbar once it has stepped aside: the grab bar, with the live dot while a session exists. */
    @Test
    fun handle() {
        for ((name, live) in listOf("handle-live" to true, "handle-idle" to false)) {
            shoot("stream", name, variants = listOf(Variant.PHONE_LIGHT, Variant.PHONE_DARK)) {
                Box(Modifier.fillMaxSize().background(Immersive.StreamBackdrop), contentAlignment = Alignment.TopCenter) {
                    StreamChromeHandle(onShow = {}, live = live)
                }
            }
        }
    }
}
