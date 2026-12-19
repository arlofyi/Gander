package fyi.arlo.gander.ui.fetch

import kotlin.math.ceil

/**
 * Smooths the speed of a download from progress samples, so the "time left" under a running fetch
 * does not jump with every burst. Plain Kotlin (the screen feeds it the clock), covered by JVM tests.
 *
 * Samples closer together than [MIN_STEP_MS] are ignored, a sample below the last one (the download
 * started over) restarts the measurement, and [secondsLeft] stays null until [MIN_STEPS] intervals
 * have been measured, so a fresh download shows no estimate rather than a wild one.
 */
class TransferRate(private val smoothing: Double = 0.3) {
    private var lastAtMs = NONE
    private var lastBytes = 0L
    private var bytesPerSecond = 0.0
    private var steps = 0

    fun sample(atMs: Long, bytes: Long) {
        if (lastAtMs == NONE || bytes < lastBytes) {
            lastAtMs = atMs
            lastBytes = bytes
            bytesPerSecond = 0.0
            steps = 0
            return
        }
        val elapsed = atMs - lastAtMs
        if (elapsed < MIN_STEP_MS) return
        val instant = (bytes - lastBytes) * 1000.0 / elapsed
        bytesPerSecond = if (steps == 0) instant else smoothing * instant + (1 - smoothing) * bytesPerSecond
        steps++
        lastAtMs = atMs
        lastBytes = bytes
    }

    /** Forget everything: the download stopped, so the next samples measure a new run. */
    fun reset() {
        lastAtMs = NONE
        bytesPerSecond = 0.0
        steps = 0
    }

    /** Whole seconds to move [remainingBytes] at the smoothed speed, rounded up; null while unknown or stalled. */
    fun secondsLeft(remainingBytes: Long): Long? {
        if (steps < MIN_STEPS || bytesPerSecond < MIN_RATE || remainingBytes <= 0) return null
        return ceil(remainingBytes / bytesPerSecond).toLong()
    }

    private companion object {
        const val NONE = -1L
        const val MIN_STEP_MS = 400L
        const val MIN_STEPS = 3
        const val MIN_RATE = 1.0
    }
}
