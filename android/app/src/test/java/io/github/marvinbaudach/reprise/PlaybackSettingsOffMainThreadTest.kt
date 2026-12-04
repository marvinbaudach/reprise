package io.github.marvinbaudach.reprise

import android.os.Looper
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicReference
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidReplayGainMode

private const val WAIT_MS = 5_000L

/**
 * The playback settings are persisted through the shared library, and a write
 * there can park behind a folder scan. Every read and write must therefore run
 * on the library lane, and the switches must still show the stored answer.
 */
@RunWith(RobolectricTestRunner::class)
@Config(
    sdk = [36],
    qualifiers = "w412dp-h916dp-port",
    application = PlaybackSettingsThreadsApplication::class,
)
class PlaybackSettingsOffMainThreadTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val application: PlaybackSettingsThreadsApplication
        get() = RuntimeEnvironment.getApplication() as PlaybackSettingsThreadsApplication

    @After
    fun releaseTheService() {
        // A failed assertion must not leave the parked setter on its lane thread.
        application.gaplessGate?.countDown()
        application.releaseService()
    }

    @Test
    fun theSettingsReadAndEveryWriteRunOffTheMainThread() {
        openAudioSettings()
        val mainThread = Looper.getMainLooper().thread

        compose.onNodeWithText("Gapless playback").performClick()
        compose.onNode(isToggleable() and hasText("Equalizer")).performClick()
        compose.onNodeWithText("Skip tracks with the volume keys").performClick()
        compose.onNodeWithText("Per Track").performClick()
        compose.onNodeWithText("Off").performClick()
        compose.onNodeWithContentDescription("Choose equalizer preset").performClick()
        compose.onNodeWithText("Flat").performClick()
        compose.waitUntil(WAIT_MS) { application.everyWriteHasRun() }

        assertNotSame(mainThread, application.loadThread.get())
        assertNotSame(mainThread, application.gaplessThread.get())
        assertNotSame(mainThread, application.equalizerThread.get())
        assertNotSame(mainThread, application.volumeKeyThread.get())
        assertNotSame(mainThread, application.replayGainThread.get())
        assertNotSame(mainThread, application.curveThread.get())
    }

    @Test
    fun aSwitchShowsTheValueTheStoreAnswersAfterTheWrite() {
        openAudioSettings()
        compose.onNodeWithText("Gapless playback").assertIsOn()

        compose.onNodeWithText("Gapless playback").performClick()

        compose.waitUntil(WAIT_MS) { !application.stored.gaplessEnabled }
        compose.waitUntil(WAIT_MS) {
            runCatching { compose.onNodeWithText("Gapless playback").assertIsOff() }.isSuccess
        }
    }

    @Test
    fun theStoredValueSurvivesARotation() {
        openAudioSettings()
        compose.onNodeWithText("Gapless playback").performClick()
        compose.waitUntil(WAIT_MS) {
            runCatching { compose.onNodeWithText("Gapless playback").assertIsOff() }.isSuccess
        }

        compose.activityRule.scenario.recreate()

        compose.waitUntil(WAIT_MS) {
            compose.onAllNodesWithText("Gapless playback").fetchSemanticsNodes().isNotEmpty()
        }
        compose.waitUntil(WAIT_MS) {
            runCatching { compose.onNodeWithText("Gapless playback").assertIsOff() }.isSuccess
        }
        assertEquals(false, application.stored.gaplessEnabled)
        assertNotNull(application.loadThread.get())
    }

    /**
     * The write is parked behind a scan while the screen is replaced, then
     * lands. The new screen read the old value, and only the announcement of
     * the landed write, through the service, can make it read again.
     */
    @Test
    fun aWriteThatLandsAfterARotationReachesTheNewScreen() {
        openAudioSettings()
        val scan = CountDownLatch(1)
        application.gaplessGate = scan
        compose.onNodeWithText("Gapless playback").performClick()
        compose.waitUntil(WAIT_MS) { application.gaplessThread.get() != null }

        compose.activityRule.scenario.recreate()

        compose.waitUntil(WAIT_MS) {
            compose.onAllNodesWithText("Gapless playback").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Gapless playback").assertIsOn()
        scan.countDown()

        compose.waitUntil(WAIT_MS) {
            runCatching { compose.onNodeWithText("Gapless playback").assertIsOff() }.isSuccess
        }
        assertEquals(false, application.stored.gaplessEnabled)
    }

    private fun openAudioSettings() {
        compose.onNodeWithContentDescription("Library actions").performClick()
        compose.onNodeWithText("Settings").performClick()
        compose.waitUntil(WAIT_MS) {
            compose.onAllNodesWithText("Audio").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.waitUntil(WAIT_MS) {
            compose.onAllNodesWithText("Gapless playback").fetchSemanticsNodes().isNotEmpty()
        }
    }
}

internal class PlaybackSettingsThreadsApplication : ConfigurationTestApplication() {
    /** Holds the gapless write, as a folder scan holding the library writer would. */
    @Volatile
    var gaplessGate: CountDownLatch? = null

    val loadThread = AtomicReference<Thread>()
    val gaplessThread = AtomicReference<Thread>()
    val equalizerThread = AtomicReference<Thread>()
    val volumeKeyThread = AtomicReference<Thread>()
    val replayGainThread = AtomicReference<Thread>()
    val curveThread = AtomicReference<Thread>()

    private val presets = listOf(
        EqualizerPresetUi("Flat", listOf(EqualizerCurvePoint(1_000.0, 0.0))),
    )

    /** What the library would hold; a write the fake accepts is a write it keeps. */
    @Volatile
    var stored = PlaybackSettingsUiState(
        equalizerEnabled = false,
        gaplessEnabled = true,
        equalizerBands = emptyList(),
        equalizerCurve = listOf(EqualizerCurvePoint(1_000.0, 3.0)),
        equalizerPresets = presets,
        replayGainMode = AndroidReplayGainMode.TRACK,
    )

    fun everyWriteHasRun(): Boolean = listOf(
        gaplessThread,
        equalizerThread,
        volumeKeyThread,
        replayGainThread,
        curveThread,
    ).all { it.get() != null }

    override fun mainActivitySurface(): MainActivitySurfaceDependencies {
        val dependencies = super.mainActivitySurface()
        return dependencies.copy(
            loadPlaybackSettings = {
                loadThread.set(Thread.currentThread())
                stored
            },
            setGaplessEnabled = { enabled ->
                gaplessThread.set(Thread.currentThread())
                // No timeout: a deadline counted from before the rotation races the
                // two seconds the old activity's teardown holds the main thread.
                gaplessGate?.await()
                stored = stored.copy(gaplessEnabled = enabled)
                // What the real setter does once the library has stored a write.
                playbackSettingsChanges().announce()
                stored
            },
            setEqualizerEnabled = { enabled ->
                equalizerThread.set(Thread.currentThread())
                stored = stored.copy(equalizerEnabled = enabled)
                stored
            },
            setVolumeKeySkipGestureEnabled = { enabled ->
                volumeKeyThread.set(Thread.currentThread())
                stored = stored.copy(volumeKeySkipGestureEnabled = enabled)
                stored
            },
            setReplayGainMode = { mode ->
                replayGainThread.set(Thread.currentThread())
                stored = stored.copy(replayGainMode = mode)
                stored
            },
            replaceEqualizerCurve = { points ->
                curveThread.set(Thread.currentThread())
                stored = stored.copy(equalizerCurve = points)
                stored
            },
        )
    }
}
