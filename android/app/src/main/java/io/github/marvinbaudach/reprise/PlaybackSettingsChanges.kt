package io.github.marvinbaudach.reprise

import android.app.Application
import android.content.Context
import android.util.Log
import java.util.WeakHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * "A playback setting was just written", for the whole process.
 *
 * Settings are written by whichever activity asked, and an activity can stop
 * or be replaced while its write is still parked behind a folder scan. The
 * playing service and the visible settings screen must still learn of the
 * write, so the signal does not belong to either of them: it belongs to the
 * application, like the library the write goes to. A write announces itself
 * here once the library has stored it, from whatever thread stored it, and
 * nothing waits for anyone to listen.
 */
internal class PlaybackSettingsChanges {
    private val mutableRevisions = MutableStateFlow(0L)

    /** Counts the writes so far; a collector sees the current count first. */
    val revisions: StateFlow<Long> = mutableRevisions.asStateFlow()

    fun announce() {
        mutableRevisions.update { it + 1L }
    }
}

private val processChanges = WeakHashMap<Application, PlaybackSettingsChanges>()

/** Returns the one change signal owned by this application process. */
internal fun Context.playbackSettingsChanges(): PlaybackSettingsChanges {
    val app = applicationContext as Application
    return synchronized(processChanges) {
        processChanges.getOrPut(app) { PlaybackSettingsChanges() }
    }
}

/**
 * Calls [onChanged] once for every write announced after this object was
 * made, however the activities came and went in the meantime.
 *
 * The count is taken when the observer is made, before the owner reads the
 * settings it starts from: a write that lands afterwards is reloaded even if
 * it lands before [start], and one that landed earlier is already part of
 * what the owner read, so a service started after a write does not reload it
 * a second time.
 */
internal class PlaybackSettingsReloads(
    private val changes: PlaybackSettingsChanges,
    private val onChanged: () -> Unit,
) {
    private var applied = changes.revisions.value
    private var job: Job? = null

    fun start(scope: CoroutineScope) {
        job = scope.launch {
            changes.revisions.collect { revision ->
                if (revision == applied) return@collect
                applied = revision
                try {
                    onChanged()
                } catch (failure: Exception) {
                    Log.w(TAG, "Could not apply a changed playback setting", failure)
                }
            }
        }
    }

    fun stop() {
        job?.cancel()
        job = null
    }

    private companion object {
        const val TAG = "PlaybackSettings"
    }
}
