package fyi.arlo.gander

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import fyi.arlo.gander.ui.settings.LicenceTags
import fyi.arlo.gander.ui.settings.LicencesScreen
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The licences screen reads the font licence texts shipped in `assets/licenses/` (compiled by `assembleDebugAndroidTest`). */
@RunWith(AndroidJUnit4::class)
class LicencesScreenTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun everyBundledTypefaceHasARowThatOpensItsLicenceText() {
        composeRule.setContent { GanderTheme(dynamicColor = false) { LicencesScreen(onBack = {}) } }
        for (id in listOf("inter", "jetbrains-mono")) {
            composeRule.onNodeWithTag(LicenceTags.entry(id)).assertIsDisplayed()
            composeRule.onNodeWithTag(LicenceTags.text(id)).assertDoesNotExist()
            composeRule.onNodeWithTag(LicenceTags.entry(id)).performClick()
            composeRule.onNodeWithTag(LicenceTags.text(id)).assertIsDisplayed()
        }
    }
}
