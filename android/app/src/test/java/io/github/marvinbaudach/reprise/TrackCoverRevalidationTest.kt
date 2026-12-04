package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import org.junit.Assert.assertEquals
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
 * The surface half of serve-then-revalidate: a row that showed a remembered
 * cover swaps to the right one when the check finds the cover changed, and a
 * row that was recycled meanwhile is not touched by it.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrackCoverRevalidationTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var world: CoverRevalidationWorld

    @Before
    fun setUp() {
        world = CoverRevalidationWorld(folder.root.resolve("cache/reprise/artwork-paths.bin"))
        world.providerPath[COVER_URI_A] = COVER_PATH_OLD
        world.providerPath[COVER_URI_B] = COVER_PATH_B
    }

    @Test
    fun a_row_showing_the_old_cover_swaps_to_the_new_one() {
        val process = restartedWithChangedCover(COVER_PATH_NEW)
        var shown: ArtworkVisual? = null

        try {
            compose.setContent {
                CompositionLocalProvider(LocalTrackArtwork provides process.artwork) {
                    shown = rememberTrackArtworkVisual(COVER_URI_A, AndroidArtworkSize.LIST)
                }
            }
            process.lane.runNext()
            compose.waitForIdle()
            assertSame("the remembered cover first", world.oldCover, shown?.image?.asAndroidBitmap())

            process.settle()
            compose.waitForIdle()
            process.settle()
            compose.waitForIdle()

            assertSame("then the real one", world.newCover, shown?.image?.asAndroidBitmap())
            assertEquals(false, shown?.generated)
        } finally {
            process.artwork.shutdown()
        }
    }

    @Test
    fun a_row_whose_cover_was_removed_ends_on_the_placeholder() {
        val process = restartedWithChangedCover(null)
        var shown: ArtworkVisual? = null

        try {
            compose.setContent {
                CompositionLocalProvider(LocalTrackArtwork provides process.artwork) {
                    shown = rememberTrackArtworkVisual(COVER_URI_A, AndroidArtworkSize.LIST)
                }
            }
            process.lane.runNext()
            compose.waitForIdle()
            assertSame(world.oldCover, shown?.image?.asAndroidBitmap())

            process.settle()
            compose.waitForIdle()
            process.settle()
            compose.waitForIdle()

            assertTrue("the old cover must not survive its removal", shown?.generated == true)
        } finally {
            process.artwork.shutdown()
        }
    }

    @Test
    fun a_row_whose_reread_fails_keeps_the_cover_it_shows_instead_of_a_placeholder() {
        val process = restartedWithChangedCover(COVER_PATH_NEW)
        // Two reads confirm the change; the surface's own read after it fails.
        world.providerScript[COVER_URI_A] = ArrayDeque(
            listOf({ COVER_PATH_NEW }, { COVER_PATH_NEW }, { error("the provider is closed") }),
        )
        var shown: ArtworkVisual? = null

        try {
            compose.setContent {
                CompositionLocalProvider(LocalTrackArtwork provides process.artwork) {
                    shown = rememberTrackArtworkVisual(COVER_URI_A, AndroidArtworkSize.LIST)
                }
            }
            process.lane.runNext()
            compose.waitForIdle()
            process.settle()
            compose.waitForIdle()
            assertEquals("the change was found", 1L, process.artwork.coverRevision(COVER_URI_A))
            process.settle()
            compose.waitForIdle()

            assertSame("the real cover stays", world.oldCover, shown?.image?.asAndroidBitmap())
            assertEquals(false, shown?.generated)
        } finally {
            process.artwork.shutdown()
        }
    }

    @Test
    fun a_recycled_row_is_not_given_the_cover_of_the_track_it_showed() {
        val process = restartedWithChangedCover(COVER_PATH_NEW)
        var shown: ArtworkVisual? = null
        var uri by mutableStateOf(COVER_URI_A)

        try {
            compose.setContent {
                CompositionLocalProvider(LocalTrackArtwork provides process.artwork) {
                    shown = rememberTrackArtworkVisual(uri, AndroidArtworkSize.LIST)
                }
            }
            process.lane.runNext()
            compose.waitForIdle()
            assertSame(world.oldCover, shown?.image?.asAndroidBitmap())

            // The row scrolls on to another track before the check has answered.
            uri = COVER_URI_B
            compose.waitForIdle()
            // The check queued ahead of the new row's request and waits for it.
            process.settle()
            compose.waitForIdle()
            process.settle()
            compose.waitForIdle()

            assertSame(
                "the row shows what belongs to its own track",
                world.coverOfB,
                shown?.image?.asAndroidBitmap(),
            )
            assertEquals("the first track still learned that it changed", 1L, process.artwork.coverRevision(COVER_URI_A))
            assertEquals(0L, process.artwork.coverRevision(COVER_URI_B))
        } finally {
            process.artwork.shutdown()
        }
    }

    private fun restartedWithChangedCover(now: String?): CoverRevalidationWorld.Process {
        val first = world.process()
        first.resolveOnce(COVER_URI_A)
        first.memo.flush()
        world.providerPath[COVER_URI_A] = now
        return world.process()
    }
}
