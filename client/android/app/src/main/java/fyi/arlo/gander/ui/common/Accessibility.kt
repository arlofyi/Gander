package fyi.arlo.gander.ui.common

import android.content.Context
import android.os.Build
import android.view.accessibility.AccessibilityManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

// Two accessibility facts the chrome that hides itself depends on. Both used to be read once, when
// the screen was composed, so turning TalkBack on or changing the "time to take action" setting while
// a viewer was open changed nothing until the next visit.

/** True while a touch-exploration service (TalkBack) is on; follows it being turned on or off. */
@Composable
fun rememberTouchExploration(): Boolean {
    val context = LocalContext.current
    val manager = remember(context) { context.getSystemService(AccessibilityManager::class.java) }
    var exploring by remember(manager) { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val listener = AccessibilityManager.TouchExplorationStateChangeListener { exploring = it }
        manager?.addTouchExplorationStateChangeListener(listener)
        // It may have changed between composing and registering.
        exploring = manager?.isTouchExplorationEnabled == true
        onDispose { manager?.removeTouchExplorationStateChangeListener(listener) }
    }
    return exploring
}

/**
 * How long controls that hide themselves stay up: [baseMillis], or what the system recommends for
 * people who asked for more time (Android 10 and up: TalkBack, Switch Access, "time to take action").
 * Read each time it is needed, not remembered, so a change in Settings applies to the next timer.
 */
fun controlTimeoutMillis(context: Context, baseMillis: Long): Long {
    val manager = context.getSystemService(AccessibilityManager::class.java) ?: return baseMillis
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        manager.getRecommendedTimeoutMillis(baseMillis.toInt(), AccessibilityManager.FLAG_CONTENT_CONTROLS).toLong()
    } else {
        baseMillis
    }
}
