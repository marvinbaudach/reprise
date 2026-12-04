package io.github.marvinbaudach.reprise

import android.util.Log
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit
import uniffi.reprise_android_ffi.AndroidArtworkSize

private const val TAG = "RepriseArtworkMemo"

/**
 * How many resolved cover paths the memo remembers. Large enough that
 * scrolling back through a loaded window never asks twice, small enough that
 * the map stays a rounding error next to the rows it describes.
 */
internal const val REMEMBERED_ARTWORK_PATHS = 512

/** Quiet period after the last change before the memo file is rewritten. */
private const val PERSIST_DEBOUNCE_MS = 2_000L

/** "RAM": the file starts with it, so a foreign or truncated file is refused. */
private const val MEMO_FILE_MAGIC = 0x52414D

/**
 * The version of what the file means. A remembered path is a thumbnail the core
 * wrote under a name made of the cover's content hash and its pixel size, so
 * BUMP THIS whenever a thumbnail size (`AndroidArtworkSize.thumbnail_size`) or
 * the naming of a thumbnail changes: a file of another version is refused and
 * deleted, where an unchanged number would hand out paths that no longer mean
 * the size they are asked for.
 */
private const val MEMO_FORMAT_VERSION = 2

internal data class ArtworkPathKey(
    val trackUri: String,
    val size: AndroidArtworkSize,
)

/** What the memo knows about one key. */
internal sealed interface ArtworkPathRecall {
    /** Resolved before: [path] is the thumbnail, or null for a remembered miss. */
    data class Known(val path: String?) : ArtworkPathRecall

    /** Never resolved: [generation] is what a write-back must still match. */
    data class Unknown(val generation: Int) : ArtworkPathRecall
}

/**
 * The memo of `track uri + size -> thumbnail path` behind `LibrarySession`.
 *
 * Resolving a path reads the file's tags through the document provider, which
 * is far too expensive to repeat every time a row scrolls back into view — and
 * far too expensive to repeat for every visible row after a cold start, when
 * the thumbnail it would find is already sitting in the cover cache. So the
 * paths that name a real thumbnail are also kept in [file], and a new process
 * starts from them.
 *
 * Only real paths are persisted. A remembered miss stays in memory: a cover can
 * be downloaded while the app is closed, and a persisted "no cover" would hide
 * it from the next process.
 *
 * A path that comes from the file is *restored*, not trusted: it is handed out
 * only while the thumbnail still exists (Android may purge the cache
 * directory), and it is dropped by exactly the invalidation that drops an
 * in-memory entry — [clear] on every library scan, [forgetTrack] when a cover
 * is fetched. The file is never read before the first lookup, never on the
 * constructing thread, and a file that cannot be read is deleted and ignored.
 *
 * One memo serves the whole process, so a second `LibrarySession` (an activity
 * recreated by a rotation) starts from what the first one learned, and a
 * [generation] check keeps an answer that was in flight across an invalidation
 * from being written back.
 */
internal class ArtworkPathMemo(
    private val file: File? = null,
    private val schedule: (() -> Unit) -> Unit = ::scheduleOnMemoWriter,
    private val thumbnailExists: (String) -> Boolean = { path -> File(path).isFile },
    private val warn: (String, Throwable) -> Unit = { message, error -> Log.w(TAG, message, error) },
    /** A test seam: runs once the file is written to a temporary name, outside the lock. */
    private val beforePublish: () -> Unit = {},
) {
    private val paths =
        object : LinkedHashMap<ArtworkPathKey, String?>(64, 0.75f, true) {
            override fun removeEldestEntry(
                eldest: MutableMap.MutableEntry<ArtworkPathKey, String?>,
            ): Boolean = size > REMEMBERED_ARTWORK_PATHS
        }
    private val restored = LinkedHashMap<ArtworkPathKey, String>()
    private var restoredLoaded = file == null
    private var generation = 0

    /** Counts what was removed from memory; a write that started earlier must not undo it. */
    private var removals = 0
    private var persistScheduled = false

    @Synchronized
    fun recall(key: ArtworkPathKey): ArtworkPathRecall {
        if (paths.containsKey(key)) return ArtworkPathRecall.Known(paths[key])
        loadRestoredOnce()
        val remembered = restored.remove(key)
        if (remembered != null) {
            if (thumbnailExists(remembered)) {
                paths[key] = remembered
                return ArtworkPathRecall.Known(remembered)
            }
            schedulePersist()
        }
        return ArtworkPathRecall.Unknown(generation)
    }

    /** Remembers [path] unless an invalidation happened since [startedIn]. */
    @Synchronized
    fun remember(key: ArtworkPathKey, path: String?, startedIn: Int) {
        if (generation != startedIn) return
        paths[key] = path
        if (path != null) schedulePersist()
    }

    /** Drops one track's entries at every size and refuses answers still in flight. */
    @Synchronized
    fun forgetTrack(trackUri: String) {
        loadRestoredOnce()
        paths.keys.removeAll { it.trackUri == trackUri }
        restored.keys.removeAll { it.trackUri == trackUri }
        generation++
        removals++
        file?.delete()
        schedulePersist()
    }

    /** Forgets only remembered misses; real paths stay. */
    @Synchronized
    fun forgetMisses() {
        paths.entries.removeAll { (_, path) -> path == null }
        generation++
    }

    /** Drops everything — memory and file — because the files behind it may have changed. */
    @Synchronized
    fun clear() {
        paths.clear()
        restored.clear()
        restoredLoaded = true
        generation++
        removals++
        file?.delete()
        schedulePersist()
    }

    /**
     * Writes the file now. The debounce runs this; tests and shutdown may too.
     *
     * The snapshot is taken under the lock but written outside it, so a [clear]
     * or [forgetTrack] can land in between. The file is moved into place only if
     * nothing was removed since the snapshot; otherwise the removal already
     * deleted the old file and scheduled the next write, and publishing this
     * snapshot would bring the removed paths back.
     */
    fun flush() {
        val target = file ?: return
        val (snapshot, snapshotRemovals) = synchronized(this) {
            persistScheduled = false
            loadRestoredOnce()
            val live = paths.entries.mapNotNull { (key, path) -> path?.let { key to it } }
            val entries = (restored.entries.map { it.key to it.value } + live)
                .distinctBy { it.first }
                .takeLast(REMEMBERED_ARTWORK_PATHS)
            entries to removals
        }
        try {
            if (snapshot.isEmpty()) {
                synchronized(this) { if (removals == snapshotRemovals) target.delete() }
            } else {
                write(target, snapshot, snapshotRemovals)
            }
        } catch (error: Exception) {
            warn("Could not save the artwork memo", error)
        }
    }

    private fun schedulePersist() {
        if (file == null || persistScheduled) return
        persistScheduled = true
        schedule(::flush)
    }

    private fun loadRestoredOnce() {
        if (restoredLoaded) return
        restoredLoaded = true
        val source = file ?: return
        if (!source.isFile) return
        try {
            DataInputStream(source.inputStream().buffered()).use { input ->
                require(input.readInt() == MEMO_FILE_MAGIC) { "not an artwork memo" }
                val version = input.readInt()
                require(version == MEMO_FORMAT_VERSION) { "artwork memo format $version" }
                val count = input.readInt()
                require(count in 0..REMEMBERED_ARTWORK_PATHS) { "implausible entry count $count" }
                repeat(count) {
                    val size = AndroidArtworkSize.valueOf(input.readUTF())
                    val uri = input.readUTF()
                    restored[ArtworkPathKey(uri, size)] = input.readUTF()
                }
            }
        } catch (error: Exception) {
            warn("Ignoring an unreadable artwork memo", error)
            restored.clear()
            source.delete()
        }
    }

    private fun write(
        target: File,
        entries: List<Pair<ArtworkPathKey, String>>,
        snapshotRemovals: Int,
    ) {
        target.parentFile?.mkdirs()
        val temp = File(target.parentFile, "${target.name}.tmp")
        try {
            DataOutputStream(temp.outputStream().buffered()).use { output ->
                output.writeInt(MEMO_FILE_MAGIC)
                output.writeInt(MEMO_FORMAT_VERSION)
                output.writeInt(entries.size)
                entries.forEach { (key, path) ->
                    output.writeUTF(key.size.name)
                    output.writeUTF(key.trackUri)
                    output.writeUTF(path)
                }
            }
            beforePublish()
            synchronized(this) {
                if (removals == snapshotRemovals) {
                    check(temp.renameTo(target)) { "could not move the memo into place" }
                }
            }
        } finally {
            temp.delete()
        }
    }
}

private val memoWriter: ScheduledExecutorService by lazy {
    Executors.newSingleThreadScheduledExecutor { task ->
        Thread(task, "reprise-artwork-memo").apply { isDaemon = true }
    }
}

private fun scheduleOnMemoWriter(task: () -> Unit) {
    memoWriter.schedule(task, PERSIST_DEBOUNCE_MS, TimeUnit.MILLISECONDS)
}
