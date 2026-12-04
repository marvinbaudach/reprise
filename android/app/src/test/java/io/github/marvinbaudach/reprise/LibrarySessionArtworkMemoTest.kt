package io.github.marvinbaudach.reprise

import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * Cold start: every visible cover used to pay a document-provider open and a
 * tag parse, one row after another, although its thumbnail was already on disk.
 * The paths a session resolved now survive the process, and these tests are the
 * ways that could go wrong.
 */
class LibrarySessionArtworkMemoTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val existing = mutableSetOf<String>()
    private val resolves = AtomicInteger()
    private var scanned = 0

    @Test
    fun a_new_process_resolves_nothing_for_an_entry_that_is_still_valid() {
        val file = memoFile()
        val first = session(memo(file))
        assertEquals(PATH_A, first.artworkFor(URI_A))
        assertEquals(1, resolves.get())
        flush(first)

        val second = session(memo(file))

        assertEquals(PATH_A, second.artworkFor(URI_A))
        assertEquals("the thumbnail path comes from the file", 1, resolves.get())
    }

    @Test
    fun a_thumbnail_that_was_purged_is_resolved_again() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)
        flush(first)
        existing.remove(PATH_A)

        val second = session(memo(file))

        assertEquals(PATH_A, second.artworkFor(URI_A).also { existing += PATH_A })
        assertEquals(2, resolves.get())
    }

    @Test
    fun a_scan_keeps_what_the_previous_process_remembered_and_owes_it_a_check() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)
        flush(first)
        val second = session(memo(file))

        second.rescan { }

        assertEquals(PATH_A, second.artworkFor(URI_A))
        assertEquals("a scan alone does not read again", 1, resolves.get())
        assertEquals("the check is owed", PATH_A, memos.getValue(second).claimRevalidation(key(URI_A)))
        assertEquals(1, scanned)
    }

    @Test
    fun a_scan_between_processes_does_not_empty_the_file() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)
        first.artworkFor(URI_B)
        flush(first)

        first.rescan { }
        first.autoScan()
        flush(first)

        assertTrue("both scans left the file", file.isFile)
        val second = session(memo(file))
        assertEquals(PATH_A, second.artworkFor(URI_A))
        assertEquals(PATH_B, second.artworkFor(URI_B))
        assertEquals("the new process reads nothing", 2, resolves.get())
    }

    @Test
    fun an_automatic_scan_marks_the_paths_unverified_too() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)

        first.autoScan()

        assertEquals(PATH_A, memos.getValue(first).claimRevalidation(key(URI_A)))
        assertEquals(1, scanned)
    }

    @Test
    fun choosing_another_tree_forgets_the_paths_of_the_old_one_and_deletes_the_file() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)
        flush(first)
        val second = session(memo(file))

        second.chooseTree("content://other-tree") { }

        assertFalse(file.exists())
        assertEquals(PATH_A, second.artworkFor(URI_A))
        assertEquals("the new tree is read from scratch", 2, resolves.get())
    }

    @Test
    fun a_fetched_cover_drops_the_persisted_path_of_that_track_only() {
        val file = memoFile()
        val first = session(memo(file))
        first.artworkFor(URI_A)
        first.artworkFor(URI_B)
        flush(first)
        val second = session(memo(file))

        second.artworkFetched(URI_A, AndroidArtworkSize.LIST)
        assertEquals(PATH_B, second.artworkFor(URI_B))
        assertEquals(PATH_A, second.artworkFor(URI_A))

        assertEquals("only the fetched track is resolved again", 3, resolves.get())
    }

    @Test
    fun a_corrupt_memo_file_costs_one_normal_resolve_and_is_rewritten() {
        val file = memoFile()
        file.parentFile?.mkdirs()
        file.writeText("this is not a memo")
        val session = session(memo(file))

        assertEquals(PATH_A, session.artworkFor(URI_A))
        assertEquals(1, resolves.get())
        flush(session)

        val next = session(memo(file))
        assertEquals(PATH_A, next.artworkFor(URI_A))
        assertEquals(1, resolves.get())
    }

    @Test
    fun misses_are_not_carried_across_a_restart() {
        val file = memoFile()
        val first = session(memo(file))
        assertNull(first.artworkFor(MISSING_URI))
        flush(first)

        val second = session(memo(file))

        assertNull(second.artworkFor(MISSING_URI))
        assertEquals("a cover may have been downloaded while the app was closed", 2, resolves.get())
    }

    @Test
    fun a_second_session_in_the_same_process_shares_the_first_ones_answers() {
        val shared = memo(memoFile())
        session(shared).artworkFor(URI_A)

        assertEquals(PATH_A, session(shared).artworkFor(URI_A))
        assertEquals(1, resolves.get())
    }

    private fun flush(session: LibrarySession) = memos.getValue(session).flush()

    private val memos = mutableMapOf<LibrarySession, ArtworkPathMemo>()

    private fun session(memo: ArtworkPathMemo): LibrarySession {
        val base = fakeLibrarySessionPort(
            artworkFor = { uri, _ ->
                resolves.incrementAndGet()
                val path = when (uri) {
                    URI_A -> PATH_A
                    URI_B -> PATH_B
                    else -> null
                }
                if (path != null) existing += path
                path
            },
            artworkFetched = { uri, _ -> if (uri == URI_A) PATH_A else null },
        )
        val port = object : LibrarySessionPort by base {
            override fun artworkMemo() = memo

            override fun rememberedTreeUri() = "content://tree"

            override fun isTreeReadable(treeUri: String) = true

            override fun scan(report: (LibraryScreenState.Scanning) -> Unit) {
                scanned += 1
            }
        }
        return LibrarySession(port).also { memos[it] = memo }
    }

    private fun key(uri: String) = ArtworkPathKey(uri, AndroidArtworkSize.LIST)

    private fun memoFile() = File(folder.root, "cache/reprise/artwork-paths.bin")

    private fun memo(file: File) = ArtworkPathMemo(
        file = file,
        schedule = { /* tests flush explicitly */ },
        thumbnailExists = { path -> path in existing },
        warn = { _, _ -> },
    )

    private companion object {
        const val URI_A = "content://tracks/a"
        const val URI_B = "content://tracks/b"
        const val MISSING_URI = "content://tracks/none"
        const val PATH_A = "/cache/reprise/covers/a-168.png"
        const val PATH_B = "/cache/reprise/covers/b-168.png"
    }
}
