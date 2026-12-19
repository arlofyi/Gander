package fyi.arlo.gander.screenshots

import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.github.takahirom.roborazzi.captureRoboImage
import fyi.arlo.gander.ui.shell.LocalWindowWidthClass
import fyi.arlo.gander.ui.theme.GanderTheme
import java.io.File
import java.util.TimeZone
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.runner.RunWith
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.GraphicsMode

/** The device and theme combinations every screen is shot in. */
enum class Variant(
    val label: String,
    /** Robolectric resource qualifiers: width, height and density of the device. */
    val qualifiers: String,
    val dark: Boolean,
    val width: WindowWidthSizeClass,
) {
    PHONE_LIGHT("phone-light", "w411dp-h891dp-xxhdpi", dark = false, width = WindowWidthSizeClass.Compact),
    PHONE_DARK("phone-dark", "w411dp-h891dp-xxhdpi", dark = true, width = WindowWidthSizeClass.Compact),
    TABLET_LIGHT("tablet-light", "w840dp-h1200dp-xhdpi", dark = false, width = WindowWidthSizeClass.Expanded),
    TABLET_DARK("tablet-dark", "w840dp-h1200dp-xhdpi", dark = true, width = WindowWidthSizeClass.Expanded),
}

/**
 * Base of the screenshot tests: renders a screen's composable with fixed state in every [Variant]
 * and writes `src/test/screenshots/<screen>/<state>-<variant>.png`. A plain `testDebugUnitTest`
 * does not capture (Roborazzi's task type is none); `recordRoborazziDebug` writes the PNGs and
 * `verifyRoborazziDebug` fails when one differs from the committed image. Robolectric renders at
 * sdk 34 (see robolectric.properties), so these show layout, colour and type, not device chrome.
 */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
abstract class ScreenshotTest {
    @get:Rule
    val composeRule = createAndroidComposeRule<ComponentActivity>()

    private val defaultZone: TimeZone = TimeZone.getDefault()

    /** Dates and times are formatted in the default zone; pin it so the PNGs do not depend on the machine. */
    @Before
    fun pinTimeZone() = TimeZone.setDefault(TimeZone.getTimeZone("UTC"))

    @After
    fun restoreTimeZone() = TimeZone.setDefault(defaultZone)

    /** Renders [content] once per variant and captures it as `<screen>/<state>-<variant>.png`. */
    protected fun shoot(
        screen: String,
        state: String,
        variants: List<Variant> = Variant.entries,
        /** Virtual time to let pass before the capture: a delayed skeleton appears after 300 ms. */
        settleMillis: Long = 0,
        content: @Composable (Variant) -> Unit,
    ) {
        for (variant in variants) {
            RuntimeEnvironment.setQualifiers(variant.qualifiers)
            composeRule.activity.setContent {
                GanderTheme(darkTheme = variant.dark, dynamicColor = false) {
                    CompositionLocalProvider(LocalWindowWidthClass provides variant.width) {
                        Box(Modifier.fillMaxSize().background(GanderTheme.colors.bg)) { content(variant) }
                    }
                }
            }
            composeRule.waitForIdle()
            if (settleMillis > 0) {
                composeRule.mainClock.advanceTimeBy(settleMillis)
                composeRule.waitForIdle()
            }
            composeRule.onRoot().captureRoboImage(File("src/test/screenshots/$screen/$state-${variant.label}.png").path)
        }
    }
}
