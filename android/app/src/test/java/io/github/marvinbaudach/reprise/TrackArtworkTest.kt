package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import android.util.Log
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import org.junit.Assert.assertNull
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import uniffi.reprise_android_ffi.AndroidArtworkSize
import uniffi.reprise_android_ffi.MusicLibrary
import uniffi.reprise_android_ffi.NoHandle

/** Long enough that a loaded host is not mistaken for a read that never ran. */
private const val WAIT_SECONDS = 5L

/** What a UniFFI handle says when it is asked for something after being closed. */
private const val DESTROYED = "already been destroyed"

/**
 * Why the artwork thread may be stopped without waiting for it.
 *
 * `TrackArtwork.shutdown` discards its queue and returns, and `onDestroy` closes
 * the library handle immediately afterwards — so the read in progress can still
 * be inside `MusicLibrary.trackArtwork` when the handle it is calling through is
 * closed. That is safe, but for a reason no line of this app states: the
 * generated bindings count a handle's in-flight calls and free the Rust object
 * only when the last one is out, and a call that arrives after the close is
 * refused before it reaches native code.
 *
 * Both halves are properties of a file that is generated, gitignored, and
 * rewritten wholesale by a UniFFI upgrade. These tests are what turns them from
 * something read once into something the gate re-reads.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class TrackArtworkTest {
    @Test
    fun aCachedCoverIsDeliveredSynchronouslyWithoutAnEmptyFrame() {
        val cache = ArtworkCache()
        val request = ArtworkRequest(
            "content://tracks/cached",
            AndroidArtworkSize.NOW_PLAYING,
            title = "Cached",
            artist = "Artist",
        )
        val bitmap = Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888)
        val expected = ArtworkVisual(bitmap.asImageBitmap(), ambientColors = null)
        cache.putArtwork(request, expected)
        val artwork = TrackArtwork(resolve = { _, _ -> error("cache miss") }, cache = cache)
        val gate = ArtworkRequestGate()
        val admitted = gate.begin(
            request.trackUri,
            request.size,
            request.title,
            request.artist,
        )
        var delivered: ArtworkVisual? = null

        try {
            artwork.loadVisual(admitted, gate) { delivered = it }
            assertSame(expected, delivered)
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun aTrackWithoutArtworkReceivesAGeneratedCoverInsteadOfTealOrNull() {
        val answered = CountDownLatch(1)
        val generated = Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color.rgb(81, 42, 65))
        }
        val artwork = TrackArtwork(
            resolve = { _, _ -> null },
            fallback = { _, _, _ -> generated },
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            "content://tracks/no-cover",
            AndroidArtworkSize.NOW_PLAYING,
            title = "No Cover",
            artist = "Artist",
        )
        var delivered: ArtworkVisual? = null

        try {
            artwork.loadVisual(request, gate) {
                delivered = it
                answered.countDown()
            }
            assertTrue(answered.await(WAIT_SECONDS, TimeUnit.SECONDS))
            assertNotNull(delivered)
            assertNotEquals(Color.rgb(0, 150, 136), delivered?.image?.asAndroidBitmap()?.getPixel(0, 0))
        } finally {
            artwork.shutdown()
        }
    }

    @Test
    fun ambientColorsComeFromBoundedSamplesOfTheAlreadyDecodedArtwork() {
        val bitmap = Bitmap.createBitmap(12, 12, Bitmap.Config.ARGB_8888)
        for (y in 0 until bitmap.height) {
            for (x in 0 until bitmap.width) {
                bitmap.setPixel(
                    x,
                    y,
                    when (x / 4) {
                        0 -> Color.rgb(240, 24, 32)
                        1 -> Color.rgb(16, 220, 80)
                        else -> Color.rgb(32, 72, 232)
                    },
                )
            }
        }

        val fields = extractAmbientArtworkColors(bitmap)

        assertEquals(
            setOf(Color.rgb(240, 24, 32), Color.rgb(16, 220, 80), Color.rgb(32, 72, 232)),
            fields.asList().toSet(),
        )
    }

    /**
     * A full-size sheet request is useful now; queued row work belongs to the
     * list the sheet just covered. It therefore gets a separate serial lane,
     * which the list lane's two threads never occupy.
     */
    @Test
    fun nowPlayingArtworkUsesItsOwnLaneInsteadOfWaitingBehindListWork() {
        val listWorker = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        val fullSizeWorker = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        val listStarted = CountDownLatch(1)
        val releaseList = CountDownLatch(1)
        val fullSizeAnswered = CountDownLatch(1)
        val artwork = TrackArtwork(
            resolve = { _, size ->
                if (size == AndroidArtworkSize.LIST) {
                    listStarted.countDown()
                    releaseList.await(WAIT_SECONDS, TimeUnit.SECONDS)
                }
                null
            },
            decode = { _ -> null },
            dispatcher = listWorker,
            fullSizeDispatcher = fullSizeWorker,
            onMainThread = { work -> work() },
        )
        val listGate = ArtworkRequestGate()
        val listRequest = listGate.begin("content://tracks/list", AndroidArtworkSize.LIST)
        val fullSizeGate = ArtworkRequestGate()
        val fullSizeRequest =
            fullSizeGate.begin("content://tracks/now-playing", AndroidArtworkSize.NOW_PLAYING)

        try {
            artwork.load(listRequest, listGate) {}
            assertTrue("the list request must occupy its lane", listStarted.await(1, TimeUnit.SECONDS))

            artwork.load(fullSizeRequest, fullSizeGate) { fullSizeAnswered.countDown() }

            assertTrue(
                "the full-size request must not wait for queued or running list artwork",
                fullSizeAnswered.await(1, TimeUnit.SECONDS),
            )
        } finally {
            releaseList.countDown()
            artwork.shutdown()
            listWorker.close()
            fullSizeWorker.close()
        }
    }

    /**
     * Teardown stops *both* lanes.
     *
     * One line of code and nothing pinning it: the full-size lane was added
     * after the list lane, and the next such change is the one that forgets it.
     * A lane that survives `shutdown` is a thread that keeps starting reads
     * while `onDestroy` closes the handle underneath them — which is safe by
     * `MusicLibrary`'s call counter, but pointless work in the moments the app
     * has left, and it is not what this method claims to do.
     */
    @Test
    fun shutdownStopsTheFullSizeLaneAndNotOnlyTheListLane() {
        val listWorker = QueuedDispatcher()
        val fullSizeWorker = QueuedDispatcher()
        val reads = AtomicInteger()
        val artwork = TrackArtwork(
            resolve = { _, _ -> reads.incrementAndGet(); null },
            decode = { _ -> null },
            dispatcher = listWorker,
            fullSizeDispatcher = fullSizeWorker,
            onMainThread = { work -> work() },
        )
        val listGate = ArtworkRequestGate()
        val listRequest = listGate.begin("content://tracks/list", AndroidArtworkSize.LIST)
        val fullSizeGate = ArtworkRequestGate()
        val fullSizeRequest =
            fullSizeGate.begin("content://tracks/now-playing", AndroidArtworkSize.NOW_PLAYING)

        artwork.load(listRequest, listGate) {}
        artwork.load(fullSizeRequest, fullSizeGate) {}

        ShadowLog.clear()
        artwork.shutdown()
        artwork.loadVisual(listRequest, listGate) {}
        artwork.prefetch(fullSizeRequest)
        listWorker.runAll()
        fullSizeWorker.runAll()

        assertEquals(0, reads.get())
        val refusals = ShadowLog.getLogsForTag("RepriseArtwork")
        assertEquals(2, refusals.size)
        assertTrue(refusals.all { item -> item.type == Log.DEBUG })
        assertEquals(
            setOf(
                "Not loading artwork for content://tracks/list: the library is closing",
                "Not prefetching artwork for content://tracks/now-playing: the library is closing",
            ),
            refusals.map { item -> item.msg }.toSet(),
        )
        assertTrue(refusals.all { item -> item.throwable is RejectedExecutionException })
    }

    /**
     * A read that arrives too late is refused, and the refusal stays on the
     * artwork thread.
     *
     * This is the half that is ours. Android ends the process for an exception
     * that escapes any thread, so without the catch in `load` a cover request
     * that lost the race with teardown would not be a lost cover, it would be
     * the crash the refusal exists to prevent. The slot is still answered with
     * the generated cover, so a teardown race cannot reintroduce an empty frame.
     */
    @Test
    fun aReadThatFindsTheLibraryClosedIsAnsweredRatherThanEndingTheProcess() {
        val escaped = LinkedBlockingQueue<Throwable>()
        val worker = Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, "artwork-under-test").apply {
                setUncaughtExceptionHandler { _, error -> escaped.put(error) }
            }
        }.asCoroutineDispatcher()
        val answered = CountDownLatch(1)
        var delivered: ImageBitmap? = null
        val artwork = TrackArtwork(
            resolve = { _, _ -> throw IllegalStateException("MusicLibrary object has $DESTROYED") },
            decode = { _ -> null },
            fallback = { _, _, _ ->
                Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888)
            },
            cache = ArtworkCache(),
            dispatcher = worker,
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin("content://tracks/830", AndroidArtworkSize.LIST)

        try {
            artwork.load(request, gate) { image ->
                delivered = image
                answered.countDown()
            }

            val reachedTheSlot = answered.await(WAIT_SECONDS, TimeUnit.SECONDS)
            assertNull(
                "nothing may escape the artwork thread: Android ends the process for it",
                escaped.poll(),
            )
            assertTrue("the slot has to be answered even when the read failed", reachedTheSlot)
            assertNotNull("a refused cover read must fall back without an empty frame", delivered)
        } finally {
            artwork.shutdown()
            worker.close()
        }
    }

    /**
     * A closed handle refuses the call instead of passing it to native code.
     *
     * This is the half that belongs to UniFFI, and the fake-object constructor
     * is the only way to ask it without a loaded `.so`: it pins that the refusal
     * happens in the call counter, before anything dereferences a handle. What
     * it cannot show is the other half — that a call already in flight defers
     * the free until it returns — because a fake object has nothing to free.
     * That half is read from the counter itself, which this test would also see
     * disappear.
     */
    @Test
    fun aCallMadeAfterTheHandleIsClosedIsRefusedRatherThanPassedToNativeCode() {
        val library = MusicLibrary(NoHandle)
        library.close()

        val refused = assertThrows(IllegalStateException::class.java) {
            library.trackArtwork("content://tracks/830", AndroidArtworkSize.LIST)
        }

        assertTrue(
            "expected the call counter's refusal, got: ${refused.message}",
            refused.message.orEmpty().contains(DESTROYED),
        )
    }

    /** Lists never fetch (decision 9): a list request never sets `allowFetch`. */
    @Test
    fun aListRowNeverFetchesACover() {
        val fetchCalls = AtomicInteger()
        val answered = CountDownLatch(1)
        val artwork = TrackArtwork(
            resolve = { _, _ -> null },
            resolveAlbumCoverFetched = { _, _ -> fetchCalls.incrementAndGet(); null },
            decode = { _ -> null },
            fallback = { _, _, _ -> Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888) },
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin("content://tracks/list-row", AndroidArtworkSize.LIST)

        try {
            artwork.load(request, gate) { answered.countDown() }
            assertTrue(answered.await(WAIT_SECONDS, TimeUnit.SECONDS))
        } finally {
            artwork.shutdown()
        }

        assertEquals(0, fetchCalls.get())
    }

    @Test
    fun theNowPlayingRungFetchesWhenLocalArtIsMissing() {
        val fetchedCover = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color.rgb(10, 20, 30))
        }
        val answered = CountDownLatch(1)
        var delivered: ArtworkVisual? = null
        val artwork = TrackArtwork(
            resolve = { _, _ -> null },
            resolveAlbumCoverFetched = { _, _ -> "content://covers/fetched" },
            decode = { path -> if (path == "content://covers/fetched") fetchedCover else null },
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            "content://tracks/now-playing-fetch",
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        try {
            artwork.loadVisual(request, gate) { visual ->
                delivered = visual
                answered.countDown()
            }
            assertTrue(answered.await(WAIT_SECONDS, TimeUnit.SECONDS))
        } finally {
            artwork.shutdown()
        }

        assertSame(fetchedCover, delivered?.image?.asAndroidBitmap())
    }

    @Test
    fun theNowPlayingRungDoesNotFetchWhenLocalArtExists() {
        val localCover = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888)
        val fetchCalls = AtomicInteger()
        val answered = CountDownLatch(1)
        var delivered: ArtworkVisual? = null
        val artwork = TrackArtwork(
            resolve = { _, _ -> "content://covers/local" },
            resolveAlbumCoverFetched = { _, _ -> fetchCalls.incrementAndGet(); null },
            decode = { path -> if (path == "content://covers/local") localCover else null },
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            "content://tracks/now-playing-local",
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        try {
            artwork.loadVisual(request, gate) { visual ->
                delivered = visual
                answered.countDown()
            }
            assertTrue(answered.await(WAIT_SECONDS, TimeUnit.SECONDS))
        } finally {
            artwork.shutdown()
        }

        assertEquals(0, fetchCalls.get())
        assertSame(localCover, delivered?.image?.asAndroidBitmap())
    }

    /**
     * A miss on the first on-demand fetch must not be cached as final: the
     * real `ArtworkCache` remembered the generated placeholder as `resolved`
     * for this `(trackUri, size, kind)`, and without the cache-bypass fix a
     * second call for the same request would never re-invoke
     * `resolveAlbumCoverFetched` at all — it would return the cached
     * placeholder straight from `cache.artwork(request)`.
     */
    @Test
    fun aFailedFetchDoesNotPermanentlyBlockARetryOnTheNextRequest() {
        val fetchedCover = Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color.rgb(5, 15, 25))
        }
        val fetchCalls = AtomicInteger()
        var fetchSucceeds = false
        val artwork = TrackArtwork(
            resolve = { _, _ -> null },
            resolveAlbumCoverFetched = { _, _ ->
                fetchCalls.incrementAndGet()
                if (fetchSucceeds) "content://covers/retried" else null
            },
            decode = { path -> if (path == "content://covers/retried") fetchedCover else null },
            fallback = { _, _, _ -> Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888) },
            cache = ArtworkCache(),
            onMainThread = { work -> work() },
        )
        val gate = ArtworkRequestGate()
        val request = gate.begin(
            "content://tracks/retry-fetch",
            AndroidArtworkSize.NOW_PLAYING,
            allowFetch = true,
        )

        val firstAnswered = CountDownLatch(1)
        artwork.loadVisual(request, gate) { firstAnswered.countDown() }
        assertTrue(firstAnswered.await(WAIT_SECONDS, TimeUnit.SECONDS))
        assertEquals(1, fetchCalls.get())

        fetchSucceeds = true
        val secondAnswered = CountDownLatch(1)
        var secondDelivered: ArtworkVisual? = null
        try {
            artwork.loadVisual(request, gate) { visual ->
                secondDelivered = visual
                secondAnswered.countDown()
            }
            assertTrue(secondAnswered.await(WAIT_SECONDS, TimeUnit.SECONDS))
        } finally {
            artwork.shutdown()
        }

        assertEquals(2, fetchCalls.get())
        assertSame(fetchedCover, secondDelivered?.image?.asAndroidBitmap())
    }

    /**
     * The risk named in the mother plan: `LibrarySession.artworkFor` memoises
     * resolved paths, so a fetch that does not drop that memo would leave the
     * placeholder on screen until the app restarts. Exercises the real
     * `LibrarySession`, not just `TrackArtwork` — the memo this guards lives
     * one layer up.
     */
    @Test
    fun aFetchedCoverReplacesThePlaceholderWithoutARestart() {
        var localArt: String? = null
        var fetchedArt: String? = null
        val session = LibrarySession(fakeLibrarySessionPort(
            artworkFor = { _, _ -> localArt },
            artworkFetched = { _, _ -> fetchedArt },
        ))
        val trackUri = "content://tracks/restart"

        assertNull(session.artworkFor(trackUri, AndroidArtworkSize.NOW_PLAYING))

        fetchedArt = "content://covers/fetched"
        assertEquals(
            "content://covers/fetched",
            session.artworkFetched(trackUri, AndroidArtworkSize.NOW_PLAYING),
        )

        // As if the fetch that just landed also updated what local resolution
        // finds — the only way `artworkFor` can see it without a restart is if
        // `artworkFetched` dropped the earlier memoised miss.
        localArt = "content://covers/fetched"
        assertEquals(
            "content://covers/fetched",
            session.artworkFor(trackUri, AndroidArtworkSize.NOW_PLAYING),
        )
    }
}

private class QueuedDispatcher : CoroutineDispatcher() {
    private val work = ArrayDeque<Runnable>()

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        work.addLast(block)
    }

    fun runAll() {
        while (work.isNotEmpty()) work.removeFirst().run()
    }
}

/**
 * A [LibrarySessionPort] double answering nothing by default — every list
 * and search call is an empty window. Shared with `AlbumCoverFetchTest`,
 * which proves the same fetch path never runs from a list request.
 */
internal fun fakeLibrarySessionPort(
    artworkFor: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    artworkFetched: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    artistPortraitFetched: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    artistPortraitCredit: (String) -> uniffi.reprise_android_ffi.AndroidPortraitCredit? = { null },
): LibrarySessionPort = object : LibrarySessionPort {
    override fun rememberedTreeUri(): String? = null
    override fun rememberTreeUri(treeUri: String) = Unit
    override fun persistTreePermission(treeUri: String) = Unit
    override fun isTreeReadable(treeUri: String): Boolean = false
    override fun configureTree(treeUri: String, previousTreeReadable: Boolean) = Unit
    override fun scan(report: (LibraryScreenState.Scanning) -> Unit) = Unit
    override fun searchTracks(text: String, window: LibraryWindowRange) = LibraryWindow.empty<LibraryTrack>()
    override fun searchAlbums(text: String, window: LibraryWindowRange) = LibraryWindow.empty<LibraryAlbum>()
    override fun listArtists(window: LibraryWindowRange) = LibraryWindow.empty<LibraryArtist>()
    override fun searchArtists(text: String, window: LibraryWindowRange) = LibraryWindow.empty<LibraryArtist>()
    override fun listArtistAlbums(artist: String, window: LibraryWindowRange) =
        LibraryWindow.empty<LibraryAlbum>()
    override fun listArtistUntaggedTracks(artist: String, window: LibraryWindowRange) =
        LibraryWindow.empty<LibraryTrack>()
    override fun listArtistTracks(artist: String, window: LibraryWindowRange) =
        LibraryWindow.empty<LibraryTrack>()
    override fun listAlbumTracks(album: String, albumArtist: String, window: LibraryWindowRange) =
        LibraryWindow.empty<LibraryTrack>()
    override fun albumTrackIds(album: String, albumArtist: String): List<Long> = emptyList()
    override fun artistTrackIds(artist: String): List<Long> = emptyList()
    override fun trackById(trackId: Long): LibraryTrack? = null
    override fun artworkFor(trackUri: String, size: AndroidArtworkSize): String? =
        artworkFor(trackUri, size)
    override fun artworkFetched(trackUri: String, size: AndroidArtworkSize): String? =
        artworkFetched(trackUri, size)
    override fun artistPortraitCached(name: String, size: AndroidArtworkSize): String? = null
    override fun artistPortraitFetched(name: String, size: AndroidArtworkSize): String? =
        artistPortraitFetched(name, size)
    override fun artistPortraitCredit(name: String) = artistPortraitCredit(name)
    override fun artistsMissingPortraits(limit: UInt): List<String> = emptyList()
    override fun setFavourite(trackId: Long, favourite: Boolean) = Unit
}
