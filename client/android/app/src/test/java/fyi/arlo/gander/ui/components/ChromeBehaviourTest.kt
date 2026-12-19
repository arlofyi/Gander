package fyi.arlo.gander.ui.components

import android.content.Context
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import fyi.arlo.gander.ui.theme.GanderTheme
import fyi.arlo.gander.ui.theme.isReducedMotion
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.GraphicsMode

/** Two review fixes that are about behaviour, not looks: the segmented control's touch size and the animation setting being observed. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ChromeBehaviourTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun eachSegmentIsAFortyEightDpTargetAndSelectsWhenTapped() {
        val picked = mutableListOf<Int>()
        composeRule.setContent {
            GanderTheme {
                Segmented(
                    options = listOf(
                        SegmentOption("A to Z", modifier = Modifier.testTag("asc")),
                        SegmentOption("Z to A", modifier = Modifier.testTag("desc")),
                    ),
                    selectedIndex = 0,
                    onSelect = { picked += it },
                )
            }
        }
        composeRule.onNodeWithTag("asc").assertHeightIsAtLeast(48.dp)
        composeRule.onNodeWithTag("desc").assertHeightIsAtLeast(48.dp)
        composeRule.onNodeWithTag("desc").performClick()
        assertEquals(listOf(1), picked)
    }

    @Test
    fun turningAnimationsOffWhileTheScreenIsOpenReachesIt() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val resolver = context.contentResolver
        val uri = Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE)
        Settings.Global.putFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        var reduced: Boolean? = null
        composeRule.setContent { GanderTheme { reduced = isReducedMotion() } }
        composeRule.waitForIdle()
        assertEquals(false, reduced)

        Settings.Global.putFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 0f)
        resolver.notifyChange(uri, null)
        composeRule.waitForIdle()
        assertEquals("the setting was read again when it changed", true, reduced)

        Settings.Global.putFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        resolver.notifyChange(uri, null)
        composeRule.waitForIdle()
        assertEquals(false, reduced)
    }
}
