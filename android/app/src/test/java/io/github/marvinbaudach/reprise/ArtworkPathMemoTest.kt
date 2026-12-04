package io.github.marvinbaudach.reprise

import java.io.DataOutputStream
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * The memo a new process starts from. Every test here is one way a persisted
 * path could be wrong, because a wrong path is a wrong cover on screen.
 */
class ArtworkPathMemoTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val existing = mutableSetOf<String>()
    private val warnings = mutableListOf<String>()

    @Test
    fun a_new_process_starts_from_the_paths_the_last_one_resolved() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        remember(first, URI_B, NOW_PLAYING, PATH_B)
        first.flush()

        val second = memo(file)

        assertEquals(ArtworkPathRecall.Known(PATH_A), second.recall(key(URI_A, LIST)))
        assertEquals(ArtworkPathRecall.Known(PATH_B), second.recall(key(URI_B, NOW_PLAYING)))
        assertTrue(second.recall(key(URI_A, NOW_PLAYING)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_thumbnail_that_no_longer_exists_is_not_handed_out() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        first.flush()
        existing.remove(PATH_A)

        val second = memo(file)

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_remembered_miss_stays_in_memory() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, null)
        remember(first, URI_B, LIST, PATH_B)
        first.flush()

        assertEquals(ArtworkPathRecall.Known(null), first.recall(key(URI_A, LIST)))
        val second = memo(file)

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertEquals(ArtworkPathRecall.Known(PATH_B), second.recall(key(URI_B, LIST)))
    }

    @Test
    fun clearing_drops_the_restored_paths_and_the_file() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        first.flush()
        val second = memo(file)

        second.clear()

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertFalse("the stale file must not survive a scan", file.exists())
        assertTrue(memo(file).recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_clear_before_the_first_lookup_is_not_undone_by_loading_the_file_afterwards() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        first.flush()
        val second = memo(file)

        second.clear()
        remember(second, URI_B, LIST, PATH_B)
        second.flush()

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertEquals(ArtworkPathRecall.Known(PATH_B), second.recall(key(URI_B, LIST)))
        assertTrue(memo(file).recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun forgetting_a_track_drops_every_size_of_it_from_memory_and_file() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        remember(first, URI_A, NOW_PLAYING, PATH_B)
        remember(first, URI_B, LIST, PATH_B)
        first.flush()
        val second = memo(file)

        second.forgetTrack(URI_A)
        second.flush()

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertTrue(second.recall(key(URI_A, NOW_PLAYING)) is ArtworkPathRecall.Unknown)
        val third = memo(file)
        assertTrue(third.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertEquals(ArtworkPathRecall.Known(PATH_B), third.recall(key(URI_B, LIST)))
    }

    @Test
    fun an_answer_that_was_in_flight_across_an_invalidation_is_not_remembered() {
        val memo = memo(memoFile())
        val started = (memo.recall(key(URI_A, LIST)) as ArtworkPathRecall.Unknown).generation

        memo.clear()
        memo.remember(key(URI_A, LIST), PATH_A, started)

        assertTrue(memo.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_corrupt_file_is_ignored_deleted_and_replaced_by_the_next_write() {
        val file = memoFile()
        file.parentFile?.mkdirs()
        file.writeBytes(byteArrayOf(1, 2, 3, 4, 5, 6, 7, 8, 9))
        val memo = memo(file)

        assertTrue(memo.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertFalse(file.exists())
        assertEquals(1, warnings.size)
        remember(memo, URI_A, LIST, PATH_A)
        memo.flush()

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo(file).recall(key(URI_A, LIST)))
    }

    @Test
    fun a_truncated_file_is_ignored_without_keeping_its_good_half() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        remember(first, URI_B, LIST, PATH_B)
        first.flush()
        file.writeBytes(file.readBytes().copyOf(file.length().toInt() - 5))

        val second = memo(file)

        assertTrue(second.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertTrue(second.recall(key(URI_B, LIST)) is ArtworkPathRecall.Unknown)
        assertFalse(file.exists())
    }

    @Test
    fun a_file_of_another_format_version_is_ignored_and_deleted() {
        val file = memoFile()
        file.parentFile?.mkdirs()
        // The layout of the first release: the old magic, then the entry count.
        DataOutputStream(file.outputStream()).use { output ->
            output.writeInt(0x52414D31)
            output.writeInt(1)
            output.writeUTF(LIST.name)
            output.writeUTF(URI_A)
            output.writeUTF(PATH_A)
        }
        existing += PATH_A
        val memo = memo(file)

        assertTrue(memo.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)

        assertFalse(file.exists())
        assertEquals(1, warnings.size)
    }

    @Test
    fun the_current_version_with_a_foreign_number_is_refused_too() {
        val file = memoFile()
        file.parentFile?.mkdirs()
        val first = memo(file)
        remember(first, URI_A, LIST, PATH_A)
        first.flush()
        val bytes = file.readBytes()
        // The version is the second int: bump its last byte.
        bytes[7] = (bytes[7] + 1).toByte()
        file.writeBytes(bytes)

        assertTrue(memo(file).recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertFalse(file.exists())
    }

    @Test
    fun a_forget_that_lands_while_the_file_is_being_written_is_not_undone_by_the_publish() {
        val file = memoFile()
        lateinit var memo: ArtworkPathMemo
        var removeWhileWriting: () -> Unit = {}
        memo = ArtworkPathMemo(
            file = file,
            schedule = { /* tests flush explicitly */ },
            thumbnailExists = { path -> path in existing },
            warn = { message, _ -> warnings += message },
            beforePublish = { removeWhileWriting() },
        )
        remember(memo, URI_A, LIST, PATH_A)
        removeWhileWriting = { memo.forgetTrack(URI_A) }

        memo.flush()

        assertFalse("the snapshot must not bring a forgotten path back", file.exists())
        assertTrue(memo(file).recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
        assertTrue(memo.recall(key(URI_A, LIST)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_clear_that_lands_while_the_file_is_being_written_is_not_undone_either() {
        val file = memoFile()
        lateinit var memo: ArtworkPathMemo
        memo = ArtworkPathMemo(
            file = file,
            schedule = { /* tests flush explicitly */ },
            thumbnailExists = { path -> path in existing },
            warn = { message, _ -> warnings += message },
            beforePublish = { memo.clear() },
        )
        remember(memo, URI_A, LIST, PATH_A)

        memo.flush()

        assertFalse(file.exists())
    }

    @Test
    fun an_unwritable_location_is_reported_and_never_thrown() {
        val blocker = folder.newFile("not-a-directory")
        val memo = memo(File(blocker, "artwork-paths.bin"))
        remember(memo, URI_A, LIST, PATH_A)

        memo.flush()

        assertEquals(1, warnings.size)
        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A, LIST)))
    }

    @Test
    fun a_write_is_debounced_and_scheduled_once_for_a_burst_of_changes() {
        val scheduled = mutableListOf<() -> Unit>()
        val memo = ArtworkPathMemo(
            file = memoFile(),
            schedule = { task -> scheduled += task },
            thumbnailExists = { true },
            warn = { _, _ -> },
        )

        repeat(20) { index -> remember(memo, "content://tracks/$index", LIST, "/covers/$index.png") }

        assertEquals(1, scheduled.size)
        scheduled.single().invoke()
        remember(memo, "content://tracks/late", LIST, "/covers/late.png")
        assertEquals(2, scheduled.size)
    }

    @Test
    fun a_memo_without_a_file_never_touches_the_disk() {
        val scheduled = mutableListOf<() -> Unit>()
        val memo = ArtworkPathMemo(file = null, schedule = { task -> scheduled += task })

        remember(memo, URI_A, LIST, PATH_A)

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A, LIST)))
        assertNull(scheduled.firstOrNull())
    }

    private fun memoFile() = File(folder.root, "cache/reprise/artwork-paths.bin")

    private fun memo(file: File) = ArtworkPathMemo(
        file = file,
        schedule = { /* tests flush explicitly */ },
        thumbnailExists = { path -> path in existing },
        warn = { message, _ -> warnings += message },
    )

    private fun remember(memo: ArtworkPathMemo, uri: String, size: AndroidArtworkSize, path: String?) {
        val key = key(uri, size)
        val started = when (val recalled = memo.recall(key)) {
            is ArtworkPathRecall.Unknown -> recalled.generation
            is ArtworkPathRecall.Known -> error("already remembered")
        }
        if (path != null) existing += path
        memo.remember(key, path, started)
    }

    private fun key(uri: String, size: AndroidArtworkSize) = ArtworkPathKey(uri, size)

    private companion object {
        val LIST = AndroidArtworkSize.LIST
        val NOW_PLAYING = AndroidArtworkSize.NOW_PLAYING
        const val URI_A = "content://tracks/a"
        const val URI_B = "content://tracks/b"
        const val PATH_A = "/cache/reprise/covers/a-168.png"
        const val PATH_B = "/cache/reprise/covers/b-168.png"
    }
}
