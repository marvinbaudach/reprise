package io.github.marvinbaudach.reprise

import uniffi.reprise_android_ffi.AndroidEqualizerSnapshot
import uniffi.reprise_android_ffi.AndroidPlaybackSettings
import uniffi.reprise_android_ffi.AndroidReplayGainMode

/**
 * The settings as the library stores them, with the device equalizer's bands
 * attached when [snapshot] is known. The stored half needs only the library,
 * so it can be read off the main thread; [withEqualizerSnapshot] adds the half
 * that has to come from the player's own thread.
 */
internal fun playbackSettingsUiState(
    stored: AndroidPlaybackSettings,
    snapshot: AndroidEqualizerSnapshot?,
    presets: List<EqualizerPresetUi>,
): PlaybackSettingsUiState = PlaybackSettingsUiState(
    equalizerEnabled = stored.equalizerEnabled,
    gaplessEnabled = stored.gaplessEnabled,
    replayGainMode = stored.replayGainMode,
    equalizerBands = emptyList(),
    volumeKeySkipGestureEnabled = stored.volumeKeySkipGestureEnabled,
    artworkDownloadsEnabled = stored.artworkDownloadsEnabled,
    equalizerCurve = stored.equalizerCurve.map { point ->
        EqualizerCurvePoint(point.frequencyHz, point.gainDb)
    },
    equalizerPresets = presets,
).withEqualizerSnapshot(snapshot)

/** Replaces the bands and their absence reason with what [snapshot] reports. */
internal fun PlaybackSettingsUiState.withEqualizerSnapshot(
    snapshot: AndroidEqualizerSnapshot?,
): PlaybackSettingsUiState = copy(
    equalizerBands = snapshot?.bands.orEmpty().map { band ->
        EqualizerBandUi(
            frequencyHz = band.frequencyHz,
            gainDb = band.gainDb,
            minimumGainDb = band.minimumGainDb,
            maximumGainDb = band.maximumGainDb,
        )
    },
    // A snapshot that reports no equalizer is a session we have asked: saying
    // "start playback" there would be false while a track plays.
    equalizerBandsAbsence = if (snapshot != null && !snapshot.available) {
        EqualizerBandsAbsence.NO_EQUALIZER_ON_THIS_DEVICE
    } else {
        EqualizerBandsAbsence.NO_PLAYBACK_YET
    },
)
