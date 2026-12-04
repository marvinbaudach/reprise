package io.github.marvinbaudach.reprise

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
 * The states of a remembered path: verified in this process, unverified
 * (restored, or marked by a scan) and claimed. Every test is one way a stale
 * cover could be served for good, or be checked more often than once.
 */
class ArtworkPathMemoRevalidationTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val existing = mutableSetOf<String>()

    @Test
    fun a_scan_keeps_every_real_path_and_the_file_it_was_written_to() {
        val file = memoFile()
        val memo = memo(file)
        remember(memo, URI_A, PATH_A)
        remember(memo, URI_B, PATH_B)
        memo.flush()

        memo.markAllUnverified()
        memo.flush()

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))
        assertTrue("a scan must not empty what the next process starts from", file.exists())
        val next = memo(file)
        assertEquals(ArtworkPathRecall.Known(PATH_A), next.recall(key(URI_A)))
        assertEquals(ArtworkPathRecall.Known(PATH_B), next.recall(key(URI_B)))
    }

    @Test
    fun a_scan_forgets_remembered_misses_because_it_may_have_found_a_cover() {
        val memo = memo(memoFile())
        remember(memo, URI_A, null)

        memo.markAllUnverified()

        assertTrue(memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_scan_before_the_first_lookup_does_not_read_or_lose_the_file() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, PATH_A)
        first.flush()
        val second = memo(file)

        second.markAllUnverified()

        assertEquals(ArtworkPathRecall.Known(PATH_A), second.recall(key(URI_A)))
        assertEquals(PATH_A, second.claimRevalidation(key(URI_A)))
    }

    @Test
    fun an_unverified_path_is_claimed_once_per_scan() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)
        assertNull("a path resolved in this process is verified", memo.claimRevalidation(key(URI_A)))

        memo.markAllUnverified()
        assertEquals(PATH_A, memo.claimRevalidation(key(URI_A)))
        assertNull(memo.claimRevalidation(key(URI_A)))
        assertEquals("a claimed path is still served", ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))
        assertNull(memo.claimRevalidation(key(URI_A)))

        memo.markAllUnverified()
        assertEquals("the next scan owes it again", PATH_A, memo.claimRevalidation(key(URI_A)))
    }

    @Test
    fun a_released_claim_is_owed_again_but_only_while_it_is_still_that_claim() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)
        remember(memo, URI_B, PATH_B)
        memo.markAllUnverified()
        assertEquals(PATH_A, memo.claimRevalidation(key(URI_A)))
        assertEquals(PATH_B, memo.claimRevalidation(key(URI_B)))

        memo.releaseRevalidation(key(URI_A), PATH_A)
        memo.releaseRevalidation(key(URI_B), PATH_A)

        assertEquals("the released claim is handed out again", PATH_A, memo.claimRevalidation(key(URI_A)))
        assertNull("a claim for another path is none of its business", memo.claimRevalidation(key(URI_B)))
    }

    @Test
    fun a_verified_or_forgotten_path_is_not_made_owed_by_a_release() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)
        remember(memo, URI_B, PATH_B)
        memo.forgetPath(key(URI_B), PATH_B)

        memo.releaseRevalidation(key(URI_A), PATH_A)
        memo.releaseRevalidation(key(URI_B), PATH_B)

        assertNull(memo.claimRevalidation(key(URI_A)))
        assertTrue(memo.recall(key(URI_B)) is ArtworkPathRecall.Unknown)
        assertNull(memo.claimRevalidation(key(URI_B)))
    }

    @Test
    fun a_restored_path_is_owed_a_check_once_it_has_been_handed_out() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, PATH_A)
        first.flush()
        val second = memo(file)

        assertNull("nothing to claim before the path was served", second.claimRevalidation(key(URI_A)))
        assertEquals(ArtworkPathRecall.Known(PATH_A), second.recall(key(URI_A)))

        assertEquals(PATH_A, second.claimRevalidation(key(URI_A)))
        assertNull(second.claimRevalidation(key(URI_A)))
    }

    @Test
    fun an_unverified_path_whose_thumbnail_vanished_is_not_served() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)
        memo.markAllUnverified()
        existing.remove(PATH_A)

        assertTrue(memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun an_answer_in_flight_across_a_scan_is_not_remembered() {
        val memo = memo(memoFile())
        val ticket = (memo.recall(key(URI_A)) as ArtworkPathRecall.Unknown).ticket

        memo.markAllUnverified()
        memo.remember(key(URI_A), PATH_A, ticket)

        assertTrue(memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_real_path_in_flight_across_new_album_covers_is_remembered_but_a_miss_is_not() {
        val memo = memo(memoFile())
        val real = (memo.recall(key(URI_A)) as ArtworkPathRecall.Unknown).ticket
        val miss = (memo.recall(key(URI_B)) as ArtworkPathRecall.Unknown).ticket

        memo.forgetMisses()
        existing += PATH_A
        memo.remember(key(URI_A), PATH_A, real)
        memo.remember(key(URI_B), null, miss)

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))
        assertTrue(memo.recall(key(URI_B)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun forgetting_a_path_takes_it_out_of_memory_and_the_next_file_only_if_it_is_the_same_path() {
        val file = memoFile()
        val memo = memo(file)
        remember(memo, URI_A, PATH_A)

        assertFalse(memo.forgetPath(key(URI_A), PATH_B))
        assertEquals("another path is none of its business", ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))

        assertTrue("it was the remembered path", memo.forgetPath(key(URI_A), PATH_A))
        assertFalse("and now it is gone", memo.forgetPath(key(URI_A), PATH_A))
        memo.flush()

        assertTrue(memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
        assertTrue(memo(file).recall(key(URI_A)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_fresh_read_neither_consults_nor_writes_the_memo() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)
        val ticket = (memo.recall(key(URI_B)) as ArtworkPathRecall.Unknown).ticket

        memo.readingFresh {
            assertTrue("the remembered path is not handed out", memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
            memo.remember(key(URI_A), PATH_B, ticket)
            memo.remember(key(URI_B), null, ticket)
        }

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))
        assertTrue("and nothing was remembered", memo.recall(key(URI_B)) is ArtworkPathRecall.Unknown)
        assertTrue(memo.remembers(key(URI_A), PATH_A))
        assertFalse(memo.remembers(key(URI_A), PATH_B))
    }

    @Test
    fun a_fresh_read_ends_with_its_block_even_when_the_block_throws() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)

        runCatching { memo.readingFresh { error("the provider is closed") } }

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A)))
    }

    @Test
    fun a_rejected_path_stays_a_miss_until_the_next_scan() {
        val memo = memo(memoFile())
        remember(memo, URI_A, PATH_A)

        memo.rejectPath(key(URI_A), PATH_A)
        memo.flush()

        assertEquals(ArtworkPathRecall.Known(null), memo.recall(key(URI_A)))
        memo.markAllUnverified()
        assertTrue(memo.recall(key(URI_A)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun after_a_change_the_other_sizes_go_but_the_resolved_key_stays() {
        val file = memoFile()
        val memo = memo(file)
        remember(memo, URI_A, PATH_A, AndroidArtworkSize.LIST)
        remember(memo, URI_A, PATH_B, AndroidArtworkSize.NOW_PLAYING)
        remember(memo, URI_B, PATH_B, AndroidArtworkSize.LIST)
        memo.flush()

        memo.forgetOtherSizes(key(URI_A, AndroidArtworkSize.LIST))
        memo.flush()

        assertEquals(ArtworkPathRecall.Known(PATH_A), memo.recall(key(URI_A, AndroidArtworkSize.LIST)))
        assertTrue(memo.recall(key(URI_A, AndroidArtworkSize.NOW_PLAYING)) is ArtworkPathRecall.Unknown)
        assertEquals(ArtworkPathRecall.Known(PATH_B), memo.recall(key(URI_B, AndroidArtworkSize.LIST)))
        val next = memo(file)
        assertTrue(next.recall(key(URI_A, AndroidArtworkSize.NOW_PLAYING)) is ArtworkPathRecall.Unknown)
    }

    @Test
    fun a_path_resolved_after_the_file_was_read_wins_over_the_restored_one_in_the_next_file() {
        val file = memoFile()
        val first = memo(file)
        remember(first, URI_A, PATH_A)
        first.flush()
        val second = memo(file)
        assertEquals(ArtworkPathRecall.Known(PATH_A), second.recall(key(URI_A)))
        second.forgetPath(key(URI_A), PATH_A)
        remember(second, URI_A, PATH_B)
        second.flush()

        assertEquals(ArtworkPathRecall.Known(PATH_B), memo(file).recall(key(URI_A)))
        assertFalse(file.length() == 0L)
    }

    private fun memoFile() = File(folder.root, "cache/reprise/artwork-paths.bin")

    private fun memo(file: File) = ArtworkPathMemo(
        file = file,
        schedule = { /* tests flush explicitly */ },
        thumbnailExists = { path -> path in existing },
        warn = { _, _ -> },
    )

    private fun remember(
        memo: ArtworkPathMemo,
        uri: String,
        path: String?,
        size: AndroidArtworkSize = AndroidArtworkSize.LIST,
    ) {
        val ticket = (memo.recall(key(uri, size)) as ArtworkPathRecall.Unknown).ticket
        if (path != null) existing += path
        memo.remember(key(uri, size), path, ticket)
    }

    private fun key(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) =
        ArtworkPathKey(uri, size)

    private companion object {
        const val URI_A = "content://tracks/a"
        const val URI_B = "content://tracks/b"
        const val PATH_A = "/cache/reprise/covers/a-168.png"
        const val PATH_B = "/cache/reprise/covers/b-168.png"
    }
}
