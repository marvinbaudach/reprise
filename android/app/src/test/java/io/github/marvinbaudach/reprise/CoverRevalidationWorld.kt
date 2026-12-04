package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import java.io.File
import java.util.Collections
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Delay
import kotlinx.coroutines.InternalCoroutinesApi
import uniffi.reprise_android_ffi.AndroidArtworkSize

internal const val COVER_URI_A = "content://tracks/a"
internal const val COVER_URI_B = "content://tracks/b"
internal const val COVER_PATH_OLD = "/cache/reprise/covers/old-168.png"
internal const val COVER_PATH_NEW = "/cache/reprise/covers/new-168.png"
internal const val COVER_PATH_B = "/cache/reprise/covers/b-168.png"

/**
 * One device for the cover revalidation tests: the document provider is the
 * [providerPath] map (what a tag read would find *now*), the thumbnails on disk
 * are [existing], and every [process] is a fresh memo, session, cover cache and
 * loader over the same memo file, the way a restart is.
 */
internal class CoverRevalidationWorld(private val memoFile: File) {
    val existing = mutableSetOf<String>()
    val providerPath = mutableMapOf<String, String?>()
    val failingReads = mutableSetOf<String>()

    /** Thumbnails that exist but cannot be decoded: purged underneath us, or damaged. */
    val unreadable = mutableSetOf<String>()

    /** Whether a provider read writes a thumbnail again, as the core does when it is gone. */
    var readsRepairThumbnails = true
    val reads = AtomicInteger()
    val scans = AtomicInteger()

    /** Everything that happened, in order: provider reads and deliveries. */
    val events: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /**
     * What the next provider reads of a track answer, taken in order before
     * [providerPath] is consulted again: a transient failure is a read that
     * answers null, another track's path, or throws.
     */
    val providerScript = mutableMapOf<String, ArrayDeque<() -> String?>>()

    /** Runs inside every provider read, to see how reads overlap. */
    var whileReading: (String) -> Unit = {}

    val oldCover: Bitmap = bitmap(Color.RED)
    val newCover: Bitmap = bitmap(Color.BLUE)
    val coverOfB: Bitmap = bitmap(Color.GREEN)
    private val decodes = mapOf(
        COVER_PATH_OLD to oldCover,
        COVER_PATH_NEW to newCover,
        COVER_PATH_B to coverOfB,
    )

    /**
     * A new process. The re-checks run on their own hand-driven lane unless
     * [checkDispatcher] is given, for a test that needs the real one.
     */
    fun process(checkDispatcher: CoroutineDispatcher? = null): Process = Process(checkDispatcher)

    inner class Process(private val checkDispatcher: CoroutineDispatcher? = null) {
        val memo = ArtworkPathMemo(
            file = memoFile,
            schedule = { /* tests flush explicitly */ },
            thumbnailExists = { path -> path in existing },
            warn = { _, _ -> },
        )
        val cache = ArtworkCache()

        /** Runs inside the decode of every thumbnail, to put work in flight. */
        var whileDecoding: (String) -> Unit = {}

        val session = LibrarySession(object : LibrarySessionPort by fakeLibrarySessionPort(
            artworkFor = { uri, _ ->
                events += "read $uri"
                reads.incrementAndGet()
                whileReading(uri)
                check(uri !in failingReads) { "the provider is closed" }
                val script = providerScript[uri]
                val answer = if (script.isNullOrEmpty()) providerPath[uri] else script.removeFirst()()
                answer?.also {
                    existing += it
                    if (readsRepairThumbnails) unreadable -= it
                }
            },
        ) {
            override fun artworkMemo() = memo

            override fun rememberedTreeUri() = "content://tree"

            override fun isTreeReadable(treeUri: String) = true

            override fun scan(report: (LibraryScreenState.Scanning) -> Unit) {
                scans.incrementAndGet()
            }
        })

        /** One loader over this process's memo, cache and session, with lanes of its own. */
        inner class Reader(checkOn: CoroutineDispatcher? = checkDispatcher) {
            val lane = ManualCoverLane()
            val checkLane = ManualCoverLane()

            val artwork = TrackArtwork(
                resolve = session::artworkFor,
                decode = { path ->
                    whileDecoding(path)
                    decodes[path].takeUnless { path in unreadable }
                },
                fallback = { _, _, _ -> bitmap(Color.MAGENTA) },
                cache = cache,
                artworkMemo = { memo },
                dispatcher = lane,
                fullSizeDispatcher = lane,
                fetchDispatcher = lane,
                checkDispatcher = checkOn ?: checkLane,
                onMainThread = { work -> work() },
            )

            /** One surface asking for [uri] once, the way a row does. */
            fun load(
                uri: String,
                size: AndroidArtworkSize = AndroidArtworkSize.LIST,
            ): MutableList<ArtworkVisual?> {
                val gate = ArtworkRequestGate()
                val admitted = gate.begin(uri, size, "Title", "Artist")
                val delivered = mutableListOf<ArtworkVisual?>()
                artwork.loadVisual(admitted, gate) { visual ->
                    events += "deliver $uri"
                    delivered += visual
                }
                return delivered
            }

            /** Runs both lanes until nothing is ready; a wait stays a wait. */
            fun drain() {
                do {
                    lane.runAll()
                    checkLane.runAll()
                } while (lane.pending > 0 || checkLane.pending > 0)
            }

            /** Drains, and lets time pass for every wait, until nothing is left to do. */
            fun settle() {
                repeat(SETTLE_BOUND) {
                    drain()
                    val next = listOfNotNull(lane.nextTimerIn(), checkLane.nextTimerIn()).minOrNull()
                        ?: return
                    lane.advanceTimeBy(next)
                    checkLane.advanceTimeBy(next)
                }
                error("the lanes did not settle")
            }
        }

        private val first = Reader()
        val lane get() = first.lane
        val checkLane get() = first.checkLane
        val artwork get() = first.artwork

        fun request(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) =
            ArtworkRequest(uri, size, "Title", "Artist")

        fun load(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) =
            first.load(uri, size)

        fun drain() = first.drain()

        fun settle() = first.settle()

        /** The ordinary cold read, as the process that remembered the path did it. */
        fun resolveOnce(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) {
            session.artworkFor(uri, size)
        }
    }

    private companion object {
        const val SETTLE_BOUND = 10_000
    }
}

internal fun List<ArtworkVisual?>.bitmaps(): List<Bitmap?> = map { it?.image?.asAndroidBitmap() }

internal fun bitmap(colour: Int): Bitmap =
    Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply { eraseColor(colour) }

/**
 * A lane that runs only when told to, so the order of the work is visible, and
 * that owns its own clock: a `delay` resumes when a test advances the virtual
 * time ([advanceTimeBy]), never on a timer thread, so a test neither
 * sleeps nor races the load of the machine. Queue and timers are guarded by one
 * lock; the lane may be dispatched to from any thread.
 */
@OptIn(InternalCoroutinesApi::class)
internal class ManualCoverLane : CoroutineDispatcher(), Delay {
    private class Timer(val due: Long, val continuation: CancellableContinuation<Unit>)

    private val lock = Any()
    private val work = ArrayDeque<Runnable>()
    private val timers = mutableListOf<Timer>()
    private var now = 0L

    private val delaysAsked = mutableListOf<Long>()

    /** The delays that were asked for, in order, in milliseconds. */
    val requestedDelays: List<Long>
        get() = synchronized(lock) { delaysAsked.toList() }

    /** Work that is ready to run now, not counting what waits for time to pass. */
    val pending: Int
        get() = synchronized(lock) { work.size }

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        synchronized(lock) { work.addLast(block) }
    }

    override fun scheduleResumeAfterDelay(
        timeMillis: Long,
        continuation: CancellableContinuation<Unit>,
    ) {
        val timer = synchronized(lock) {
            delaysAsked += timeMillis
            Timer(now + timeMillis, continuation).also { timers += it }
        }
        continuation.invokeOnCancellation { synchronized(lock) { timers -= timer } }
    }

    fun runNext() {
        synchronized(lock) { work.removeFirstOrNull() }?.run()
    }

    fun runAll() {
        while (true) (synchronized(lock) { work.removeFirstOrNull() } ?: return).run()
    }

    /** Runs what is ready, lets [ms] of virtual time pass, and runs what that made ready. */
    fun advanceTimeBy(ms: Long) {
        val target = synchronized(lock) { now + ms }
        runAll()
        while (true) {
            val due = synchronized(lock) {
                timers.filter { it.due <= target }.minByOrNull { it.due }?.also {
                    timers -= it
                    now = maxOf(now, it.due)
                }
            } ?: break
            due.continuation.resume(Unit)
            runAll()
        }
        synchronized(lock) { now = target }
    }

    /** How long until the next wait is over, or null when nothing waits. */
    fun nextTimerIn(): Long? = synchronized(lock) { timers.minOfOrNull { it.due - now }?.coerceAtLeast(0L) }
}
