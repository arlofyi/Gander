package fyi.arlo.gander.ui.browser

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import fyi.arlo.gander.screenshots.ShotSamples
import fyi.arlo.gander.ui.theme.GanderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.GraphicsMode

/** The path under the browser's title: compact to look at, 48 dp to touch, and the folder itself is not in it. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class BrowserBreadcrumbTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    private fun crumb(label: String) =
        composeRule.onNode(hasText(label) and hasClickAction() and hasAnyAncestor(hasTestTag(BrowserTags.BREADCRUMB)))

    @Test
    fun everyCrumbIsAtLeast48dpTallAndWideAndJumpsToItsFolder() {
        val jumped = mutableListOf<String>()
        composeRule.setContent {
            GanderTheme {
                // studio-pc > Projects > Clients, in Acme.
                BrowserContent(
                    ShotSamples.browser.copy(path = "Clients/Acme"),
                    BrowserActions(onFetchSelected = {}, onCrumbClick = { jumped += it }),
                )
            }
        }
        for (label in listOf("Projects", "Clients")) {
            crumb(label).assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(48.dp)
        }
        crumb("Clients").performClick()
        assertEquals(listOf("Clients"), jumped)
        // The folder you are in is the title, not a crumb.
        composeRule.onNodeWithTag(BrowserTags.BREADCRUMB).assertExists()
        composeRule.onNode(hasText("Acme") and hasAnyAncestor(hasTestTag(BrowserTags.BREADCRUMB))).assertDoesNotExist()
    }
}
