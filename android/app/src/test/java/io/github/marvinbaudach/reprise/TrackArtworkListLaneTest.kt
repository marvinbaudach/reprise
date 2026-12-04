package io.github.marvinbaudach.reprise

import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * Cold start reads every visible cover through the document provider. The
 * native read path takes no library lock (the list and full-size lanes already
 * call it concurrently, and thumbnails are published through unique temporary
 * files), so two list reads may be in flight at once.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class TrackArtworkListLaneTest {
    @Test
    fun two_list_reads_run_at_the_same_time() {
        val bothInside = CountDownLatch(2)
        val overlapped = CopyOnWriteArrayList<Boolean>()
        val answered = CountDownLatch(2)
        val artwork = TrackArtwork(
            resolve = { _, _ ->
                bothInside.countDown()
                overlapped += bothInside.await(SHORT_WAIT_SECONDS, TimeUnit.SECONDS)
                null
            },
            decode = { _ -> null },
            fallback = { _, _, _ ->
                android.graphics.Bitmap.createBitmap(4, 4, android.graphics.Bitmap.Config.ARGB_8888)
            },
            cache = ArtworkCache(),
            onMainThread = { work -> work() },
        )

        try {
            listOf("content://tracks/one", "content://tracks/two").forEach { uri ->
                val gate = ArtworkRequestGate()
                val request = gate.begin(uri, AndroidArtworkSize.LIST)
                artwork.load(request, gate) { answered.countDown() }
            }

            assertTrue(answered.await(LONG_WAIT_SECONDS, TimeUnit.SECONDS))
            assertEquals(listOf(true, true), overlapped.toList())
        } finally {
            artwork.shutdown()
        }
    }

    private companion object {
        const val SHORT_WAIT_SECONDS = 5L
        const val LONG_WAIT_SECONDS = 15L
    }
}
