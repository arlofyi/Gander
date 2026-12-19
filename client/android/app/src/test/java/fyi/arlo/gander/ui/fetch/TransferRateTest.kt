package fyi.arlo.gander.ui.fetch

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class TransferRateTest {
    private val mib = 1024L * 1024L

    @Test
    fun noEstimateUntilEnoughSamplesWereMeasured() {
        val rate = TransferRate()
        rate.sample(0, 0)
        assertNull(rate.secondsLeft(100 * mib))
        rate.sample(1_000, 1 * mib)
        rate.sample(2_000, 2 * mib)
        assertNull("two intervals are not enough", rate.secondsLeft(100 * mib))
        rate.sample(3_000, 3 * mib)
        assertNotNull(rate.secondsLeft(100 * mib))
    }

    @Test
    fun aSteadyDownloadGivesTheRemainingBytesOverTheSpeedRoundedUp() {
        val rate = TransferRate()
        for (second in 0..4) rate.sample(second * 1_000L, second * mib)
        // 1 MiB per second, 10 MiB to go.
        assertEquals(10L, rate.secondsLeft(10 * mib))
        // 2.5 MiB to go is 2.5 s, shown as 3.
        assertEquals(3L, rate.secondsLeft(2 * mib + mib / 2))
    }

    @Test
    fun aBurstMovesTheEstimateOnlyPartWay() {
        val rate = TransferRate()
        for (second in 0..4) rate.sample(second * 1_000L, second * mib)
        // The next second brings 4 MiB: the smoothed speed is 1.9 MiB/s, not 4 (which would say 5 s).
        rate.sample(5_000, 4 * mib + 4 * mib)
        assertEquals(10L, rate.secondsLeft(18 * mib))
    }

    @Test
    fun samplesTooCloseTogetherAreIgnored() {
        val rate = TransferRate()
        for (second in 0..4) rate.sample(second * 1_000L, second * mib)
        rate.sample(4_100, 4 * mib + 50 * mib)
        assertEquals(10L, rate.secondsLeft(10 * mib))
    }

    @Test
    fun aDownloadThatStartedOverRestartsTheMeasurement() {
        val rate = TransferRate()
        for (second in 0..4) rate.sample(second * 1_000L, second * mib)
        rate.sample(5_000, 0)
        assertNull(rate.secondsLeft(10 * mib))
    }

    @Test
    fun aStalledDownloadHasNoEstimateAndResetForgetsTheRun() {
        val rate = TransferRate()
        for (second in 0..4) rate.sample(second * 1_000L, second * mib)
        repeat(60) { step -> rate.sample(5_000L + step * 1_000L, 4 * mib) }
        assertNull(rate.secondsLeft(10 * mib))
        for (second in 0..4) rate.sample(100_000L + second * 1_000L, 4 * mib + second * mib)
        assertNotNull(rate.secondsLeft(10 * mib))
        rate.reset()
        assertNull(rate.secondsLeft(10 * mib))
    }
}
