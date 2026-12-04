package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The memo hands out a verified path without looking at the file. Android may
 * purge the cache directory while the process lives, and a thumbnail can be
 * damaged; either must cost one more read, not a cover that stays a placeholder.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrackArtworkPurgedThumbnailTest {
    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var world: CoverRevalidationWorld

    @Before
    fun setUp() {
        world = CoverRevalidationWorld(folder.root.resolve("cache/reprise/artwork-paths.bin"))
        world.providerPath[COVER_URI_A] = COVER_PATH_OLD
    }

    @Test
    fun a_remembered_path_whose_thumbnail_was_purged_is_resolved_again_once() {
        val process = world.process()
        process.resolveOnce(COVER_URI_A)
        assertEquals(1, world.reads.get())
        world.unreadable += COVER_PATH_OLD

        val delivered = process.load(COVER_URI_A)
        process.lane.runAll()

        assertEquals("the cover is back, not the placeholder", listOf(world.oldCover), delivered.bitmaps())
        assertEquals("one more read wrote the thumbnail again", 2, world.reads.get())
        assertEquals(
            ArtworkPathRecall.Known(COVER_PATH_OLD),
            process.memo.recall(ArtworkPathKey(COVER_URI_A, uniffi.reprise_android_ffi.AndroidArtworkSize.LIST)),
        )
    }

    @Test
    fun a_thumbnail_that_stays_unreadable_costs_one_read_and_ends_on_the_placeholder() {
        world.readsRepairThumbnails = false
        val process = world.process()
        process.resolveOnce(COVER_URI_A)
        world.unreadable += COVER_PATH_OLD

        val delivered = process.load(COVER_URI_A)
        process.lane.runAll()

        assertTrue("the placeholder", delivered.single()?.generated == true)
        assertEquals("one re-read, no loop", 2, world.reads.get())

        // The shelf is emptied, as memory pressure would: the row is asked for again.
        process.cache.onTrimMemory(COMPLETE)
        val again = process.load(COVER_URI_A)
        process.lane.runAll()

        assertTrue(again.single()?.generated == true)
        assertEquals("the broken thumbnail is not read a third time", 2, world.reads.get())
    }

    private companion object {
        /** ComponentCallbacks2.TRIM_MEMORY_COMPLETE */
        const val COMPLETE = 80
    }
}
