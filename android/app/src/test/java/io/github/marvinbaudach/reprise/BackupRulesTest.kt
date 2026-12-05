package io.github.marvinbaudach.reprise

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Test
import org.w3c.dom.Element

/**
 * Pins what travels to a new device. The three lists (Android 6-11, cloud
 * backup and device transfer) must say the same thing, and they are an
 * include list: a file added to `filesDir` stays out until it is named here
 * and in this test.
 */
class BackupRulesTest {
    private val expected = setOf(
        "file:reprise.db",
        "file:reprise.db-wal",
        "file:android-play-count.journal",
        "file:android-listens-back-export.journal",
        "file:android-queue-snapshot.v1",
        "file:android-resume-position.v1",
        "sharedpref:reprise_android.xml",
    )

    @Test
    fun theAndroid6To11ListIsTheExpectedSet() {
        assertEquals(expected, includes(root("backup_rules.xml")))
    }

    @Test
    fun theCloudBackupListIsTheExpectedSet() {
        assertEquals(expected, includes(section("data_extraction_rules.xml", "cloud-backup")))
    }

    @Test
    fun theDeviceTransferListIsTheExpectedSet() {
        assertEquals(expected, includes(section("data_extraction_rules.xml", "device-transfer")))
    }

    private fun root(name: String): Element = File("src/main/res/xml/$name").inputStream()
        .use { DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(it) }
        .documentElement

    private fun section(name: String, tag: String): Element {
        val nodes = root(name).getElementsByTagName(tag)
        assertEquals("$name must have exactly one <$tag>", 1, nodes.length)
        return nodes.item(0) as Element
    }

    /** `domain:path` of every `<include>`; an exclude would make the list lie. */
    private fun includes(parent: Element): Set<String> {
        assertEquals(0, parent.getElementsByTagName("exclude").length)
        val nodes = parent.getElementsByTagName("include")
        val all = (0 until nodes.length).map { nodes.item(it) as Element }
            .map { "${it.getAttribute("domain")}:${it.getAttribute("path")}" }
        assertEquals("duplicate include", all.size, all.toSet().size)
        return all.toSet()
    }
}
