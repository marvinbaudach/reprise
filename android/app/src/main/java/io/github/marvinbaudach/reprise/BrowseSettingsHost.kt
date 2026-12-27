package io.github.marvinbaudach.reprise

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import io.github.marvinbaudach.reprise.settings.SettingsNavigation
import io.github.marvinbaudach.reprise.settings.SettingsOverlay
import uniffi.reprise_android_ffi.AndroidReplayGainMode

/**
 * What the settings overlay shows, and the one place a read or write of it can fail.
 *
 * Every read and write goes through [lane], so none of them waits for the
 * library on the main thread, and every answer arrives back here on it. That
 * makes this class main-thread only; the one thing it shares with the lane's
 * thread is the atomic cell of [saveLatest].
 *
 * Several attempts can be on their way at once, and an answer is shown only if
 * nothing newer has been asked for since. A write's answer is shown only when
 * it belongs to the last write submitted: an earlier one describes a state the
 * user has already moved past, and showing it would put the control back where
 * it was a moment ago. A write's answer already carries a fresh read, so a read
 * that overlapped any write is dropped rather than risking showing what the
 * write has since replaced. A failure of an attempt that still counts is
 * always shown.
 */
@Stable
internal class PlaybackSettingsHost(
    private val lane: PlaybackSettingsLane = InlinePlaybackSettingsLane,
    initial: PlaybackSettingsUiState? = null,
    private val onAnswer: (PlaybackSettingsUiState) -> Unit = {},
) {
    /**
     * What was last read or written, or null while nothing has answered. It is
     * seeded from [initial], the answer the previous screen had, so a screen
     * built again by a rotation does not start from nothing; [onAnswer] is told
     * of every answer that succeeded, to hand it on.
     */
    var state by mutableStateOf(initial)
        private set

    /**
     * Counts the failures shown while no write was outstanding. A screen that
     * keeps a draft of a value it is writing keys the draft on this: a failed
     * last write leaves the stored value where it was, so the bands republished
     * with the error equal the ones before and would never drop the draft by
     * themselves. A failure shown while a newer write is outstanding does not
     * count, because that write supersedes it and the draft is what the user is
     * still moving. A success never counts: its answer carries what is stored,
     * while the device's bands may still show the old curve until the playing
     * service has applied it, and dropping the draft for that would make the
     * thumb jump back and forth.
     */
    var failedSettled by mutableIntStateOf(0)
        private set

    // Writes submitted whose answer has not been handled.
    private var outstandingWrites = 0

    // Counts every write ever asked for, so a read can tell one arrived meanwhile.
    private var writesSubmitted = 0

    // Per key, the newest value that no lane task has taken yet.
    private val latest = mutableMapOf<Any, AtomicReference<(() -> PlaybackSettingsUiState)?>>()

    /**
     * Replaces the settings with what [read] answers. [verb] names the attempt in
     * the message a failure leaves behind ("Could not load playback settings").
     * A read made [ahead] of need, while no screen is waiting for it, leaves
     * nothing behind when it fails: nobody asked, and a failure shown for it
     * would be an error the user never provoked.
     */
    fun replace(verb: String, ahead: Boolean = false, read: () -> PlaybackSettingsUiState) {
        val overlapsAWrite = outstandingWrites > 0
        val submittedAfter = writesSubmitted
        lane.run(afterWrite = false, work = read) { outcome ->
            if (overlapsAWrite || writesSubmitted != submittedAfter) return@run
            if (ahead && outcome.isFailure) return@run
            show(verb, outcome)
        }
    }

    /**
     * Drops the error an earlier visit left behind, for the settings opening
     * again: until the read made on opening answers, the screen would show red
     * text about something the user has since left. Only the message goes, so
     * [failedSettled] is untouched, and an error that arrives afterwards, from
     * a read or a write made while the screen is open, is shown as ever.
     */
    fun forgetError() {
        val current = state ?: return
        if (current.error != null) state = current.copy(error = null)
    }

    /** Persists a change; [write] answers with the settings as stored afterwards. */
    fun save(write: () -> PlaybackSettingsUiState) = start(work = write)

    /**
     * Persists a change that supersedes the last one under the same [key], such
     * as a slider's value while it is dragged. Every value goes into a cell
     * that holds only the newest one, and a task on the lane takes whatever the
     * cell holds when it runs. A task is queued only when none is waiting, so at
     * most one write is running and one is waiting for its turn: a burst of N
     * values costs far fewer than N writes. The waiting task is already on the
     * lane, which keeps finishing what it holds after the screen is gone, so the
     * last value lands even when an earlier one is still parked behind a scan.
     *
     * A task the lane refused to run, because it has stopped, would leave its
     * value in the cell and make every later value for the key join a queue
     * nobody serves, so the answer of such a task empties the cell.
     */
    fun saveLatest(key: Any, write: () -> PlaybackSettingsUiState) {
        val cell = latest.getOrPut(key) { AtomicReference() }
        if (cell.getAndSet(write) != null) return
        val taken = AtomicBoolean(false)
        start(
            work = {
                taken.set(true)
                val newest = checkNotNull(cell.getAndSet(null)) { "The newest value was taken twice" }
                newest()
            },
            notRun = { if (!taken.get()) cell.set(null) },
        )
    }

    private fun start(work: () -> PlaybackSettingsUiState, notRun: () -> Unit = {}) {
        outstandingWrites++
        writesSubmitted++
        lane.run(afterWrite = true, work = work) { outcome ->
            outstandingWrites--
            if (outcome.isFailure) notRun()
            // While another write is outstanding its answer supersedes this one,
            // which is why only the last, or a failure, is shown.
            if (outstandingWrites == 0 || outcome.isFailure) show(SAVE, outcome)
        }
    }

    private fun show(verb: String, outcome: Result<PlaybackSettingsUiState>) {
        outcome
            .onSuccess { settings ->
                state = settings
                onAnswer(settings.copy(error = null))
            }
            .onFailure { error ->
                state = failed(
                    "Could not $verb playback settings: ${error.message ?: "unknown error"}",
                )
            }
        if (outcome.isFailure && outstandingWrites == 0) failedSettled++
    }

    // A failure has to leave a *state* behind, never null: null renders
    // nothing at all, and there is no previous state to fall back on the first
    // time round, when nothing has answered yet.
    private fun failed(message: String): PlaybackSettingsUiState = state?.copy(error = message)
        ?: PlaybackSettingsUiState(
            equalizerEnabled = false,
            gaplessEnabled = false,
            equalizerBands = emptyList(),
            error = message,
        )

    private companion object {
        const val SAVE = "save"
    }
}

/**
 * The host of this screen, started from what the last one knew. The
 * [MobileSurfaceViewModel] outlives a rotation and the host does not, so
 * keeping the last answer there is what lets a settings screen restored open
 * show its menu at once instead of the waiting screen. Only the answer is kept:
 * the host's lane belongs to the activity that is going away.
 */
@Composable
internal fun rememberPlaybackSettingsHost(
    lane: PlaybackSettingsLane,
    surfaceState: MobileSurfaceViewModel,
): PlaybackSettingsHost = remember(lane) {
    PlaybackSettingsHost(
        lane = lane,
        initial = surfaceState.lastPlaybackSettings,
        onAnswer = { settings -> surfaceState.lastPlaybackSettings = settings },
    )
}

/** What the equalizer curve's writes share, so a burst of them conflates. */
private object EqualizerCurveWrites

@Composable
internal fun BrowseSettingsOverlay(
    visible: Boolean,
    settings: PlaybackSettingsHost,
    state: LibraryScreenState.Browse,
    surfaceState: MobileSurfaceViewModel,
    themeSelection: MobileThemeSelection,
    selectTheme: (MobileTheme) -> Unit,
    chooseFolder: () -> Unit,
    rescan: () -> Unit,
    setEqualizerEnabled: (Boolean) -> PlaybackSettingsUiState,
    replaceEqualizerCurve: (List<EqualizerCurvePoint>) -> PlaybackSettingsUiState,
    setGaplessEnabled: (Boolean) -> PlaybackSettingsUiState,
    setVolumeKeySkipGestureEnabled: (Boolean) -> PlaybackSettingsUiState,
    setArtworkDownloadsEnabled: (Boolean) -> PlaybackSettingsUiState,
    setReplayGainMode: (AndroidReplayGainMode) -> PlaybackSettingsUiState = {
        settings.state ?: error("Playback settings are not loaded")
    },
) {
    SettingsOverlay(visible = visible) {
        // Never an empty branch: a full-screen surface with no header
        // and no way back is what a rotation used to leave behind while
        // the settings were being read again.
        // Read here, inside the slot, so a change to the settings invalidates
        // the overlay and not the whole library screen.
        when (val current = settings.state) {
            null -> {
                BackHandler(enabled = visible) {
                    surfaceState.showSettings(false)
                }
                PlaybackSettingsLoading(close = { surfaceState.showSettings(false) })
            }
            else -> SettingsNavigation(
                state = current,
                titleCount = state.titles.total,
                albumCount = state.albumCount,
                artistCount = state.artists.total,
                folderName = folderLabel(state.folderUri),
                themeSelection = themeSelection,
                active = visible,
                close = { surfaceState.showSettings(false) },
                chooseFolder = chooseFolder,
                rescan = rescan,
                setEqualizerEnabled = { enabled ->
                    settings.save { setEqualizerEnabled(enabled) }
                },
                replaceEqualizerCurve = { points ->
                    settings.saveLatest(EqualizerCurveWrites) { replaceEqualizerCurve(points) }
                },
                setGaplessEnabled = { enabled ->
                    settings.save { setGaplessEnabled(enabled) }
                },
                setVolumeKeySkipGestureEnabled = { enabled ->
                    settings.save { setVolumeKeySkipGestureEnabled(enabled) }
                },
                setArtworkDownloadsEnabled = { enabled ->
                    settings.save { setArtworkDownloadsEnabled(enabled) }
                },
                setReplayGainMode = { mode ->
                    settings.save { setReplayGainMode(mode) }
                },
                draftResetKey = settings.failedSettled,
                selectTheme = selectTheme,
            )
        }
    }
}
