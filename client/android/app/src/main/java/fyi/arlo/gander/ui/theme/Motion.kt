package fyi.arlo.gander.ui.theme

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext

// Motion tokens from docs/design/2026-12-19-slate-and-signal.md section 3.6. Material 3 1.4.0 keeps
// `MotionScheme` and the `MaterialTheme(motionScheme = ...)` overload internal to Kotlin (public
// only in the bytecode), so Gander carries its own scheme with the same six specs and the same
// character, provided by `GanderTheme.motion`: spatial springs (position, size) are slightly
// bouncy, effects springs (colour, opacity) never overshoot. The repeating motion that survives is
// the live dot's halo; nothing else loops.

/** The motion scheme in force; `GanderTheme` provides the spring set, or the reduced one. */
val LocalGanderMotion = staticCompositionLocalOf<GanderMotionScheme> { SpringMotionScheme }

/**
 * Whether the user turned animations off ("Remove animations"), provided once by [GanderTheme] from
 * [rememberReducedMotionSetting], so one observer serves the whole tree. Null where no theme is above.
 */
val LocalReducedMotion = staticCompositionLocalOf<Boolean?> { null }

/** True when the user turned animations off ("Remove animations"): nothing moves, effects cross-fade. */
@Composable
fun isReducedMotion(): Boolean = LocalReducedMotion.current ?: rememberReducedMotionSetting()

/**
 * The system's animation setting, kept up to date: it is observed, so turning "Remove animations" on or
 * off while the app is open takes effect at once instead of at the next launch.
 */
@Composable
fun rememberReducedMotionSetting(): Boolean {
    val context = LocalContext.current
    var reduced by remember(context) { mutableStateOf(readReducedMotion(context)) }
    DisposableEffect(context) {
        val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) {
                reduced = readReducedMotion(context)
            }
        }
        context.contentResolver.registerContentObserver(
            Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE),
            false,
            observer,
        )
        // It may have changed between composing and registering.
        reduced = readReducedMotion(context)
        onDispose { context.contentResolver.unregisterContentObserver(observer) }
    }
    return reduced
}

private fun readReducedMotion(context: Context): Boolean =
    Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f

/** The six animation specs of the app: spatial for position and size, effects for colour and opacity. */
interface GanderMotionScheme {
    fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T>
    fun <T> fastSpatialSpec(): FiniteAnimationSpec<T>
    fun <T> slowSpatialSpec(): FiniteAnimationSpec<T>
    fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T>
    fun <T> fastEffectsSpec(): FiniteAnimationSpec<T>
    fun <T> slowEffectsSpec(): FiniteAnimationSpec<T>
}

/** Gander's spring set: spatial damping 0.8, stiffness 800 / 380 / 200; effects damping 1.0, 3800 / 1600 / 800. */
object SpringMotionScheme : GanderMotionScheme {
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.8f, stiffness = 380f)
    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.8f, stiffness = 800f)
    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 0.8f, stiffness = 200f)
    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 1f, stiffness = 1600f)
    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 1f, stiffness = 3800f)
    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = spring(dampingRatio = 1f, stiffness = 800f)
}

/** With reduced motion nothing moves (spatial changes snap) and colour and opacity cross-fade in 100 ms. */
object ReducedMotionScheme : GanderMotionScheme {
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = tween(GanderDurations.Micro)
    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = tween(GanderDurations.Micro)
    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = tween(GanderDurations.Micro)
}

/** Duration tokens in milliseconds, for the tweens that springs cannot express (shared axis, fades). */
object GanderDurations {
    /** Hover, press, toggle knob. */
    const val Micro = 100

    /** Dropdown, toast, nav indicator. */
    const val Component = 200

    /** Page change, sheet, dialog. */
    const val Screen = 300
}
