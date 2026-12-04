package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidColorScheme

/**
 * The equalizer screen keeps a draft of the bands while one is dragged. Once every
 * write has settled the draft has nothing left to say: the thumb shows what is
 * stored, even when the last write failed and the stored value never moved, so
 * the stored bands the host republishes are value-equal to the ones before.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w500dp-h1000dp")
class EqualizerDraftSettlesTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val lane = HeldLane()
    private val host = PlaybackSettingsHost(lane)

    /** Makes the write that runs while it is set fail, as the library would. */
    private var failing = false

    private fun stored(gain: Float = STORED_GAIN) = PlaybackSettingsUiState(
        equalizerEnabled = true,
        gaplessEnabled = true,
        equalizerBands = listOf(EqualizerBandUi(125.0, gain.toDouble(), -12.0, 12.0)),
    )

    @Test
    fun theThumbReturnsToTheStoredValueWhenTheLastWriteFailsAndEverythingSettles() {
        showScreen()
        openBandEditor()

        drag(DRAGGED_GAIN)
        compose.runOnIdle { finishNextFailing() }

        compose.onNodeWithText("Could not save playback settings: disk full").assertIsDisplayed()
        assertEquals(STORED_GAIN, thumb(), 0.0f)
    }

    @Test
    fun theThumbReturnsToTheStoredValueAfterALaterRefreshOfEqualBands() {
        showScreen()
        openBandEditor()
        drag(DRAGGED_GAIN)
        compose.runOnIdle { finishNextFailing() }

        compose.runOnIdle {
            host.replace("refresh") { stored() }
            lane.finishNext()
        }

        assertEquals(STORED_GAIN, thumb(), 0.0f)
    }

    @Test
    fun aSuccessfulLastWriteKeepsTheDraftWhileTheDeviceBandsStillShowTheOldCurve() {
        showScreen()
        openBandEditor()
        drag(DRAGGED_GAIN)

        // The answer's bands come from the device, which the playing service
        // updates a moment later: they still equal the ones from before the drag.
        compose.runOnIdle { lane.finishNext() }

        assertEquals(DRAGGED_GAIN, thumb(), 0.0f)
    }

    @Test
    fun anErrorWhileANewerWriteIsStillOutstandingKeepsTheDraft() {
        showScreen()
        openBandEditor()
        drag(DRAGGED_GAIN)
        compose.runOnIdle {
            failing = true
            lane.startAt(0)
            failing = false
        }
        drag(NEWER_GAIN)

        compose.runOnIdle { lane.finishNext() }

        compose.onNodeWithText("Could not save playback settings: disk full").assertIsDisplayed()
        assertEquals("the newer value is still being written", NEWER_GAIN, thumb(), 0.0f)
        compose.runOnIdle { lane.finishNext() }
    }

    private fun finishNextFailing() {
        failing = true
        lane.finishNext()
        failing = false
    }

    private fun drag(gain: Float) {
        compose.onNodeWithContentDescription("125 Hz equalizer band")
            .performSemanticsAction(SemanticsActions.SetProgress) { it(gain) }
    }

    private fun thumb(): Float = compose.onNodeWithContentDescription("125 Hz equalizer band")
        .fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo].current

    private fun openBandEditor() {
        compose.onNodeWithText("Adjust bands manually").performClick()
        compose.onNodeWithText("Edit equalizer").performClick()
        compose.onNodeWithText("Continue").performClick()
    }

    private fun showScreen() {
        host.replace("load") { stored() }
        lane.finishNext()
        val theme = MobileThemeSelection(
            palette = MobileTheme.NOCTURNE,
            colorScheme = AndroidColorScheme.SYSTEM,
            dynamicAvailable = false,
        )
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                PlaybackSettingsScreen(
                    state = host.state ?: error("settings are not loaded"),
                    draftResetKey = host.failedSettled,
                    themeSelection = theme,
                    close = {},
                    setEqualizerEnabled = {},
                    replaceEqualizerCurve = { points ->
                        host.saveLatest(CURVE) {
                            check(points.isNotEmpty())
                            if (failing) error("disk full")
                            stored()
                        }
                    },
                    setGaplessEnabled = {},
                    selectTheme = {},
                )
            }
        }
    }

    private companion object {
        const val STORED_GAIN = -2.0f
        const val DRAGGED_GAIN = 6f
        const val NEWER_GAIN = 8f
        val CURVE = Any()
    }
}
