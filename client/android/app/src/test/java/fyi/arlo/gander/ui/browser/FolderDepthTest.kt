package fyi.arlo.gander.ui.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The direction of the folder transition: deeper slides in from the right, up slides in from the left. */
class FolderDepthTest {
    @Test
    fun theRootIsZeroAndEachFolderAddsOne() {
        assertEquals(0, folderDepth(""))
        assertEquals(1, folderDepth("Clients"))
        assertEquals(2, folderDepth("Clients/Acme"))
        assertEquals(3, folderDepth("Clients/Acme/2026"))
    }

    @Test
    fun openingAFolderGoesDeeperAndGoingUpGoesBack() {
        assertTrue(folderDepth("Clients/Acme") > folderDepth("Clients"))
        assertTrue(folderDepth("") < folderDepth("Clients"))
    }
}
