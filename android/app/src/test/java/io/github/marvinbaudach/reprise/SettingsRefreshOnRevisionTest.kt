package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidColorScheme

private const val WAIT_MS = 5_000L

/**
 * A settings write can land after the screen that asked for it was replaced.
 * The service then announces the change through the playback settings
 * revision, and the visible settings, however new the screen, have to read
 * what is stored again.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w500dp-h1000dp")
class SettingsRefreshOnRevisionTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Volatile
    private var stored = PlaybackSettingsUiState(false, true, emptyList())
    private var revision by mutableLongStateOf(0L)

    @Test
    fun aRevisionAfterTheScreenOpenedShowsWhatIsStoredNow() {
        val browse = LibraryScreenState.Browse(
            titles = LibraryWindow(total = 0, rows = emptyList(), hasMore = false),
            artists = LibraryWindow.empty(),
        )
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                BrowseScreen(
                    state = browse,
                    playback = PlaybackUiState().libraryPlayback(),
                    playbackSettingsRevision = revision,
                    chooseFolder = {},
                    rescan = {},
                    themeSelection = theme,
                    selectTheme = {},
                    searchTitles = { _, _ -> browse.titles },
                    listArtists = { browse.artists },
                    openAlbum = { error("Album navigation is outside this test") },
                    listAlbumTracks = { _, _ -> LibraryWindow.empty() },
                    loadTrack = { _, deliver -> deliver(null) },
                    playTracks = { _, _ -> },
                    loadPlaybackSettings = { stored },
                    setEqualizerEnabled = { stored },
                    replaceEqualizerCurve = { stored },
                    setGaplessEnabled = { stored },
                )
            }
        }
        compose.onNodeWithContentDescription("Library actions").performClick()
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.waitUntil(WAIT_MS) {
            compose.onAllNodesWithText("Gapless playback").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Gapless playback").assertIsOn()

        // The write the replaced screen had parked lands now.
        stored = stored.copy(gaplessEnabled = false)
        revision += 1L

        compose.waitUntil(WAIT_MS) {
            runCatching { compose.onNodeWithText("Gapless playback").assertIsOff() }.isSuccess
        }
    }

    private companion object {
        val theme = MobileThemeSelection(
            palette = MobileTheme.NOCTURNE,
            colorScheme = AndroidColorScheme.SYSTEM,
            dynamicAvailable = false,
        )
    }
}
