package fyi.arlo.gander.ui.stream

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import fyi.arlo.gander.core.data.stream.ControlMode
import fyi.arlo.gander.core.data.stream.StreamBanner
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.GraphicsMode

/** The stream toolbar and the window picker: what a screen reader is told, and what the picker shows. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class StreamChromeTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    private fun toolbar(live: Boolean, sessionActive: Boolean) = composeRule.setContent {
        GanderTheme {
            StreamTopBar(
                title = "Q3 review deck.pptx",
                subtitle = "on studio-pc",
                mode = ControlMode.DIRECT,
                zoomed = false,
                keyboardOpen = false,
                onLeave = {},
                onToggleMode = {},
                onResetZoom = {},
                onToggleKeyboard = {},
                live = live,
                sessionActive = sessionActive,
            )
        }
    }

    @Test
    fun theEndButtonNamesTheFileWhileTheSessionIsLiveOrNot() {
        toolbar(live = true, sessionActive = true)
        composeRule.onNodeWithTag(StreamTags.END).assertContentDescriptionEquals("End Q3 review deck.pptx")
    }

    @Test
    fun beforeASessionExistsTheButtonOnlyClosesAndStillNamesTheFile() {
        toolbar(live = false, sessionActive = false)
        composeRule.onNodeWithTag(StreamTags.END).assertContentDescriptionEquals("Close Q3 review deck.pptx")
        composeRule.onNodeWithText("Q3 review deck.pptx").assertIsDisplayed()
    }

    @Test
    fun theWindowPickerCountsTheSecondsLeftAndItsRowsAreTappable() {
        val picked = mutableListOf<Int>()
        composeRule.setContent {
            GanderTheme {
                StateBanner(
                    banner = StreamBanner.PickWindow(listOf("Deck.pptx - PowerPoint", "Deck (2).pptx - PowerPoint")),
                    host = "studio-pc",
                    app = null,
                    onPick = { picked += it },
                    pickSecondsLeft = 22,
                )
            }
        }
        composeRule.onNodeWithTag(StreamTags.PICK_COUNTDOWN).assertIsDisplayed()
        composeRule.onNodeWithText("22 seconds left to choose").assertIsDisplayed()
        composeRule.onNodeWithTag(StreamTags.pick(1)).performClick()
        assertEquals(listOf(1), picked)
    }
}
