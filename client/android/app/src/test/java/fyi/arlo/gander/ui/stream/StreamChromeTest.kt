package fyi.arlo.gander.ui.stream

import android.os.Looper
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowSystemClock

/** The stream toolbar and the window picker: what a screen reader is told, and what the picker shows. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class StreamChromeTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    /** Lets a state change made by the test reach the composition (the main looper is paused) and runs a few frames. */
    private fun settle() {
        shadowOf(Looper.getMainLooper()).idle()
        composeRule.mainClock.advanceTimeBy(100)
    }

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

    @Test
    fun theCountdownStartsOnceAndAChangedWindowListDoesNotRestartIt() {
        var banner by mutableStateOf<StreamBanner>(StreamBanner.PickWindow(listOf("Deck.pptx - PowerPoint")))
        composeRule.mainClock.autoAdvance = false
        composeRule.setContent { GanderTheme { StateBanner(banner = banner, host = "studio-pc", app = null) } }
        composeRule.mainClock.advanceTimeBy(100)
        composeRule.onNodeWithText("30 seconds left to choose").assertIsDisplayed()

        // Twelve seconds pass.
        ShadowSystemClock.advanceBy(Duration.ofSeconds(12))
        composeRule.mainClock.advanceTimeBy(1_000)
        composeRule.onNodeWithText("18 seconds left to choose").assertIsDisplayed()

        // The host sends a new list, then says the chosen window vanished: the pick starts over, the clock does not.
        banner = StreamBanner.PickWindow(listOf("Deck.pptx - PowerPoint", "Deck (2).pptx - PowerPoint"))
        settle()
        composeRule.onNodeWithTag(StreamTags.pick(1)).assertIsDisplayed() // the new list is on screen
        composeRule.onNodeWithText("18 seconds left to choose").assertIsDisplayed()
        banner = StreamBanner.PickWindow(listOf("Deck (2).pptx - PowerPoint"), windowGone = true)
        settle()
        composeRule.onNodeWithTag(StreamTags.PICK_GONE).assertIsDisplayed() // and so is "that window is no longer open"
        composeRule.onNodeWithText("18 seconds left to choose").assertIsDisplayed()
    }

    @Test
    fun leavingThePickerAndComingBackStartsTheCountdownAgain() {
        var banner by mutableStateOf<StreamBanner>(StreamBanner.PickWindow(listOf("Deck.pptx - PowerPoint")))
        composeRule.mainClock.autoAdvance = false
        composeRule.setContent { GanderTheme { StateBanner(banner = banner, host = "studio-pc", app = null) } }
        composeRule.mainClock.advanceTimeBy(100)
        ShadowSystemClock.advanceBy(Duration.ofSeconds(12))
        composeRule.mainClock.advanceTimeBy(1_000)
        composeRule.onNodeWithText("18 seconds left to choose").assertIsDisplayed()

        banner = StreamBanner.SettingUp
        settle()
        composeRule.onNodeWithTag(StreamTags.PICK_COUNTDOWN).assertDoesNotExist()
        banner = StreamBanner.PickWindow(listOf("Deck.pptx - PowerPoint"))
        settle()
        composeRule.onNodeWithText("30 seconds left to choose").assertIsDisplayed()
    }
}
