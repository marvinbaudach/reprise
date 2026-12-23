package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidColorScheme
import uniffi.reprise_android_ffi.AndroidPlaybackState

/** The song skip on a session restored after a cold start, before and after Play. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w500dp-h1000dp")
class NowPlayingSkipAfterRestoreTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val playback = mutableStateOf(restoredPlayback())

    @Test
    fun a_swipe_before_the_first_play_skips_to_the_next_restored_song() {
        val controls = RestoredQueueControls()
        show(controls)

        swipeToNext()

        assertEquals(1, controls.nextCalls)
    }

    @Test
    fun a_swipe_after_starting_the_restored_song_skips_to_the_next_one() {
        val controls = RestoredQueueControls()
        show(controls)
        compose.runOnUiThread {
            controls.currentLoaded = true
            playback.value = restoredPlayback().copy(state = AndroidPlaybackState.PLAYING)
        }
        compose.waitForIdle()

        swipeToNext()

        assertEquals(1, controls.nextCalls)
    }

    @Test
    fun the_next_button_skips_before_the_first_play() {
        val controls = RestoredQueueControls()
        show(controls)

        compose.onNodeWithContentDescription("Next track").performClick()
        compose.waitForIdle()

        assertEquals(1, controls.nextCalls)
    }

    @Test
    fun play_8b_a_swipe_on_the_last_restored_song_skips_nowhere() {
        val controls = RestoredQueueControls(queue = listOf(RESTORED_ID))
        show(controls)

        swipeToNext()

        assertEquals(0, controls.nextCalls)
    }

    private fun swipeToNext() {
        compose.onNodeWithTag("now-playing-gestures").performTouchInput {
            down(Offset(width * 0.75f, height * 0.3f))
            moveTo(Offset(width * 0.35f, height * 0.3f))
            up()
        }
        compose.waitForIdle()
    }

    private fun show(controls: PlaybackControls) {
        val theme = MobileThemeSelection(
            palette = MobileTheme.NOCTURNE,
            colorScheme = AndroidColorScheme.SYSTEM,
            dynamicAvailable = false,
        )
        compose.setContent {
            RepriseTheme(theme, darkPalette = true) {
                androidx.compose.runtime.CompositionLocalProvider(
                    LocalPlaybackControls provides controls,
                ) {
                    NowPlayingSheet(
                        track = restoredTrack(RESTORED_ID),
                        playback = playback.value,
                        surfaceLayout = SurfaceLayout.STACKED,
                        close = {},
                    )
                }
            }
        }
        compose.waitForIdle()
    }
}

private const val RESTORED_ID = 830L

/**
 * Answers the queue window the way the Core does (`upcoming_tracks`): offset 0
 * is the current row until it is loaded, and the row after it from then on.
 */
private class RestoredQueueControls(
    private val queue: List<Long> = listOf(RESTORED_ID, 831, 832, 833),
) : PlaybackControls by DisconnectedPlaybackControls {
    var currentLoaded = false
    var nextCalls = 0
        private set

    override fun next() {
        nextCalls += 1
    }

    override fun loadUpcomingTracks(
        window: LibraryWindowRange,
        report: (Result<LibraryWindow<LibraryTrack>>) -> Unit,
    ) {
        val start = queue.indexOf(RESTORED_ID) + (if (currentLoaded) 1 else 0) + window.offset.toInt()
        val end = (start + window.limit.toInt()).coerceIn(0, queue.size)
        val rows = queue.subList(start.coerceIn(0, end), end).map(::restoredTrack)
        val total = queue.size.toLong()
        report(Result.success(LibraryWindow(rows = rows, total = total, hasMore = end < queue.size)))
    }
}

private fun restoredPlayback() = PlaybackUiState(
    ready = true,
    state = AndroidPlaybackState.PAUSED,
    currentIndex = 0,
    currentTrackId = RESTORED_ID,
    currentTrackUri = "content://provider/document/$RESTORED_ID.flac",
    positionMs = 20_000,
    durationMs = 100_000,
)

private fun restoredTrack(id: Long) = LibraryTrack(
    id = id,
    uri = "content://provider/document/$id.flac",
    title = "Song $id",
    artist = "Artist",
    album = "Album",
    durationMs = 100_000,
    playCount = 0,
    rating = 0,
)
