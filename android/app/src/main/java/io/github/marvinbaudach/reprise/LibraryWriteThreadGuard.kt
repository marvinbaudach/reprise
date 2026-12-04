package io.github.marvinbaudach.reprise

import android.os.Looper

/**
 * Debug builds only: the library can be held by a folder scan for minutes, so
 * neither a read nor a write of it may wait there on the main thread.
 */
internal fun requireOffMainThread(what: String) {
    if (!BuildConfig.DEBUG) return
    val main = Looper.getMainLooper() ?: return
    check(Looper.myLooper() !== main) {
        "$what touches the library on the main thread; queue a write on LibraryWrites " +
            "and run a read on a background thread"
    }
}
