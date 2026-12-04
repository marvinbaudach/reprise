package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidColorScheme
import uniffi.reprise_android_ffi.AndroidPlaybackState

/**
 * What TalkBack is told about the controls that a sighted user reads off the
 * screen: where the seek head is, and that a tappable header row is a button.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w412dp-h916dp-port")
class ControlSemanticsTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    // Built here and handed in: a view model made inside a composable is a
    // lint error, and the slider only needs one to exist.
    private val surfaceState = MobileSurfaceViewModel()

    private val theme = MobileThemeSelection(
        palette = MobileTheme.NOCTURNE,
        colorScheme = AndroidColorScheme.SYSTEM,
        dynamicAvailable = false,
    )

    @Test
    fun theSeekSliderAnnouncesItsPositionAndTheTrackDuration() {
        showSeekSlider(positionMs = 65_000, durationMs = 225_000)

        compose.onNodeWithTag("now-playing-seek")
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.StateDescription,
                    "1:05 of 3:45",
                ),
            )
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.ContentDescription,
                    listOf("Seek"),
                ),
            )
    }

    @Test
    fun theSeekSliderAnnouncementFollowsThePlaybackPosition() {
        val playback = androidx.compose.runtime.mutableStateOf(
            seekPlayback(positionMs = 65_000, durationMs = 225_000),
        )
        compose.setContent { SeekSliderContent(playback.value) }

        compose.runOnIdle {
            playback.value = playback.value.copy(positionMs = 130_000)
        }

        compose.onNodeWithTag("now-playing-seek")
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.StateDescription,
                    "2:10 of 3:45",
                ),
            )
    }

    @Test
    fun theSeekSliderAnnouncesTheTrackDurationWhileThePlayerHasNotReportedOne() {
        // The visible remaining label falls back to the track's own duration
        // until the player reports one; TalkBack has to say the same.
        val playback = seekPlayback(positionMs = 0, durationMs = 0)
        compose.setContent { SeekSliderContent(playback, trackDurationMs = 225_000) }

        compose.onNodeWithTag("now-playing-remaining")
            .assertTextEquals(remainingLabel(0, 0, 225_000))
        compose.onNodeWithTag("now-playing-seek")
            .assert(
                SemanticsMatcher.expectValue(
                    SemanticsProperties.StateDescription,
                    "0:00 of 3:45",
                ),
            )
    }

    @Test
    fun theArtistBackRowIsAButton() {
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                ArtistDetailTitleRow(
                    artist = LibraryArtist("Artist", 2, 1, "content://artist"),
                    closeArtist = {},
                    scrolled = false,
                    withMenu = false,
                )
            }
        }

        compose.onNodeWithContentDescription("Back to artists")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
    }

    @Test
    fun theAlbumBackRowIsAButton() {
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                AlbumDetailHeader(
                    album = LibraryAlbum(
                        title = "Album",
                        artist = "Artist",
                        representativeUri = "content://album",
                        trackCount = 3,
                        year = null,
                        totalDurationMs = 600_000,
                    ),
                    closeAlbum = {},
                )
            }
        }

        compose.onNodeWithContentDescription("Back")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
    }

    private fun showSeekSlider(positionMs: Long, durationMs: Long) {
        val playback = seekPlayback(positionMs, durationMs)
        compose.setContent { SeekSliderContent(playback) }
    }

    @androidx.compose.runtime.Composable
    private fun SeekSliderContent(
        playback: PlaybackUiState,
        trackDurationMs: Long = playback.durationMs,
    ) {
        RepriseTheme(theme, darkPalette = true) {
            CompositionLocalProvider(LocalPlaybackControls provides DisconnectedPlaybackControls) {
                SpectralSeekSlider(
                    trackId = SEEK_TRACK_ID,
                    trackDurationMs = trackDurationMs,
                    playback = playback,
                    surfaceState = surfaceState,
                )
            }
        }
    }

    private fun seekPlayback(positionMs: Long, durationMs: Long) = PlaybackUiState(
        ready = true,
        state = AndroidPlaybackState.PAUSED,
        currentIndex = 0,
        currentTrackId = SEEK_TRACK_ID,
        currentTrackUri = "content://provider/document/song.flac",
        positionMs = positionMs,
        durationMs = durationMs,
    )

    private companion object {
        const val SEEK_TRACK_ID = 830L
    }
}
