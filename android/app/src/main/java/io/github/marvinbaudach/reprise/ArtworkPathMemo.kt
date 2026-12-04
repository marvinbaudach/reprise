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

/**
 * What an answer in flight must still match to be written back: [generation]
 * moves on every invalidation, [missGeneration] only on one that concerns
 * remembered misses. A real path survives the second kind, so a thumbnail that
 * was resolved while an album cover arrived elsewhere is still remembered.
 */
internal data class ArtworkPathTicket(val generation: Int, val missGeneration: Int)

/** What the memo knows about one key. */
internal sealed interface ArtworkPathRecall {
    /** Resolved before: [path] is the thumbnail, or null for a remembered miss. */
    data class Known(val path: String?) : ArtworkPathRecall

    /** Never resolved: [ticket] is what a write-back must still match. */
    data class Unknown(val ticket: ArtworkPathTicket) : ArtworkPathRecall
}

/** Whether a remembered path has been confirmed against the library in this process. */
private enum class PathState {
    /** Resolved in this process, or confirmed again by a revalidation. */
    VERIFIED,

    /** Restored from the file, or marked by a scan: handed out, but owed a re-check. */
    UNVERIFIED,

    /** A re-check was claimed and is under way, or has been made for this epoch. */
    CLAIMED,
}

private data class MemoEntry(val path: String?, val state: PathState)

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
 * A remembered path answers at once but is not trusted forever, because the
 * thumbnail is named after the cover's *content*: when a cover changes while the
 * app is closed the old thumbnail is still on disk and the path still passes
 * every existence check. So an entry is *unverified* when it is restored from
 * the file and again after every library scan ([markAllUnverified]), whatever
 * that scan reported. The first reader that gets such a path [claimRevalidation]s
 * it and resolves it again in the background; the entry stays claimed until the
 * next scan, so this happens once per key and epoch, never on every lookup.
 * A restored path is also handed out only while its thumbnail still exists
 * (Android may purge the cache directory).
 *
 * The file is never read before the first lookup, never on the constructing
 * thread, and a file that cannot be read is deleted and ignored.
 *
 * One memo serves the whole process, so a second `LibrarySession` (an activity
 * recreated by a rotation) starts from what the first one learned, and an
 * [ArtworkPathTicket] check keeps an answer that was in flight across an
 * invalidation from being written back.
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
        object : LinkedHashMap<ArtworkPathKey, MemoEntry>(64, 0.75f, true) {
            override fun removeEldestEntry(
                eldest: MutableMap.MutableEntry<ArtworkPathKey, MemoEntry>,
            ): Boolean = size > REMEMBERED_ARTWORK_PATHS
        }
    private val restored = LinkedHashMap<ArtworkPathKey, String>()
    private var restoredLoaded = file == null
    private var generation = 0
    private var missGeneration = 0

    /** Counts what was removed from memory; a write that started earlier must not undo it. */
    private var removals = 0
    private var persistScheduled = false

    /** Set while this thread is inside [readingFresh]. */
    private val freshRead = ThreadLocal.withInitial { false }

    @Synchronized
    fun recall(key: ArtworkPathKey): ArtworkPathRecall {
        if (freshRead.get()) return unknown()
        val entry = paths[key]
        if (entry != null) {
            val path = entry.path
            if (entry.state != PathState.UNVERIFIED || path == null || thumbnailExists(path)) {
                return ArtworkPathRecall.Known(path)
            }
            paths.remove(key)
            schedulePersist()
            return unknown()
        }
        loadRestoredOnce()
        val remembered = restored.remove(key)
        if (remembered != null) {
            if (thumbnailExists(remembered)) {
                paths[key] = MemoEntry(remembered, PathState.UNVERIFIED)
                return ArtworkPathRecall.Known(remembered)
            }
            schedulePersist()
        }
        return unknown()
    }

    /**
     * Remembers [path] unless an invalidation happened since [startedIn]. A real
     * path only has to outlive the invalidations that concern real paths.
     */
    @Synchronized
    fun remember(key: ArtworkPathKey, path: String?, startedIn: ArtworkPathTicket) {
        if (freshRead.get()) return
        if (generation != startedIn.generation) return
        if (path == null && missGeneration != startedIn.missGeneration) return
        paths[key] = MemoEntry(path, PathState.VERIFIED)
        if (path != null) schedulePersist()
    }

    /**
     * Runs [read], a resolve through the session, so that it neither consults
     * nor writes this memo: it asks the provider, and what the provider answers
     * is returned and nothing else. A re-check needs exactly that. The answer it
     * may get is not necessarily the cover's (a failed open reads as "no cover",
     * an unreadable embedded picture falls through to the folder image), so
     * until a second read agrees with it, it must not be what any other reader
     * of the memo is handed. Applies to the calling thread only, and nests.
     */
    fun <T> readingFresh(read: () -> T): T {
        val outer = freshRead.get()
        freshRead.set(true)
        try {
            return read()
        } finally {
            freshRead.set(outer)
        }
    }

    /** Whether [key] still holds exactly [path], whatever its state. Never reads the file. */
    @Synchronized
    fun remembers(key: ArtworkPathKey, path: String): Boolean = paths[key]?.path == path

    /**
     * Hands out the path of an unverified entry exactly once, so that exactly
     * one reader owes the re-check: the entry is claimed from here on. Null when
     * the entry is verified, already claimed, a miss or unknown. Never reads the
     * file, so it is cheap enough for the main thread.
     */
    @Synchronized
    fun claimRevalidation(key: ArtworkPathKey): String? {
        val entry = paths[key] ?: return null
        val path = entry.path ?: return null
        if (entry.state != PathState.UNVERIFIED) return null
        paths[key] = entry.copy(state = PathState.CLAIMED)
        return path
    }

    /**
     * Gives a claim back: the check that held it never got to answer (its lane
     * was shut down, or nobody could run it), so the entry is owed again and the
     * next reader of this process claims it. Only a claimed entry that still
     * holds [path] is touched; a verified or forgotten one, or one that moved on
     * to another path, owes nothing new.
     */
    @Synchronized
    fun releaseRevalidation(key: ArtworkPathKey, path: String) {
        val entry = paths[key] ?: return
        if (entry.path != path || entry.state != PathState.CLAIMED) return
        paths[key] = entry.copy(state = PathState.UNVERIFIED)
    }

    /**
     * Takes [path] out of memory so that the next lookup resolves it again, and
     * says whether it did: false when the key has moved on to another path (or
     * was dropped) in the meantime, in which case nothing was touched. Does not
     * refuse answers in flight for other keys.
     */
    @Synchronized
    fun forgetPath(key: ArtworkPathKey, path: String): Boolean {
        if (paths[key]?.path != path) return false
        paths.remove(key)
        removals++
        schedulePersist()
        return true
    }

    /**
     * Keeps [path] out of reach as a remembered miss, for a thumbnail that exists
     * but cannot be decoded: asking the provider again would only name it again.
     * Gone with the next scan, like every miss.
     */
    @Synchronized
    fun rejectPath(key: ArtworkPathKey, path: String) {
        if (paths[key]?.path != path) return
        paths[key] = MemoEntry(null, PathState.VERIFIED)
        removals++
        schedulePersist()
    }

    /**
     * After [key]'s cover changed: the same track's other sizes were made from
     * the old cover, so they are dropped and answers in flight for them refused.
     * [key] itself stays; it was just resolved.
     */
    @Synchronized
    fun forgetOtherSizes(key: ArtworkPathKey) {
        loadRestoredOnce()
        paths.keys.removeAll { it.trackUri == key.trackUri && it != key }
        restored.keys.removeAll { it.trackUri == key.trackUri && it != key }
        generation++
        removals++
        schedulePersist()
    }

    /** Drops one track's entries at every size and refuses answers still in flight. */
    @Synchronized
    fun forgetTrack(trackUri: String) {
        loadRestoredOnce()
        paths.keys.removeAll { it.trackUri == trackUri }
        restored.keys.removeAll { it.trackUri == trackUri }
        generation++
        missGeneration++
        removals++
        file?.delete()
        schedulePersist()
    }

    /** Forgets only remembered misses; real paths stay, in memory and in the file. */
    @Synchronized
    fun forgetMisses() {
        paths.entries.removeAll { (_, entry) -> entry.path == null }
        missGeneration++
    }

    /**
     * A library scan finished. The files behind the remembered paths may have
     * changed underneath us, but not necessarily, and a scan never says which
     * cover changed, so nothing is thrown away: misses go (a scan may have found
     * a cover), every real path stays and is served again, and each is owed one
     * re-check. The file stays too — a scan must not empty what the next process
     * starts from. Answers in flight started before the scan are refused.
     */
    @Synchronized
    fun markAllUnverified() {
        paths.entries.removeAll { (_, entry) -> entry.path == null }
        paths.replaceAll { _, entry -> entry.copy(state = PathState.UNVERIFIED) }
        generation++
        missGeneration++
    }

    /** Drops everything — memory and file — because the library it described is gone. */
    @Synchronized
    fun clear() {
        paths.clear()
        restored.clear()
        restoredLoaded = true
        generation++
        missGeneration++
        removals++
        file?.delete()
        schedulePersist()
    }

    private fun unknown() =
        ArtworkPathRecall.Unknown(ArtworkPathTicket(generation, missGeneration))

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
            // Restored paths first, then the live ones, which win for a key in both.
            val merged = LinkedHashMap<ArtworkPathKey, String>(restored)
            paths.forEach { (key, entry) -> entry.path?.let { merged[key] = it } }
            merged.entries.map { it.key to it.value }.takeLast(REMEMBERED_ARTWORK_PATHS) to removals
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
