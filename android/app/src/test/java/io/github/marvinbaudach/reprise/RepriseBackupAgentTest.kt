package io.github.marvinbaudach.reprise

import java.io.File
import java.io.IOException
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class RepriseBackupAgentTest {
    private class Hold : HeldDatabase {
        var releases = 0
        override fun release() {
            releases += 1
        }
    }

    @Test
    fun theBlockRunsUnderTheHoldAndTheHoldIsReleasedAfterwards() {
        val hold = Hold()
        var releasesDuringBlock = -1

        val result = withDatabaseHeld(acquire = { hold }) {
            releasesDuringBlock = hold.releases
            "copied"
        }

        assertEquals("copied", result)
        assertEquals(0, releasesDuringBlock)
        assertEquals(1, hold.releases)
    }

    @Test
    fun theHoldIsReleasedWhenTheBlockThrows() {
        val hold = Hold()
        val failure = IOException("disk full")

        try {
            withDatabaseHeld(acquire = { hold }) { throw failure }
            fail("the block's failure must propagate")
        } catch (error: IOException) {
            assertSame(failure, error)
        }

        assertEquals(1, hold.releases)
    }

    @Test
    fun withoutADatabaseTheBlockRunsWithNothingToRelease() {
        var ran = false

        withDatabaseHeld(acquire = { null }) { ran = true }

        assertTrue(ran)
    }

    @Test
    fun whenTheHoldCannotBeTakenTheBlockDoesNotRunAndAnIoExceptionPropagates() {
        var ran = false
        val cause = IllegalStateException("database is locked")

        try {
            withDatabaseHeld(acquire = { throw cause }) { ran = true }
            fail("a failed acquire must fail the backup")
        } catch (error: IOException) {
            assertSame(cause, error.cause)
        }

        assertFalse(ran)
    }

    @Test
    fun aMissingNativeLibraryFailsTheBackupClosedToo() {
        var ran = false

        try {
            withDatabaseHeld(acquire = { throw UnsatisfiedLinkError("no library") }) { ran = true }
            fail("a failed acquire must fail the backup")
        } catch (error: IOException) {
            assertTrue(error.cause is UnsatisfiedLinkError)
        }

        assertFalse(ran)
    }

    @Test
    fun aFailingReleaseIsReportedAndDoesNotMaskTheBlocksResult() {
        val reported = mutableListOf<Throwable>()
        val broken = object : HeldDatabase {
            override fun release() = throw IllegalStateException("rollback failed")
        }

        val result = withDatabaseHeld(acquire = { broken }, onReleaseFailure = { reported += it }) { 7 }

        assertEquals(7, result)
        assertEquals(1, reported.size)
    }

    @Test
    fun theManifestNamesTheAgentAndDeclaresItFullBackupOnly() {
        val application = File("src/main/AndroidManifest.xml").inputStream().use { stream ->
            DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(stream)
        }.getElementsByTagName("application").item(0) as org.w3c.dom.Element

        assertEquals(".RepriseBackupAgent", application.getAttribute("android:backupAgent"))
        assertEquals("true", application.getAttribute("android:fullBackupOnly"))
    }
}
