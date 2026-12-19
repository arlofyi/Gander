package fyi.arlo.gander.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback

/**
 * The four haptic moments of the app (design document 5.2): a long-press that selects, a choice
 * that is confirmed, a tick between options, and a refusal. The platform maps each to the closest
 * effect the device supports; devices without a vibrator ignore them.
 */
@Immutable
class GanderHaptics internal constructor(private val perform: (HapticFeedbackType) -> Unit) {
    /** A long-press that starts a selection or opens a menu. */
    fun longPress() = perform(HapticFeedbackType.LongPress)

    /** A finished action: pairing succeeded, a fetch completed, a stream ended. */
    fun confirm() = perform(HapticFeedbackType.Confirm)

    /** One step of a choice: picking Preview, Fetch or Stream, pull to refresh passing its threshold. */
    fun tick() = perform(HapticFeedbackType.SegmentTick)

    /** An action that was refused: a wrong code, a locked computer. */
    fun reject() = perform(HapticFeedbackType.Reject)
}

@Composable
fun rememberGanderHaptics(): GanderHaptics {
    val feedback = LocalHapticFeedback.current
    return remember(feedback) { GanderHaptics { feedback.performHapticFeedback(it) } }
}
