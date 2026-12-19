package fyi.arlo.gander.screenshots

import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.windowsizeclass.WindowHeightSizeClass
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.github.takahirom.roborazzi.captureRoboImage
import fyi.arlo.gander.ui.shell.GanderAppShell
import fyi.arlo.gander.ui.shell.LocalWindowHeightClass
import fyi.arlo.gander.ui.shell.LocalWindowWidthClass
import fyi.arlo.gander.ui.shell.shellChrome
import fyi.arlo.gander.ui.shell.usesTabletLayout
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
    val height: WindowHeightSizeClass,
) {
    PHONE_LIGHT("phone-light", "w411dp-h891dp-xxhdpi", dark = false, WindowWidthSizeClass.Compact, WindowHeightSizeClass.Medium),
    PHONE_DARK("phone-dark", "w411dp-h891dp-xxhdpi", dark = true, WindowWidthSizeClass.Compact, WindowHeightSizeClass.Medium),
    TABLET_LIGHT("tablet-light", "w840dp-h1200dp-xhdpi", dark = false, WindowWidthSizeClass.Expanded, WindowHeightSizeClass.Expanded),
    TABLET_DARK("tablet-dark", "w840dp-h1200dp-xhdpi", dark = true, WindowWidthSizeClass.Expanded, WindowHeightSizeClass.Expanded),

    /** A tablet in portrait: Medium width with room for the rail and both panes. */
    MEDIUM_LIGHT("medium-light", "w800dp-h1280dp-xhdpi", dark = false, WindowWidthSizeClass.Medium, WindowHeightSizeClass.Expanded),
    MEDIUM_DARK("medium-dark", "w800dp-h1280dp-xhdpi", dark = true, WindowWidthSizeClass.Medium, WindowHeightSizeClass.Expanded),

    /** The bottom of the Medium range (a small tablet, a foldable): the rail, one pane. */
    NARROW_LIGHT("narrow-light", "w600dp-h960dp-xhdpi", dark = false, WindowWidthSizeClass.Medium, WindowHeightSizeClass.Expanded),
    ;

    /** True when the app draws its tablet layout (rail) in this variant. */
    val tablet: Boolean get() = usesTabletLayout(width, height)

    companion object {
        /** Phone and tablet, light and dark: what every screen is shot in. */
        val STANDARD = listOf(PHONE_LIGHT, PHONE_DARK, TABLET_LIGHT, TABLET_DARK)

        /** [STANDARD] plus the Medium-width tablet in light and dark. */
        val WITH_MEDIUM = STANDARD + listOf(MEDIUM_LIGHT, MEDIUM_DARK)

        /** The tablet widths only, the narrow one included: what the two-pane screens are shot in. */
        val TABLETS = listOf(TABLET_LIGHT, TABLET_DARK, MEDIUM_LIGHT, MEDIUM_DARK, NARROW_LIGHT)
    }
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
        variants: List<Variant> = Variant.STANDARD,
        /** Virtual time to let pass before the capture: a delayed skeleton appears after 300 ms. */
        settleMillis: Long = 0,
        /** Runs once the screen is up and before the capture: scroll to what the shot is about. */
        beforeCapture: () -> Unit = {},
        content: @Composable (Variant) -> Unit,
    ) {
        for (variant in variants) {
            RuntimeEnvironment.setQualifiers(variant.qualifiers)
            composeRule.activity.setContent {
                GanderTheme(darkTheme = variant.dark, dynamicColor = false) {
                    CompositionLocalProvider(
                        LocalWindowWidthClass provides variant.width,
                        LocalWindowHeightClass provides variant.height,
                    ) {
                        Box(Modifier.fillMaxSize().background(GanderTheme.colors.bg)) { content(variant) }
                    }
                }
            }
            composeRule.waitForIdle()
            if (settleMillis > 0) {
                composeRule.mainClock.advanceTimeBy(settleMillis)
                composeRule.waitForIdle()
            }
            beforeCapture()
            composeRule.waitForIdle()
            composeRule.onRoot().captureRoboImage(File("src/test/screenshots/$screen/$state-${variant.label}.png").path)
        }
    }

    /**
     * [content] as the real app draws it on [route]: inside the app shell (navigation rail, reading
     * width) in the tablet variants, bare on the phone (its bottom bar belongs to the shell shot).
     */
    @Composable
    protected fun Shelled(route: String, variant: Variant, content: @Composable () -> Unit) {
        if (!variant.tablet) {
            content()
            return
        }
        GanderAppShell(chrome = shellChrome(route), downloadsBusy = false, onNavigate = {}, content = content)
    }
}
