package io.github.marvinbaudach.reprise

import androidx.compose.runtime.staticCompositionLocalOf
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * Where playback settings are read and written.
 *
 * Writing the shared library can park behind a folder scan, so the work runs
 * off the main thread and its outcome comes back on it.
 */
internal interface PlaybackSettingsLane {
    /**
     * Runs [work] off the main thread, then reports its outcome on the main
     * thread. Writes ([afterWrite]) are reported in the order they were
     * submitted; a read can answer at any time relative to them. [afterWrite]
     * says that [work] changed what is stored, which the playing service has to
     * be told about before the outcome is shown.
     */
    fun run(
        afterWrite: Boolean,
        work: () -> PlaybackSettingsUiState,
        report: (Result<PlaybackSettingsUiState>) -> Unit,
    )
}

/**
 * Runs the work where it is asked for, and answers at once. The default for a
 * screen mounted without an activity behind it, where there is no library to
 * wait for.
 */
internal object InlinePlaybackSettingsLane : PlaybackSettingsLane {
    override fun run(
        afterWrite: Boolean,
        work: () -> PlaybackSettingsUiState,
        report: (Result<PlaybackSettingsUiState>) -> Unit,
    ) = report(runCatching(work))
}

/**
 * The activity's lane. A write goes through the ordered background lane every
 * other library write uses, so two settings writes cannot overtake each other.
 * A read does not: it takes the read path, which never waits for the library
 * writer, so opening the settings during a folder scan is not queued behind a
 * write that is parked on it. The host decides what a read that raced a write
 * may show.
 *
 * [present] runs on the main thread for every outcome that succeeded. It is
 * where the playing service applies a change and where the parts of the
 * settings that only the player's own thread can answer are added; a failure
 * in it is the outcome's failure.
 */
internal class LibraryPlaybackSettingsLane(
    private val libraryWrites: LibraryWrites,
    private val readScope: CoroutineScope,
    private val present: (PlaybackSettingsUiState, Boolean) -> PlaybackSettingsUiState,
) : PlaybackSettingsLane {
    override fun run(
        afterWrite: Boolean,
        work: () -> PlaybackSettingsUiState,
        report: (Result<PlaybackSettingsUiState>) -> Unit,
    ) {
        if (afterWrite) {
            libraryWrites.submitAnswered(
                work = work,
                report = { outcome -> report(outcome.mapCatching { present(it, true) }) },
            )
        } else {
            readScope.launch {
                val outcome = try {
                    Result.success(readOffMainThread(work))
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (failure: Throwable) {
                    Result.failure(failure)
                }
                report(outcome.mapCatching { present(it, false) })
            }
        }
    }
}

internal val LocalPlaybackSettingsLane = staticCompositionLocalOf<PlaybackSettingsLane> {
    InlinePlaybackSettingsLane
}
