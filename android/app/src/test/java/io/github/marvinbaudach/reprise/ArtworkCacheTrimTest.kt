package io.github.marvinbaudach.reprise

import android.app.Application
import android.content.ComponentCallbacks2
import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * The bitmaps are native pixel memory the heap limit never sees, so the cache
 * hands them back when the system asks, in steps. Hiding the UI is not a reason
 * to give up the list: it happens each time the app is left for a moment, the
 * list shelf and its placeholders are the cheap part of the budget, and what
 * the user sees on coming back is exactly what they would have to wait for.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ArtworkCacheTrimTest {
    @Test
    fun hiding_the_ui_keeps_the_list_covers_and_their_placeholders() {
        val cache = filled()

        cache.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN)

        assertNotNull(cache.artwork(request("row", AndroidArtworkSize.LIST)))
        assertNotNull(cache.generated(request("bare", AndroidArtworkSize.LIST)))
        assertNotNull(
            "a row that had settled on a placeholder still has it",
            cache.artwork(request("bareRow", AndroidArtworkSize.LIST)),
        )
        assertNotNull(cache.artwork(request("panel", AndroidArtworkSize.NOW_PLAYING)))
        assertNotNull(cache.artwork(request("detail", AndroidArtworkSize.ARTIST_DETAIL)))
    }

    @Test
    fun hiding_the_ui_gives_back_the_large_now_playing_placeholders() {
        val cache = filled()

        cache.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN)

        assertNull(cache.generated(request("bare", AndroidArtworkSize.NOW_PLAYING)))
        assertNull(
            "a track that had settled on one is simply unresolved again",
            cache.artwork(request("barePanel", AndroidArtworkSize.NOW_PLAYING)),
        )
    }

    @Test
    fun a_foreground_shortage_gives_back_the_list_shelf_and_every_placeholder_but_keeps_the_panels() {
        listOf(TRIM_RUNNING_LOW, TRIM_RUNNING_CRITICAL).forEach { level ->
            val cache = filled()

            cache.onTrimMemory(level)

            assertNull("level $level", cache.artwork(request("row", AndroidArtworkSize.LIST)))
            assertNull(cache.generated(request("bare", AndroidArtworkSize.LIST)))
            assertNull(cache.generated(request("bare", AndroidArtworkSize.NOW_PLAYING)))
            assertNotNull(cache.artwork(request("panel", AndroidArtworkSize.NOW_PLAYING)))
            assertNotNull(cache.artwork(request("detail", AndroidArtworkSize.ARTIST_DETAIL)))
        }
    }

    @Test
    fun a_mild_signal_keeps_everything() {
        val cache = filled()

        cache.onTrimMemory(TRIM_RUNNING_MODERATE)

        assertNotNull(cache.artwork(request("row", AndroidArtworkSize.LIST)))
        assertNotNull(cache.generated(request("bare", AndroidArtworkSize.LIST)))
    }

    @Test
    fun a_background_process_gives_everything_back() {
        val cache = filled()

        cache.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND)

        listOf(
            request("row", AndroidArtworkSize.LIST),
            request("panel", AndroidArtworkSize.NOW_PLAYING),
            request("detail", AndroidArtworkSize.ARTIST_DETAIL),
        ).forEach { assertNull(cache.artwork(it)) }
        assertNull(cache.generated(request("bare", AndroidArtworkSize.NOW_PLAYING)))
    }

    @Test
    fun the_application_hands_its_memory_signals_to_the_cache() {
        val cache = filled()
        val app = ApplicationProvider.getApplicationContext<Application>()
        registerArtworkTrimming(app, cache)

        app.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND)

        assertNull(cache.artwork(request("row", AndroidArtworkSize.LIST)))
    }

    @Test
    fun a_low_memory_call_gives_everything_back() {
        val cache = filled()
        val app = ApplicationProvider.getApplicationContext<Application>()
        registerArtworkTrimming(app, cache)

        @Suppress("DEPRECATION")
        app.onLowMemory()

        assertNull(cache.artwork(request("row", AndroidArtworkSize.LIST)))
        assertNull(cache.artwork(request("panel", AndroidArtworkSize.NOW_PLAYING)))
    }

    private companion object {
        // The platform's TRIM_MEMORY_RUNNING_* constants are deprecated since API 35,
        // but the levels still arrive on the devices this runs on.
        const val TRIM_RUNNING_MODERATE = 5
        const val TRIM_RUNNING_LOW = 10
        const val TRIM_RUNNING_CRITICAL = 15
    }

    private fun filled() = ArtworkCache().apply {
        putArtwork(request("row", AndroidArtworkSize.LIST), visual())
        putArtwork(request("panel", AndroidArtworkSize.NOW_PLAYING), visual())
        putArtwork(request("detail", AndroidArtworkSize.ARTIST_DETAIL), visual())
        putGenerated(request("bare", AndroidArtworkSize.LIST), visual())
        putGenerated(request("bare", AndroidArtworkSize.NOW_PLAYING), visual())
        putGenerated(request("bareRow", AndroidArtworkSize.LIST), visual(), resolved = true)
        putGenerated(request("barePanel", AndroidArtworkSize.NOW_PLAYING), visual(), resolved = true)
    }

    private fun request(name: String, size: AndroidArtworkSize) = ArtworkRequest(
        trackUri = "content://tracks/$name",
        size = size,
        title = name,
        artist = "Artist",
    )

    private fun visual(): ArtworkVisual {
        val bitmap = Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.RED) }
        return ArtworkVisual(bitmap.asImageBitmap(), ambientColors = null)
    }
}
