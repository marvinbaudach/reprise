package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * A download can take its full timeout. Nothing local may queue behind it: the
 * current track's cover is a file read, the neighbour's missing cover is a wait
 * on the network, and the two share no lane.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class TrackArtworkFetchLaneTest {
    private val events = mutableListOf<String>()
    private val local = ManualLane()
    private val fullSize = ManualLane()
    private val fetch = ManualLane()
    private val cover = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply {
        eraseColor(Color.RED)
    }

    @Test
    fun a_blocked_download_does_not_delay_another_requests_local_cover() {
        val artwork = artwork()
        val neighbour = ArtworkRequestGate()
        val current = ArtworkRequestGate()
        val neighbourRequest = neighbour.begin(
            NEIGHBOUR_URI,
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )
        val currentRequest = current.begin(
            CURRENT_URI,
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        try {
            artwork.loadVisual(neighbourRequest, neighbour) { events += "deliver neighbour" }
            artwork.loadVisual(currentRequest, current) { events += "deliver current" }
            fullSize.runAll()

            assertEquals(
                "the current cover is delivered while the download has not even started",
                listOf("resolve neighbour", "resolve current", "deliver current"),
                events,
            )

            fetch.runAll()

            assertEquals("fetch neighbour", events[3])
            assertEquals("deliver neighbour", events[4])
            assertEquals(5, events.size)
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun a_download_found_on_the_fetch_lane_is_delivered_once_as_the_real_cover() {
        val artwork = artwork(fetchedPath = FETCHED_PATH)
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            NEIGHBOUR_URI,
            AndroidArtworkSize.ARTIST_DETAIL,
            allowFetch = true,
        )
        val delivered = mutableListOf<ArtworkVisual?>()

        try {
            artwork.loadVisual(request, gate) { delivered += it }
            fullSize.runAll()
            fetch.runAll()

            assertEquals(1, delivered.size)
            assertSame(cover, delivered.single()?.image?.asAndroidBitmap())
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun a_request_the_slot_gave_up_before_the_download_never_starts_it() {
        val artwork = artwork()
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            NEIGHBOUR_URI,
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        try {
            artwork.loadVisual(request, gate) { events += "deliver" }
            fullSize.runAll()
            gate.invalidate(request)
            fetch.runAll()

            assertTrue("no download for a slot that moved on: $events", "fetch neighbour" !in events)
            assertTrue("nothing delivered to a slot that moved on: $events", "deliver" !in events)
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun shutdownStopsTheFetchLaneToo() {
        val artwork = artwork()
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            NEIGHBOUR_URI,
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        artwork.loadVisual(request, gate) { events += "deliver" }
        fullSize.runAll()
        artwork.shutdown()
        fetch.runAll()

        assertTrue("a closed library starts no download: $events", "fetch neighbour" !in events)
    }

    @Test
    fun a_list_row_never_reaches_the_fetch_lane() {
        val artwork = artwork()
        val gate = ArtworkRequestGate()
        val request = gate.begin(NEIGHBOUR_URI, AndroidArtworkSize.LIST)

        try {
            artwork.loadVisual(request, gate) { events += "deliver" }
            local.runAll()

            assertEquals(listOf("resolve neighbour", "deliver"), events)
            assertEquals(0, fetch.size)
        } finally {
            artwork.shutdown()
        }
    }

    private fun artwork(fetchedPath: String? = null) = TrackArtwork(
        resolve = { uri, _ ->
            events += if (uri == CURRENT_URI) "resolve current" else "resolve neighbour"
            if (uri == CURRENT_URI) LOCAL_PATH else null
        },
        resolveAlbumCoverFetched = { uri, _ ->
            events += if (uri == CURRENT_URI) "fetch current" else "fetch neighbour"
            fetchedPath
        },
        decode = { path -> if (path == LOCAL_PATH || path == FETCHED_PATH) cover else null },
        fallback = { _, _, _ -> Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888) },
        cache = ArtworkCache(),
        dispatcher = local,
        fullSizeDispatcher = fullSize,
        fetchDispatcher = fetch,
        onMainThread = { work -> work() },
    )

    private class ManualLane : CoroutineDispatcher() {
        private val work = ArrayDeque<Runnable>()

        val size: Int get() = work.size

        override fun dispatch(context: CoroutineContext, block: Runnable) {
            work.addLast(block)
        }

        fun runAll() {
            while (work.isNotEmpty()) work.removeFirst().run()
        }
    }

    private companion object {
        const val CURRENT_URI = "content://tracks/current"
        const val NEIGHBOUR_URI = "content://tracks/neighbour"
        const val LOCAL_PATH = "/covers/current.jpg"
        const val FETCHED_PATH = "/covers/fetched.jpg"
    }
}
