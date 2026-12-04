package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * A check that finds a mismatch has to be sure before it takes a cover off the
 * screen. A failed open of the file, or a file a sync is rewriting, reads as
 * "no cover" or falls through to the folder image, both ordinary answers; one
 * read cannot tell them from a cover that really changed. So a mismatch is read
 * once more after a pause, and only the same answer twice counts.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrackArtworkRevalidationConfirmTest {
    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var world: CoverRevalidationWorld
    private val key = ArtworkPathKey(COVER_URI_A, AndroidArtworkSize.LIST)

    @Before
    fun setUp() {
        world = CoverRevalidationWorld(folder.root.resolve("cache/reprise/artwork-paths.bin"))
        world.providerPath[COVER_URI_A] = COVER_PATH_OLD
    }

    /** A process that remembers A's old cover, with the next provider reads of A scripted. */
    private fun restarted(vararg reads: () -> String?): CoverRevalidationWorld.Process {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        val second = world.process()
        world.providerScript[COVER_URI_A] = ArrayDeque(reads.toList())
        return second
    }

    /** Serves A from the memo and lets the check make its first read, then wait. */
    private fun CoverRevalidationWorld.Process.servedAndFirstReadDone(): MutableList<ArtworkVisual?> {
        val delivered = load(COVER_URI_A)
        drain()
        return delivered
    }

    private fun CoverRevalidationWorld.Process.passConfirmationDelay() =
        checkLane.advanceTimeBy(REVALIDATION_CONFIRM_DELAY_MS)

    private fun assertNothingChanged(process: CoverRevalidationWorld.Process) {
        assertEquals("no bump", 0L, process.artwork.coverRevision(COVER_URI_A))
        assertEquals(
            "the cache's revision did not move either",
            0L,
            process.cache.trackRevision(COVER_URI_A),
        )
        assertNotNull("the shelf keeps the real cover", process.cache.artwork(process.request(COVER_URI_A)))
        assertFalse(process.cache.artwork(process.request(COVER_URI_A))?.generated == true)
        assertEquals(
            "the memo still holds the served path",
            ArtworkPathRecall.Known(COVER_PATH_OLD),
            process.memo.recall(key),
        )
    }

    @Test
    fun a_no_cover_answer_that_the_second_read_contradicts_changes_nothing() {
        val second = restarted({ null })
        val readsBefore = world.reads.get()

        val delivered = second.servedAndFirstReadDone()
        assertEquals("one read, then the pause", readsBefore + 1, world.reads.get())
        assertEquals(
            "the first answer is not the memo's: the old path is still served meanwhile",
            ArtworkPathRecall.Known(COVER_PATH_OLD),
            second.memo.recall(key),
        )
        second.passConfirmationDelay()
        second.drain()

        assertEquals("two reads, and the pause was the named one", readsBefore + 2, world.reads.get())
        assertEquals(listOf(REVALIDATION_CONFIRM_DELAY_MS), second.checkLane.requestedDelays)
        assertEquals(listOf(world.oldCover), delivered.bitmaps())
        assertNothingChanged(second)
    }

    @Test
    fun a_folder_image_answer_that_the_second_read_contradicts_changes_nothing() {
        val second = restarted({ COVER_PATH_FOLDER })

        second.servedAndFirstReadDone()
        assertEquals(
            "the folder image is not remembered, nor persisted",
            ArtworkPathRecall.Known(COVER_PATH_OLD),
            second.memo.recall(key),
        )
        second.passConfirmationDelay()
        second.drain()
        second.memo.flush()

        assertNothingChanged(second)
        assertEquals(
            "the file still names the old cover",
            ArtworkPathRecall.Known(COVER_PATH_OLD),
            world.process().memo.recall(key),
        )
    }

    @Test
    fun a_cover_that_is_gone_twice_ends_on_the_placeholder() {
        val second = restarted({ null }, { null })
        world.providerPath[COVER_URI_A] = null

        val delivered = second.servedAndFirstReadDone()
        assertEquals("nothing happens before the second read", 0L, second.artwork.coverRevision(COVER_URI_A))
        second.passConfirmationDelay()
        second.drain()

        assertEquals(listOf(world.oldCover), delivered.bitmaps())
        assertEquals(1L, second.artwork.coverRevision(COVER_URI_A))
        assertNull(second.cache.artwork(second.request(COVER_URI_A)))
        val reread = second.load(COVER_URI_A)
        second.drain()
        assertTrue("the placeholder", reread.single()?.generated == true)
    }

    @Test
    fun a_new_cover_named_twice_is_swapped_in() {
        val second = restarted({ COVER_PATH_NEW }, { COVER_PATH_NEW })
        world.providerPath[COVER_URI_A] = COVER_PATH_NEW

        second.servedAndFirstReadDone()
        assertEquals(0L, second.artwork.coverRevision(COVER_URI_A))
        second.passConfirmationDelay()
        second.drain()

        assertEquals(1L, second.artwork.coverRevision(COVER_URI_A))
        val reread = second.load(COVER_URI_A)
        second.drain()
        assertEquals(listOf(world.newCover), reread.bitmaps())
        assertEquals(
            "what the surface read is remembered",
            ArtworkPathRecall.Known(COVER_PATH_NEW),
            second.memo.recall(key),
        )
    }

    @Test
    fun two_different_mismatches_are_not_a_change() {
        val second = restarted({ COVER_PATH_NEW }, { COVER_PATH_B })

        second.servedAndFirstReadDone()
        second.passConfirmationDelay()
        second.drain()

        assertNothingChanged(second)
    }

    @Test
    fun a_second_read_that_throws_leaves_the_cover_alone() {
        val second = restarted({ null }, { error("the provider is closed") })

        val delivered = second.servedAndFirstReadDone()
        second.passConfirmationDelay()
        second.drain()

        assertEquals(listOf(world.oldCover), delivered.bitmaps())
        assertNothingChanged(second)
    }

    @Test
    fun an_unconfirmed_mismatch_is_not_checked_again_in_a_loop() {
        val second = restarted({ null })
        second.servedAndFirstReadDone()
        second.passConfirmationDelay()
        second.drain()
        val readsAfterCheck = world.reads.get()

        repeat(3) { second.load(COVER_URI_A) }
        second.settle()

        assertEquals("claimed for this epoch: no read", readsAfterCheck, world.reads.get())

        // The next library scan opens a new epoch and the cover is owed a check again.
        second.session.rescan { }
        second.load(COVER_URI_A)
        second.settle()
        assertEquals(readsAfterCheck + 1, world.reads.get())
    }

    @Test
    fun the_second_read_looks_at_the_list_again_before_it_reads() {
        world.providerPath[COVER_URI_B] = COVER_PATH_B
        val second = restarted({ null })
        second.servedAndFirstReadDone()
        val readsAfterFirst = world.reads.get()
        // A row asks while the check sleeps and has no answer yet.
        second.load(COVER_URI_B)

        second.passConfirmationDelay()
        assertEquals("the check waits for the row", readsAfterFirst, world.reads.get())

        second.lane.runAll()
        second.checkLane.advanceTimeBy(REVALIDATION_POLL_MS)
        assertEquals(readsAfterFirst + 2, world.reads.get())
    }

    @Test
    fun two_sizes_of_one_cover_that_mismatch_at_the_same_time_are_evicted_once() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.resolveOnce(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = COVER_PATH_NEW
        val second = world.process()
        val readsBefore = world.reads.get()
        second.load(COVER_URI_A)
        second.load(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        second.lane.runAll()

        // Both checks read once and then wait; they interleave on the one lane.
        second.checkLane.runAll()
        assertEquals(readsBefore + 2, world.reads.get())
        second.passConfirmationDelay()
        second.drain()

        assertEquals("one bump", 1L, second.artwork.coverRevision(COVER_URI_A))
        assertEquals(
            "the second size finds its entry gone and does not read a second time",
            readsBefore + 3,
            world.reads.get(),
        )
    }

    private companion object {
        const val COVER_PATH_FOLDER = "/cache/reprise/covers/folder-168.png"
    }
}
