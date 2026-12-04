package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineDispatcher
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
    val events = mutableListOf<String>()

    val oldCover: Bitmap = bitmap(Color.RED)
    val newCover: Bitmap = bitmap(Color.BLUE)
    val coverOfB: Bitmap = bitmap(Color.GREEN)
    private val decodes = mapOf(
        COVER_PATH_OLD to oldCover,
        COVER_PATH_NEW to newCover,
        COVER_PATH_B to coverOfB,
    )

    fun process(): Process = Process()

    inner class Process {
        val lane = ManualCoverLane()
        val cache = ArtworkCache()
        val memo = ArtworkPathMemo(
            file = memoFile,
            schedule = { /* tests flush explicitly */ },
            thumbnailExists = { path -> path in existing },
            warn = { _, _ -> },
        )

        /** Runs inside the decode of every thumbnail, to put work in flight. */
        var whileDecoding: (String) -> Unit = {}

        val session = LibrarySession(object : LibrarySessionPort by fakeLibrarySessionPort(
            artworkFor = { uri, _ ->
                events += "read $uri"
                reads.incrementAndGet()
                check(uri !in failingReads) { "the provider is closed" }
                providerPath[uri]?.also {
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
            onMainThread = { work -> work() },
        )

        fun request(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) =
            ArtworkRequest(uri, size, "Title", "Artist")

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

        /** The ordinary cold read, as the process that remembered the path did it. */
        fun resolveOnce(uri: String, size: AndroidArtworkSize = AndroidArtworkSize.LIST) {
            session.artworkFor(uri, size)
        }
    }
}

internal fun List<ArtworkVisual?>.bitmaps(): List<Bitmap?> = map { it?.image?.asAndroidBitmap() }

internal fun bitmap(colour: Int): Bitmap =
    Bitmap.createBitmap(6, 6, Bitmap.Config.ARGB_8888).apply { eraseColor(colour) }

/** A lane that runs only when told to, so the order of the work is visible. */
internal class ManualCoverLane : CoroutineDispatcher() {
    private val work = ArrayDeque<Runnable>()

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        work.addLast(block)
    }

    fun runNext() {
        work.removeFirstOrNull()?.run()
    }

    fun runAll() {
        while (work.isNotEmpty()) work.removeFirst().run()
    }

    /**
     * Runs the lane until [done], for work that comes back through a timer: a
     * check that yields to a blank request resumes after its poll interval, on
     * whichever thread the timer owns, and a fixed sleep would be a race against
     * the load of the machine. Bounded, so a lost resume fails instead of hanging.
     */
    fun runUntil(timeoutMs: Long = 5_000L, done: () -> Boolean) {
        val deadline = System.nanoTime() + timeoutMs * 1_000_000L
        while (true) {
            runAll()
            if (done() || System.nanoTime() > deadline) return
            Thread.sleep(10L)
        }
    }
}
