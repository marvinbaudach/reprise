package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidColorScheme

/**
 * What TalkBack says for an equalizer band: the gain the visible label shows,
 * not the slider's position as a percentage.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w412dp-h916dp-port")
class EqualizerBandSemanticsTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val theme = MobileThemeSelection(
        palette = MobileTheme.NOCTURNE,
        colorScheme = AndroidColorScheme.SYSTEM,
        dynamicAvailable = false,
    )

    private fun showBands() {
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                PlaybackSettingsScreen(
                    state = PlaybackSettingsUiState(
                        equalizerEnabled = true,
                        gaplessEnabled = true,
                        equalizerBands = listOf(
                            EqualizerBandUi(125.0, -2.0, -12.0, 12.0),
                            EqualizerBandUi(1_000.0, 1.5, -12.0, 12.0),
                        ),
                    ),
                    themeSelection = theme,
                    close = {},
                    setEqualizerEnabled = {},
                    replaceEqualizerCurve = {},
                    setGaplessEnabled = {},
                    selectTheme = {},
                )
            }
        }
        compose.onNodeWithText("Adjust bands manually").performClick()
    }

    private fun assertAnnounces(band: String, gain: String) {
        compose.onNodeWithContentDescription(band).assert(
            SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, gain),
        )
    }

    @Test
    fun aBandThatIsNotYetUnlockedAnnouncesItsGain() {
        showBands()

        assertAnnounces("125 Hz equalizer band", "-2.0 dB")
        assertAnnounces("1 kHz equalizer band", "+1.5 dB")
        compose.onNodeWithText("-2.0 dB").assertTextEquals("-2.0 dB")
    }

    @Test
    fun theAnnouncedGainFollowsTheSlider() {
        showBands()
        compose.onNodeWithText("Edit equalizer").performClick()
        compose.onNodeWithText("Continue").performClick()

        compose.onNodeWithContentDescription("125 Hz equalizer band")
            .performSemanticsAction(SemanticsActions.SetProgress) { setProgress ->
                setProgress(3f)
            }

        assertAnnounces("125 Hz equalizer band", "+3.0 dB")
        compose.onNodeWithText("+3.0 dB").assertTextEquals("+3.0 dB")
    }
}
