package fyi.arlo.gander.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The fingerprint is shown in groups for comparing by eye; grouping must add separators and nothing else. */
class GroupFingerprintTest {
    private val id = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8"

    @Test
    fun groupsOfFourSixteenCharactersToALine() {
        assertEquals(
            "AAEC AwQF BgcI CQoL\nDA0O DxAR EhMU FRYX\nGBka Gxwd Hh8",
            groupFingerprint(id),
        )
    }

    @Test
    fun droppingTheSeparatorsGivesTheOriginalBack() {
        assertEquals(id, groupFingerprint(id).replace(" ", "").replace("\n", ""))
        assertEquals("", groupFingerprint(""))
        assertEquals("AB", groupFingerprint("AB"))
        assertEquals("ABCD", groupFingerprint("ABCD"))
        assertEquals("ABCD E", groupFingerprint("ABCDE"))
    }

    @Test
    fun aLineHoldsAtMostFourGroups() {
        assertTrue(groupFingerprint(id).lines().all { it.split(' ').size <= 4 })
    }
}
