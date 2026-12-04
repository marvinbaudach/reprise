package io.github.marvinbaudach.reprise

import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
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
 * Serve first, check afterwards. A remembered path puts the cover on screen
 * without a provider read; whether the cover behind it is still the same is
 * asked once afterwards, and a surface that showed the old one ends on the new
 * one. Each test is one way the cover on screen could be wrong, or the check
 * could cost more than it should. The lane is hand-driven, so the order of the
 * work is part of what is asserted.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrackArtworkRevalidationTest {
    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var world: CoverRevalidationWorld

    @Before
    fun setUp() {
        world = CoverRevalidationWorld(folder.root.resolve("cache/reprise/artwork-paths.bin"))
        world.providerPath[COVER_URI_A] = COVER_PATH_OLD
    }

    @Test
    fun a_valid_remembered_path_answers_before_any_provider_read_and_is_checked_exactly_once() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.session.rescan { }
        first.memo.flush()
        val readsBefore = world.reads.get()

        val second = world.process()
        val delivered = second.load(COVER_URI_A)
        second.lane.runNext()

        assertEquals("the cover is on screen", listOf(world.oldCover), delivered.bitmaps())
        assertEquals("without a provider read", readsBefore, world.reads.get())

        second.settle()
        assertEquals("one background read confirms it", readsBefore + 1, world.reads.get())
        assertEquals("a confirmed cover is left alone", 1, delivered.size)
        assertEquals(0L, second.artwork.coverRevision(COVER_URI_A))

        second.load(COVER_URI_A)
        second.settle()
        assertEquals("never again in this epoch", readsBefore + 1, world.reads.get())
    }

    @Test
    fun a_cover_that_changed_between_processes_is_shown_old_then_replaced() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = COVER_PATH_NEW

        val second = world.process()
        val shown = second.load(COVER_URI_A)
        second.settle()

        assertEquals("the old cover first", listOf(world.oldCover), shown.bitmaps())
        assertNull(
            "the real shelf no longer holds the old cover",
            second.cache.artwork(second.request(COVER_URI_A)),
        )
        assertEquals("the surfaces are told", 1L, second.artwork.coverRevision(COVER_URI_A))

        // What a surface does when its revision moves: read again.
        val reread = second.load(COVER_URI_A)
        second.settle()

        assertEquals(listOf(world.newCover), reread.bitmaps())
        assertSame(
            world.newCover,
            second.cache.artwork(second.request(COVER_URI_A))?.image?.asAndroidBitmap(),
        )
        assertEquals(
            "the new path is remembered",
            ArtworkPathRecall.Known(COVER_PATH_NEW),
            second.memo.recall(ArtworkPathKey(COVER_URI_A, AndroidArtworkSize.LIST)),
        )
    }

    @Test
    fun a_cover_that_was_removed_between_processes_ends_on_the_placeholder() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = null

        val second = world.process()
        val shown = second.load(COVER_URI_A)
        second.settle()
        assertEquals(listOf(world.oldCover), shown.bitmaps())
        assertEquals(1L, second.artwork.coverRevision(COVER_URI_A))

        val reread = second.load(COVER_URI_A)
        second.settle()

        assertTrue("the placeholder, not the old cover", reread.single()?.generated == true)
        assertNull(second.cache.resolvedArtworkAcrossSizes(second.request(COVER_URI_A)))
    }

    @Test
    fun a_change_drops_the_track_at_every_size_and_forgets_its_other_memo_entries() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.resolveOnce(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = COVER_PATH_NEW
        val second = world.process()
        second.cache.putArtwork(
            second.request(COVER_URI_A),
            ArtworkVisual(world.oldCover.asImageBitmap(), ambientColors = null),
        )

        second.load(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        second.settle()

        assertNull(second.cache.artwork(second.request(COVER_URI_A)))
        assertNull(second.cache.artwork(second.request(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)))
        assertTrue(
            "the list size was made from the old cover and is not served any more",
            second.memo.recall(ArtworkPathKey(COVER_URI_A, AndroidArtworkSize.LIST))
                is ArtworkPathRecall.Unknown,
        )
    }

    @Test
    fun two_sizes_of_one_changed_track_are_evicted_once() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.resolveOnce(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = COVER_PATH_NEW
        val second = world.process()
        val readsBefore = world.reads.get()

        second.load(COVER_URI_A)
        second.load(COVER_URI_A, AndroidArtworkSize.NOW_PLAYING)
        second.settle()

        // The first check found the change and dropped the other size's entry; the
        // second check has nothing left to compare and must not evict again. Each
        // size read once before the pause; only the size that evicted read again.
        assertEquals("one round of eviction, one bump", 1L, second.artwork.coverRevision(COVER_URI_A))
        assertEquals("two reads for the size that evicted, one for the other", readsBefore + 3, world.reads.get())
    }

    @Test
    fun a_scan_inside_a_process_owes_each_shown_cover_one_check() {
        world.providerPath[COVER_URI_B] = COVER_PATH_B
        val process = world.process()
        process.load(COVER_URI_A)
        process.load(COVER_URI_B)
        process.settle()
        assertEquals("a cold lookup reads once per row", 2, world.reads.get())

        process.session.rescan { }
        assertEquals(1, world.scans.get())
        repeat(3) { process.load(COVER_URI_A) }
        process.load(COVER_URI_B)
        process.settle()
        assertEquals("one check per cover, answered from the shelf", 4, world.reads.get())

        repeat(3) { process.load(COVER_URI_A) }
        process.settle()
        assertEquals("not on every lookup", 4, world.reads.get())

        process.session.rescan { }
        process.load(COVER_URI_A)
        process.settle()
        assertEquals("the next scan opens a new epoch", 5, world.reads.get())
    }

    @Test
    fun a_read_in_flight_across_the_change_neither_delivers_nor_shelves_the_old_cover() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        val second = world.process()
        second.whileDecoding = { path ->
            if (path == COVER_PATH_OLD) second.cache.dropTrackArtwork(COVER_URI_A)
        }

        val delivered = second.load(COVER_URI_A)
        second.settle()

        assertTrue("nothing stale reaches the slot: ${delivered.bitmaps()}", delivered.isEmpty())
        assertNull("nothing stale is shelved", second.cache.artwork(second.request(COVER_URI_A)))
    }

    @Test
    fun the_check_is_cancelled_with_the_lane_and_hands_its_claim_back() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        val second = world.process()
        second.load(COVER_URI_A)
        second.lane.runNext()
        val readsBefore = world.reads.get()

        second.artwork.shutdown()
        second.settle()

        assertEquals("a closed library is not asked", readsBefore, world.reads.get())

        // The memo serves the whole process: the next loader (a rotation) checks it.
        val reborn = second.Reader()
        reborn.load(COVER_URI_A)
        reborn.drain()
        assertEquals("the cancelled check is made up for", readsBefore + 1, world.reads.get())
    }

    @Test
    fun a_cover_served_while_the_lane_is_closed_stays_owed_a_check() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        val second = world.process()
        val key = ArtworkPathKey(COVER_URI_A, AndroidArtworkSize.LIST)
        second.memo.recall(key)
        second.cache.putArtwork(
            second.request(COVER_URI_A),
            ArtworkVisual(world.oldCover.asImageBitmap(), ambientColors = null),
        )
        second.artwork.shutdown()

        val delivered = second.load(COVER_URI_A)

        assertEquals("the shelf still answers", listOf(world.oldCover), delivered.bitmaps())
        assertEquals("nobody could check it, so it is owed", COVER_PATH_OLD, second.memo.claimRevalidation(key))
    }

    @Test
    fun a_check_that_fails_leaves_the_cover_on_screen_and_the_process_alive() {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        val second = world.process()
        world.failingReads += COVER_URI_A

        val delivered = second.load(COVER_URI_A)
        second.settle()

        assertEquals(listOf(world.oldCover), delivered.bitmaps())
        assertEquals(0L, second.artwork.coverRevision(COVER_URI_A))
    }
}
