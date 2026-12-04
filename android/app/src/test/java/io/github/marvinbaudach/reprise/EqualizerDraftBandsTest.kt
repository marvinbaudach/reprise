package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
 * While a band is dragged the screen keeps its own draft of the bands, because
 * the stored answer only arrives after the write. An error that is published
 * meanwhile, for instance from an earlier write that failed, must not throw the
 * draft away: a newer write is still pending for exactly that position.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w500dp-h1000dp")
class EqualizerDraftBandsTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private var state by mutableStateOf(
        PlaybackSettingsUiState(
            equalizerEnabled = true,
            gaplessEnabled = true,
            equalizerBands = listOf(EqualizerBandUi(125.0, -2.0, -12.0, 12.0)),
        ),
    )
    private val written = mutableListOf<List<EqualizerCurvePoint>>()

    @Test
    fun aFailurePublishedMidDragKeepsTheDraftAndShowsTheError() {
        showScreen()
        compose.onNodeWithText("Adjust bands manually").performClick()
        compose.onNodeWithText("Edit equalizer").performClick()
        compose.onNodeWithText("Continue").performClick()
        band().performSemanticsAction(SemanticsActions.SetProgress) { it(DRAGGED_GAIN) }
        assertEquals(DRAGGED_GAIN.toDouble(), written.last().single().gainDb, 0.0)

        compose.runOnIdle {
            state = state.copy(error = "Could not save playback settings: disk full")
        }

        compose.onNodeWithText("Could not save playback settings: disk full").assertIsDisplayed()
        val shown = band().fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]
        assertEquals(DRAGGED_GAIN, shown.current, 0.0f)
    }

    private fun band() = compose.onNodeWithContentDescription("125 Hz equalizer band")

    private fun showScreen() {
        val theme = MobileThemeSelection(
            palette = MobileTheme.NOCTURNE,
            colorScheme = AndroidColorScheme.SYSTEM,
            dynamicAvailable = false,
        )
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                PlaybackSettingsScreen(
                    state = state,
                    themeSelection = theme,
                    close = {},
                    setEqualizerEnabled = {},
                    replaceEqualizerCurve = { points -> written += points },
                    setGaplessEnabled = {},
                    selectTheme = {},
                )
            }
        }
    }

    private companion object {
        const val DRAGGED_GAIN = 6f
    }
}
