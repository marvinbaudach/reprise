package io.github.marvinbaudach.reprise

import java.util.Collections
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidEqualizerBand
import uniffi.reprise_android_ffi.AndroidEqualizerPoint
import uniffi.reprise_android_ffi.AndroidEqualizerSnapshot
import uniffi.reprise_android_ffi.AndroidPlaybackSettings
import uniffi.reprise_android_ffi.AndroidReplayGainMode
import uniffi.reprise_android_ffi.MusicLibrary
import uniffi.reprise_android_ffi.NoHandle

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class PlaybackSettingsAccessTest {
    private val events = Collections.synchronizedList(mutableListOf<String>())
    private val snapshot = AndroidEqualizerSnapshot(
        enabled = true,
        available = true,
        bands = listOf(AndroidEqualizerBand(60.0, 2.5, -12.0, 12.0)),
    )

    private val access = PlaybackSettingsAccess(
        store = FakeStore(events),
        presets = emptyList(),
        settingsChanged = { events += "changed" },
        equalizerSnapshot = {
            events += "snapshot"
            snapshot
        },
        artworkDownloadsChanged = { enabled -> events += "artwork-$enabled" },
    )

    @Test
    fun net_4f_theArtworkSwitchActsOnTheDownloadOnlyOnceStored() {
        access.setArtworkDownloadsEnabled(false)

        assertEquals(
            listOf("set-artwork-false", "artwork-false", "changed", "read"),
            events.toList(),
        )
    }

    @Test
    fun aWriteIsAnnouncedOnceStoredAndBeforeTheStoredStateIsRead() {
        val state = access.setGaplessEnabled(false)

        // The announcement is the process-wide signal the service and the
        // screen react to; it rides on the write, not on who is bound.
        assertEquals(listOf("set-gapless-false", "changed", "read"), events.toList())
        assertEquals(emptyList<EqualizerBandUi>(), state.equalizerBands)
    }

    @Test
    fun aFailedWriteIsNotAnnounced() {
        val failing = PlaybackSettingsAccess(
            store = object : PlaybackSettingsStore by FakeStore(events) {
                override fun setGaplessEnabled(enabled: Boolean) = error("disk full")
            },
            presets = emptyList(),
            settingsChanged = { events += "changed" },
            equalizerSnapshot = { null },
        )

        assertThrows(IllegalStateException::class.java) { failing.setGaplessEnabled(false) }

        assertEquals(emptyList<String>(), events.toList())
    }

    @Test
    fun presentingAddsTheDeviceBandsAndTouchesNothingElse() {
        val stored = access.load()
        events.clear()

        val shown = access.present(stored)

        assertEquals(listOf("snapshot"), events.toList())
        assertEquals(
            listOf(EqualizerBandUi(60.0, 2.5, -12.0, 12.0)),
            shown.equalizerBands,
        )
    }

    @Test
    fun theCurveIsHandedToTheStoreAsLibraryPoints() {
        access.replaceEqualizerCurve(listOf(EqualizerCurvePoint(1_000.0, 4.0)))

        assertEquals(listOf("curve-1000.0:4.0", "changed", "read"), events.toList())
    }

    @Test
    fun theLibraryStoreRefusesToRunOnTheMainThread() {
        val store = AndroidPlaybackSettingsStore(RecordingSettingsLibrary())

        assertThrows(IllegalStateException::class.java) { store.setGaplessEnabled(true) }
        assertThrows(IllegalStateException::class.java) { store.setEqualizerEnabled(true) }
        assertThrows(IllegalStateException::class.java) {
            store.replaceEqualizerCurve(emptyList())
        }
        assertThrows(IllegalStateException::class.java) {
            store.setReplayGainMode(AndroidReplayGainMode.OFF)
        }
        assertThrows(IllegalStateException::class.java) {
            store.setVolumeKeySkipGestureEnabled(false)
        }
        assertThrows(IllegalStateException::class.java) {
            store.setArtworkDownloadsEnabled(false)
        }
        assertThrows(IllegalStateException::class.java) { store.read() }
    }

    @Test
    fun theLibraryStoreWritesFromTheLane() {
        val library = RecordingSettingsLibrary()
        val store = AndroidPlaybackSettingsStore(library)
        val done = java.util.concurrent.CountDownLatch(1)

        Thread {
            store.setGaplessEnabled(false)
            done.countDown()
        }.start()

        assertEquals(true, done.await(5, java.util.concurrent.TimeUnit.SECONDS))
        assertFalse(library.gapless.single())
    }
}

private class FakeStore(private val events: MutableList<String>) : PlaybackSettingsStore {
    override fun read(): AndroidPlaybackSettings {
        events += "read"
        return AndroidPlaybackSettings(
            equalizerEnabled = false,
            equalizerCurve = emptyList(),
            gaplessEnabled = true,
            volumeKeySkipGestureEnabled = true,
            replayGainMode = AndroidReplayGainMode.TRACK,
            artworkDownloadsEnabled = true,
        )
    }

    override fun setEqualizerEnabled(enabled: Boolean) {
        events += "set-equalizer-$enabled"
    }

    override fun replaceEqualizerCurve(points: List<AndroidEqualizerPoint>) {
        events += "curve-" + points.joinToString { "${it.frequencyHz}:${it.gainDb}" }
    }

    override fun setGaplessEnabled(enabled: Boolean) {
        events += "set-gapless-$enabled"
    }

    override fun setReplayGainMode(mode: AndroidReplayGainMode) {
        events += "set-replay-gain-$mode"
    }

    override fun setVolumeKeySkipGestureEnabled(enabled: Boolean) {
        events += "set-volume-key-$enabled"
    }

    override fun setArtworkDownloadsEnabled(enabled: Boolean) {
        events += "set-artwork-$enabled"
    }
}

private class RecordingSettingsLibrary : MusicLibrary(NoHandle) {
    val gapless = Collections.synchronizedList(mutableListOf<Boolean>())

    override fun setGaplessEnabled(enabled: Boolean) {
        gapless += enabled
    }
}
