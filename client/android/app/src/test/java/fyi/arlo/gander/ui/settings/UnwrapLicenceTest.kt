package fyi.arlo.gander.ui.settings

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The licence texts are hard-wrapped files; the screen joins their lines without touching a word. */
class UnwrapLicenceTest {
    private fun asset(name: String) = File("src/main/assets/licenses/$name").readText()

    private fun words(text: String) = text.split(Regex("\\s+")).filter { it.isNotEmpty() && !it.all { c -> c == '-' || c == '=' } }

    @Test
    fun everyWordOfBothLicencesSurvivesAndNoLineIsHardWrapped() {
        for (name in listOf("inter-OFL.txt", "jetbrains-mono-OFL.txt")) {
            val raw = asset(name)
            val joined = unwrapLicence(raw)
            assertEquals("$name: the words are the same, in the same order", words(raw), words(joined))
            assertTrue("$name: paragraphs are separated by one blank line", joined.split("\n\n").size > 10)
            assertFalse("$name: a paragraph is one line", joined.split("\n\n").any { '\n' in it })
            assertFalse("$name: the rules made of dashes are gone", joined.lines().any { it.length > 5 && it.all { c -> c == '-' } })
        }
    }

    @Test
    fun aHeadingKeepsItsOwnParagraphAndWrappedLinesJoin() {
        val raw = "PREAMBLE\nThe goals of the Open Font License (OFL) are to stimulate\nworldwide development.\n\n" +
            "-----\nTITLE Version 1.1\n-----\n\nPERMISSION & CONDITIONS\n1) Neither the Font Software\nnor any part."
        assertEquals(
            "PREAMBLE\n\nThe goals of the Open Font License (OFL) are to stimulate worldwide development.\n\n" +
                "TITLE Version 1.1\n\nPERMISSION & CONDITIONS\n\n1) Neither the Font Software nor any part.",
            unwrapLicence(raw),
        )
    }

    @Test
    fun anEmptyTextStaysEmpty() {
        assertEquals("", unwrapLicence(""))
        assertEquals("", unwrapLicence("\n\n  \n"))
    }
}
