package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * NET-7a: "A surface that already shows a real cover keeps it unchanged and is
 * not read again." An `allowFetch` request used to skip the memory cache so a
 * cached *generated* placeholder could still be replaced by a download; that
 * bypass must not also re-read a cover that is already real.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class TrackArtworkRealHitTest {
    private val resolves = AtomicInteger()
    private val decodes = AtomicInteger()
    private val fetches = AtomicInteger()

    @Test
    fun a_real_cover_in_memory_answers_an_allow_fetch_request_without_reading_again() {
        val cover = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.RED) }
        val artwork = artwork(resolvedPath = REAL_PATH, decoded = cover)

        try {
            val first = load(artwork, allowFetch = true)
            assertEquals(1, resolves.get())
            assertEquals(1, decodes.get())

            val second = load(artwork, allowFetch = true)

            assertEquals("the real cover is not resolved again", 1, resolves.get())
            assertEquals("the real cover is not decoded again", 1, decodes.get())
            assertEquals("nothing is downloaded for a track that has its cover", 0, fetches.get())
            assertFalse(requireNotNull(second).generated)
            assertSame(first?.image, second.image)
            assertSame(cover, second.image.asAndroidBitmap())
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun a_cached_generated_cover_still_lets_an_allow_fetch_request_try_again() {
        val artwork = artwork(resolvedPath = null, decoded = null)

        try {
            val first = load(artwork, allowFetch = true)
            assertTrue(requireNotNull(first).generated)
            assertEquals(1, resolves.get())
            assertEquals(1, fetches.get())

            val second = load(artwork, allowFetch = true)

            assertTrue(requireNotNull(second).generated)
            assertEquals("the placeholder must not suppress the retry", 2, resolves.get())
            assertEquals(2, fetches.get())
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun a_list_request_keeps_answering_from_a_real_cover_without_reading() {
        val artwork = artwork(
            resolvedPath = REAL_PATH,
            decoded = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888),
        )

        try {
            assertNotNull(load(artwork, allowFetch = false))
            assertNotNull(load(artwork, allowFetch = false))

            assertEquals(1, resolves.get())
            assertEquals(1, decodes.get())
        } finally {
            artwork.shutdown()
        }
    }

    private fun load(artwork: TrackArtwork, allowFetch: Boolean): ArtworkVisual? {
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            TRACK_URI,
            AndroidArtworkSize.NOW_PLAYING,
            title = "Title",
            artist = "Artist",
            allowFetch = allowFetch,
        )
        var delivered: ArtworkVisual? = null
        artwork.loadVisual(request, gate) { delivered = it }
        return delivered
    }

    private fun artwork(resolvedPath: String?, decoded: Bitmap?) = TrackArtwork(
        resolve = { _, _ ->
            resolves.incrementAndGet()
            resolvedPath
        },
        resolveAlbumCoverFetched = { _, _ ->
            fetches.incrementAndGet()
            null
        },
        decode = { _ ->
            decodes.incrementAndGet()
            decoded
        },
        fallback = { _, _, _ -> Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888) },
        cache = ArtworkCache(),
        dispatcher = Dispatchers.Unconfined,
        fullSizeDispatcher = Dispatchers.Unconfined,
        fetchDispatcher = Dispatchers.Unconfined,
        onMainThread = { work -> work() },
    )

    private companion object {
        const val TRACK_URI = "content://tracks/real-hit"
        const val REAL_PATH = "/covers/real.jpg"
    }
}
