package io.github.marvinbaudach.reprise

import uniffi.reprise_android_ffi.AndroidEqualizerPoint
import uniffi.reprise_android_ffi.AndroidEqualizerSnapshot
import uniffi.reprise_android_ffi.AndroidPlaybackSettings
import uniffi.reprise_android_ffi.AndroidReplayGainMode
import uniffi.reprise_android_ffi.MusicLibrary

/** The stored playback settings; every call touches the shared library. */
internal interface PlaybackSettingsStore {
    fun read(): AndroidPlaybackSettings

    fun setEqualizerEnabled(enabled: Boolean)

    fun replaceEqualizerCurve(points: List<AndroidEqualizerPoint>)

    fun setGaplessEnabled(enabled: Boolean)

    fun setReplayGainMode(mode: AndroidReplayGainMode)

    fun setVolumeKeySkipGestureEnabled(enabled: Boolean)

    fun setArtworkDownloadsEnabled(enabled: Boolean)
}

internal class AndroidPlaybackSettingsStore(
    private val library: MusicLibrary,
) : PlaybackSettingsStore {
    override fun read(): AndroidPlaybackSettings {
        requireOffMainThread(WHAT)
        return library.playbackSettings()
    }

    override fun setEqualizerEnabled(enabled: Boolean) {
        requireOffMainThread(WHAT)
        library.setEqualizerEnabled(enabled)
    }

    override fun replaceEqualizerCurve(points: List<AndroidEqualizerPoint>) {
        requireOffMainThread(WHAT)
        library.replaceEqualizerCurve(points)
    }

    override fun setGaplessEnabled(enabled: Boolean) {
        requireOffMainThread(WHAT)
        library.setGaplessEnabled(enabled)
    }

    override fun setReplayGainMode(mode: AndroidReplayGainMode) {
        requireOffMainThread(WHAT)
        library.setReplayGainMode(mode)
    }

    override fun setVolumeKeySkipGestureEnabled(enabled: Boolean) {
        requireOffMainThread(WHAT)
        library.setVolumeKeySkipGestureEnabled(enabled)
    }

    override fun setArtworkDownloadsEnabled(enabled: Boolean) {
        requireOffMainThread(WHAT)
        library.setArtworkDownloadsEnabled(enabled)
    }

    private companion object {
        const val WHAT = "Playback settings"
    }
}

/**
 * The production half of the playback settings, in two parts with different
 * homes.
 *
 * [load] and the setters touch only the library and run on the library lane.
 * Each setter announces its write through [settingsChanged] the moment the
 * library has stored it, from the lane's own thread: the playing service and
 * the settings screen react to that announcement wherever they are, so a write
 * that answers after its activity stopped is still applied. [present] runs on
 * the main thread afterwards and only adds what the player's own thread can
 * answer, the device equalizer's bands, which would otherwise make the lane
 * wait for the main thread, the one thing teardown cannot allow it to do.
 */
internal class PlaybackSettingsAccess(
    private val store: PlaybackSettingsStore,
    private val presets: List<EqualizerPresetUi>,
    private val settingsChanged: () -> Unit,
    private val equalizerSnapshot: () -> AndroidEqualizerSnapshot?,
    private val artworkDownloadsChanged: (Boolean) -> Unit = {},
) {
    fun load(): PlaybackSettingsUiState = playbackSettingsUiState(store.read(), null, presets)

    fun setEqualizerEnabled(enabled: Boolean): PlaybackSettingsUiState =
        written { store.setEqualizerEnabled(enabled) }

    fun replaceEqualizerCurve(points: List<EqualizerCurvePoint>): PlaybackSettingsUiState =
        written {
            store.replaceEqualizerCurve(
                points.map { point -> AndroidEqualizerPoint(point.frequencyHz, point.gainDb) },
            )
        }

    fun setGaplessEnabled(enabled: Boolean): PlaybackSettingsUiState =
        written { store.setGaplessEnabled(enabled) }

    fun setReplayGainMode(mode: AndroidReplayGainMode): PlaybackSettingsUiState =
        written { store.setReplayGainMode(mode) }

    fun setVolumeKeySkipGestureEnabled(enabled: Boolean): PlaybackSettingsUiState =
        written { store.setVolumeKeySkipGestureEnabled(enabled) }

    /** [artworkDownloadsChanged] starts or stops the download, once the switch is stored. */
    fun setArtworkDownloadsEnabled(enabled: Boolean): PlaybackSettingsUiState =
        written {
            store.setArtworkDownloadsEnabled(enabled)
            artworkDownloadsChanged(enabled)
        }

    /** Main thread only: adds the device's bands to settings the lane answered. */
    fun present(state: PlaybackSettingsUiState): PlaybackSettingsUiState =
        state.withEqualizerSnapshot(equalizerSnapshot())

    private fun written(write: () -> Unit): PlaybackSettingsUiState {
        write()
        settingsChanged()
        return load()
    }
}
