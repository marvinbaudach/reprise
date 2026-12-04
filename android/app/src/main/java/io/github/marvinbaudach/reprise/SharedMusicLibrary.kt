package io.github.marvinbaudach.reprise

import android.app.Application
import android.content.Context
import java.io.File
import java.util.WeakHashMap
import uniffi.reprise_android_ffi.MusicLibrary

private val processLibraries = WeakHashMap<Application, MusicLibrary>()

/** Beside the thumbnails it names: the core caches covers under `cacheDir/reprise/covers`. */
private const val ARTWORK_MEMO_FILE = "reprise/artwork-paths.bin"

/** One memo per library handle, so every session over that handle shares it. */
private val artworkMemos = WeakHashMap<MusicLibrary, ArtworkPathMemo>()

/** Returns the one native library handle owned by this application process. */
internal fun Context.sharedMusicLibrary(): MusicLibrary {
    val app = applicationContext as Application
    return synchronized(processLibraries) {
        processLibraries.getOrPut(app) {
            MusicLibrary.open(app.filesDir.absolutePath, app.cacheDir.absolutePath).also { library ->
                library.registerTrackPcmDecoder(MediaCodecTrackDecoder(app.contentResolver))
                artworkMemos[library] = ArtworkPathMemo(File(app.cacheDir, ARTWORK_MEMO_FILE))
                registerArtworkTrimming(app)
            }
        }
    }
}

/**
 * The memo of resolved cover paths that goes with this handle: it survives a
 * process restart, and an activity recreated over the same handle keeps what
 * the last one learned. Null for a handle that did not come from
 * [sharedMusicLibrary].
 */
internal fun MusicLibrary.artworkPathMemo(): ArtworkPathMemo? =
    synchronized(processLibraries) { artworkMemos[this] }
