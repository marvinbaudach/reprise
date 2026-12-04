package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * A generated placeholder costs a few milliseconds to draw again; a real cover
 * costs a document-provider read and a decode. They must not compete for the
 * same shelf, or a screen of cover-less rows pushes the real covers out and the
 * scroll back reloads them.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ArtworkCachePlaceholderShelfTest {
    @Test
    fun placeholders_never_evict_real_list_covers() {
        val cache = ArtworkCache()
        val real = (0 until REAL_LIST_COVERS).map { request("real-$it", AndroidArtworkSize.LIST) }
        real.forEach { cache.putArtwork(it, visual(Color.RED)) }

        repeat(PLACEHOLDER_FLOOD) { index ->
            cache.putGenerated(request("bare-$index", AndroidArtworkSize.LIST), visual(Color.GRAY))
        }

        real.forEach { request ->
            assertNotNull("${request.trackUri} was evicted by a placeholder", cache.artwork(request))
        }
    }

    @Test
    fun placeholders_never_evict_the_now_playing_panels() {
        val cache = ArtworkCache()
        val panels = (0 until 3).map { request("panel-$it", AndroidArtworkSize.NOW_PLAYING) }
        panels.forEach { cache.putArtwork(it, visual(Color.RED)) }

        repeat(PLACEHOLDER_FLOOD) { index ->
            cache.putGenerated(
                request("bare-$index", AndroidArtworkSize.NOW_PLAYING),
                visual(Color.GRAY),
            )
        }

        panels.forEach { request -> assertNotNull(cache.artwork(request)) }
    }

    @Test
    fun placeholders_never_evict_the_artist_detail_cover() {
        val cache = ArtworkCache()
        val detail = request("detail", AndroidArtworkSize.ARTIST_DETAIL)
        val cover = visual(Color.RED)
        cache.putArtwork(detail, cover)

        repeat(PLACEHOLDER_FLOOD) { index ->
            cache.putGenerated(
                request("bare-$index", AndroidArtworkSize.ARTIST_DETAIL),
                visual(Color.GRAY),
            )
        }

        assertSame(cover, cache.artwork(detail))
    }

    @Test
    fun the_list_shelf_holds_several_screens_of_real_covers() {
        val cache = ArtworkCache()
        val covers = (0 until SCROLL_BACK_ROWS).map { request("row-$it", AndroidArtworkSize.LIST) }

        covers.forEach { cache.putArtwork(it, visual(Color.RED)) }

        val retained = covers.count { cache.artwork(it) != null }
        assertTrue("only $retained of $SCROLL_BACK_ROWS rows survived a scroll", retained == covers.size)
    }

    @Test
    fun placeholders_are_still_kept_and_seed_other_sizes() {
        val cache = ArtworkCache()
        val bare = request("bare", AndroidArtworkSize.LIST)
        val placeholder = visual(Color.GRAY)

        cache.putGenerated(bare, placeholder)

        assertSame(placeholder, cache.generated(bare))
        assertSame(
            placeholder,
            cache.seedArtwork(request("bare", AndroidArtworkSize.NOW_PLAYING)),
        )
        assertNull(cache.artwork(request("other", AndroidArtworkSize.LIST)))
    }

    @Test
    fun three_cover_less_now_playing_panels_keep_their_placeholders() {
        val cache = ArtworkCache()
        val panels = (0 until 3).map { request("bare-panel-$it", AndroidArtworkSize.NOW_PLAYING) }
        val drawn = panels.map { panel ->
            visual(Color.GRAY).also { cache.putGenerated(panel, it, resolved = true) }
        }

        panels.forEachIndexed { index, panel ->
            assertSame("panel $index was evicted", drawn[index], cache.generated(panel))
            assertSame("panel $index lost its resolved answer", drawn[index], cache.artwork(panel))
        }
    }

    private fun request(name: String, size: AndroidArtworkSize) = ArtworkRequest(
        trackUri = "content://tracks/$name",
        size = size,
        title = name,
        artist = "Artist",
    )

    private fun visual(colour: Int): ArtworkVisual {
        val bitmap = Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888).apply { eraseColor(colour) }
        return ArtworkVisual(bitmap.asImageBitmap(), ambientColors = null)
    }

    private companion object {
        /** More than the old shared 32-entry shelf, and less than the 128 of the new one. */
        const val REAL_LIST_COVERS = 100

        /** Far more placeholders than any shelf is ever sized for. */
        const val PLACEHOLDER_FLOOD = 300

        /** About ten phone screens of 11 rows. */
        const val SCROLL_BACK_ROWS = 110
    }
}
