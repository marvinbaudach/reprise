package io.github.marvinbaudach.reprise

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.marvinbaudach.reprise.settings.SettingsNavigation
import io.github.marvinbaudach.reprise.settings.SettingsOverlay
import uniffi.reprise_android_ffi.AndroidReplayGainMode

/**
 * What the settings overlay shows, and the one place a read or write of it can fail.
 *
 * Every read and write goes through [lane], so none of them waits for the
 * library on the main thread, and every answer arrives back here on it. That
 * makes this class main-thread only, with no locks.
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
) {
    var state by mutableStateOf<PlaybackSettingsUiState?>(null)
        private set

    private class Write(val work: () -> PlaybackSettingsUiState)

    // Writes submitted whose answer has not been handled, including the ones
    // waiting in `queued` for their key's write to finish.
    private var outstandingWrites = 0

    // Counts every write ever submitted, so a read can tell one arrived meanwhile.
    private var writesSubmitted = 0
    private val inFlight = mutableSetOf<Any>()
    private val queued = mutableMapOf<Any, Write>()

    /**
     * Replaces the settings with what [read] answers. [verb] names the attempt in
     * the message a failure leaves behind ("Could not load playback settings").
     */
    fun replace(verb: String, read: () -> PlaybackSettingsUiState) {
        val overlapsAWrite = outstandingWrites > 0
        val submittedAfter = writesSubmitted
        lane.run(afterWrite = false, work = read) { outcome ->
            if (!overlapsAWrite && writesSubmitted == submittedAfter) show(verb, outcome)
        }
    }

    /** Persists a change; [write] answers with the settings as stored afterwards. */
    fun save(write: () -> PlaybackSettingsUiState) = start(Write(write), key = null)

    /**
     * Persists a change that supersedes the last one under the same [key], such
     * as a slider's value while it is dragged. At most one such write is on its
     * way: while it is, newer values replace each other, and when it answers the
     * newest one is written. The last value therefore always lands, and a burst
     * of N values costs far fewer than N writes.
     */
    fun saveLatest(key: Any, write: () -> PlaybackSettingsUiState) {
        val next = Write(write)
        if (key !in inFlight) {
            start(next, key)
        } else {
            writesSubmitted++
            if (queued.put(key, next) == null) outstandingWrites++
        }
    }

    private fun start(write: Write, key: Any?) {
        outstandingWrites++
        writesSubmitted++
        if (key != null) inFlight += key
        lane.run(afterWrite = true, work = write.work) { outcome ->
            outstandingWrites--
            if (key != null) inFlight -= key
            // Still counted in `outstandingWrites` while it waits, which is what
            // keeps this answer from being shown: the queued write supersedes it.
            val next = key?.let(queued::remove)
            if (outstandingWrites == 0 || outcome.isFailure) show(SAVE, outcome)
            if (next != null) {
                outstandingWrites--
                start(next, key)
            }
        }
    }

    private fun show(verb: String, outcome: Result<PlaybackSettingsUiState>) {
        outcome
            .onSuccess { settings -> state = settings }
            .onFailure { error ->
                state = failed(
                    "Could not $verb playback settings: ${error.message ?: "unknown error"}",
                )
            }
    }

    // A failure has to leave a *state* behind, never null: null renders
    // nothing at all, and there is no previous state to fall back on the first
    // time round — or after a rotation, which throws this one away and restores
    // `settingsVisible` without it.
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
                setReplayGainMode = { mode ->
                    settings.save { setReplayGainMode(mode) }
                },
                selectTheme = selectTheme,
            )
        }
    }
}
