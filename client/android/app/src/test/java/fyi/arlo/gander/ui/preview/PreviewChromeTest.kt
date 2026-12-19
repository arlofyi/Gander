package fyi.arlo.gander.ui.preview

import android.content.Context
import android.os.Looper
import android.view.accessibility.AccessibilityManager
import androidx.activity.ComponentActivity
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.GraphicsMode

/** The viewers' self-hiding bars: a tap on the place where a hidden bar was wakes them, and TalkBack keeps them. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PreviewChromeTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun aTapOnAHiddenBarBringsTheBarsBackAndDoesNotPressItsButton() {
        val state = PreviewChromeState()
        var presses = 0
        composeRule.setContent {
            GanderTheme {
                Box(Modifier.fillMaxSize()) {
                    Box(Modifier.size(200.dp, 64.dp).chromeFade(state).clickable { presses++ }.testTag("bar"))
                }
            }
        }
        // Showing: the bar is a bar, a tap presses it.
        composeRule.onNodeWithTag("bar").performClick()
        assertEquals(1, presses)
        assertTrue(state.visible)

        composeRule.runOnUiThread { state.hide() }
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("bar").performClick()
        composeRule.waitForIdle()
        assertTrue("the tap on the hidden bar woke the bars", state.visible)
        assertEquals("and it was not also a press on the button underneath", 1, presses)
    }

    @Test
    fun touchExplorationKeepsTheBarsAndBringsThemBackWhenItIsTurnedOnLater() {
        val manager = ApplicationProvider.getApplicationContext<Context>().getSystemService(AccessibilityManager::class.java)
        shadowOf(manager).setTouchExplorationEnabled(false)
        lateinit var chrome: PreviewChromeState
        composeRule.mainClock.autoAdvance = false
        composeRule.setContent {
            GanderTheme { chrome = rememberPreviewChrome(autoHide = true) }
        }
        composeRule.mainClock.advanceTimeBy(100)
        assertTrue(chrome.visible)
        composeRule.mainClock.advanceTimeBy(4_000)
        assertFalse("without TalkBack the bars fade out after the idle time", chrome.visible)

        shadowOf(manager).setTouchExplorationEnabled(true)
        shadowOf(Looper.getMainLooper()).idle() // the platform tells its listeners on the main looper
        composeRule.mainClock.advanceTimeBy(100)
        assertTrue("turning TalkBack on while they are hidden brings them back", chrome.visible)
        composeRule.mainClock.advanceTimeBy(10_000)
        assertTrue("and they stay while it is on", chrome.visible)
    }
}
