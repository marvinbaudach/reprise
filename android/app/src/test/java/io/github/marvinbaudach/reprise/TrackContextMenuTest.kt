package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidRepeatMode
import uniffi.reprise_android_ffi.AndroidTrashFailure
import uniffi.reprise_android_ffi.AndroidTrashReport

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w412dp-h916dp-port")
class TrackContextMenuTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val harness = DeletionHarness()

    private companion object {
        const val MOVE_UP_LABEL = "Move up"
        const val MOVE_DOWN_LABEL = "Move down"
    }

    @Test
    fun longPressingATitleRowCanEnqueueItWithoutStartingPlayback() {
        val controls = RecordingContextMenuControls()
        var playCount = 0
        val track = configurationTestTrack(41, "Menu Song")

        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalPlaybackControls provides controls) {
                    TrackRows(
                        surfaceLayout = SurfaceLayout.STACKED,
                        surfaceState = MobileSurfaceViewModel(),
                        listKey = LibraryListKey.TITLES,
                        tracks = LibraryWindow(total = 1, rows = listOf(track), hasMore = false),
                        playback = PlaybackUiState().libraryPlayback(),
                        lastRequestedOffset = null,
                        play = { playCount += 1 },
                        loadMore = {},
                    )
                }
            }
        }

        compose.onNodeWithTag("library-track-row-41").performTouchInput { longClick() }
        compose.onNodeWithText("Play next").performClick()
        compose.waitUntil(AWAIT_TIMEOUT_MS) { controls.queuedNext.isNotEmpty() }

        assertEquals(listOf(listOf(41L)), controls.queuedNext)
        assertEquals(0, playCount)
    }

    @Test
    fun deletingHidesTheRowAtOnceAndUndoLeavesTheTrackUntouched() {
        val controls = RecordingContextMenuControls()
        val track = configurationTestTrack(41, "Menu Song")
        composeTitleRow(track, controls)

        openTitleMenu(track.id)
        compose.onNodeWithText("Delete from device…").performClick()
        compose.awaitText("1 track will be deleted")
        compose.onNodeWithText("Undo").assertIsDisplayed()
        compose.onNodeWithTag("library-track-row-41").assertDoesNotExist()
        assertEquals(emptyList<List<Long>>(), controls.deleted)

        compose.onNodeWithText("Undo").performClick()
        compose.waitUntil(AWAIT_TIMEOUT_MS) {
            compose.onAllNodesWithTag("library-track-row-41").fetchSemanticsNodes().isNotEmpty()
        }
        compose.runOnIdle { harness.passTheWindow() }
        assertEquals(emptyList<List<Long>>(), controls.deleted)

        openTitleMenu(track.id)
        compose.onNodeWithText("Delete from device…").performClick()
        compose.awaitText("1 track will be deleted")
        compose.runOnIdle { harness.passTheWindow() }
        compose.waitUntil(AWAIT_TIMEOUT_MS) { controls.deleted.isNotEmpty() }
        assertEquals(listOf(listOf(41L)), controls.deleted)
    }

    @Test
    fun longPressingAnAlbumPlaysEveryUnwindowedIdInOrder() {
        val controls = RecordingContextMenuControls()
        val album = LibraryAlbum(
            title = "Whole Album",
            artist = "Album Artist",
            representativeUri = "content://albums/whole",
            trackCount = 3,
            year = 2026,
            totalDurationMs = 360_000,
        )
        val otherAlbum = album.copy(
            title = "Other Album",
            representativeUri = "content://albums/other",
        )
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(
                    LocalPlaybackControls provides controls,
                    LocalAlbumTrackIds provides { selected ->
                        if (selected == album) listOf(9L, 7L, 5L) else listOf(4L)
                    },
                ) {
                    ArtistsTab(
                        surfaceLayout = SurfaceLayout.STACKED,
                        surfaceState = MobileSurfaceViewModel(),
                        artists = LibraryWindow.empty(),
                        searchText = "",
                        selectedArtist = ArtistTrackList(
                            artist = LibraryArtist("Album Artist", 4, 2, "content://artist"),
                            albums = LibraryWindow(2, listOf(album, otherAlbum), false),
                        ),
                        playback = PlaybackUiState().libraryPlayback(),
                        openArtist = {},
                        openAlbum = {},
                        closeArtist = {},
                        play = {},
                        lastRequestedOffset = null,
                        artistRequestedOffset = null,
                        loadMoreArtists = {},
                        loadMoreArtistTracks = {},
                    )
                }
            }
        }

        compose.onNodeWithText("Whole Album").performTouchInput { longClick() }
        compose.onNode(
            hasText("Play") and hasAnyAncestor(hasTestTag("library-track-context-menu")),
        ).performClick()
        compose.waitUntil(AWAIT_TIMEOUT_MS) { controls.playedIds != null }

        assertEquals(listOf(9L, 7L, 5L), controls.playedIds)
        assertEquals(0, controls.playedStartIndex)
    }

    @Test
    fun theQueueMenuLeavesReorderingToTheDragHandle() {
        // "Move up"/"Move down" used to sit here, one slot per tap. The handle
        // beside the row now owns reordering outright, so the menu keeps only
        // what a drag cannot say: play this row now, or take it out.
        val tracks = listOf(
            configurationTestTrack(41, "Queued One"),
            configurationTestTrack(42, "Queued Two"),
        )
        val controls = RecordingContextMenuControls(tracks)
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalPlaybackControls provides controls) {
                    NowPlayingQueuePage(
                        PlaybackUiState().libraryPlayback(),
                        MobileSurfaceViewModel(),
                        SurfaceLayout.STACKED,
                    )
                }
            }
        }

        compose.onNodeWithTag("queue-track-row-41").performTouchInput { longClick() }
        compose.onNodeWithText("Play now").assertIsDisplayed()
        compose.onNodeWithText("Remove from queue").assertIsDisplayed()
        compose.onNodeWithText("Move up").assertDoesNotExist()
        compose.onNodeWithText("Move down").assertDoesNotExist()
        compose.onNodeWithTag("queue-drag-handle-41", useUnmergedTree = true).assertExists()

        assertEquals(emptyList<Triple<Int, Long, Int>>(), controls.moved)
    }

    @Test
    fun talkBackCanMoveAQueueRowWithoutADrag() {
        // ACC-8: the handle is the gesture, and a screen reader cannot make it.
        // The same move is a custom action on the row — offered nowhere on
        // screen, so the drag stays the one visible way to reorder. The ends of
        // the queue only carry the action they have room for.
        val tracks = listOf(
            configurationTestTrack(41, "Queued One"),
            configurationTestTrack(42, "Queued Two"),
        )
        val controls = RecordingContextMenuControls(tracks)
        // Built here rather than inside setContent: lint reads a view model
        // constructed in a composable as a leak, and the file's baseline has no
        // room for one more.
        val surfaceState = MobileSurfaceViewModel()
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalPlaybackControls provides controls) {
                    NowPlayingQueuePage(
                        PlaybackUiState().libraryPlayback(),
                        surfaceState,
                        SurfaceLayout.STACKED,
                    )
                }
            }
        }

        assertEquals(listOf(MOVE_DOWN_LABEL), reorderActionLabels(41))
        assertEquals(listOf(MOVE_UP_LABEL), reorderActionLabels(42))
        compose.onAllNodesWithText(MOVE_UP_LABEL).assertCountEquals(0)
        compose.onAllNodesWithText(MOVE_DOWN_LABEL).assertCountEquals(0)

        assertTrue(invokeReorderAction(41, MOVE_DOWN_LABEL))
        compose.waitForIdle()

        assertEquals(listOf(Triple(0, 41L, 1)), controls.moved)
    }

    @Test
    fun theQueueTabRendersOneTrackTwiceInsteadOfCrashingOnItsKey() {
        // Queue::enqueue allows duplicates by design and "Play next" puts a
        // second copy of one track a tap away. A uri-only row key throws
        // "Key … was already used" out of LazyColumn before anything renders.
        val queued = configurationTestTrack(41, "Twice Queued")
        val controls = RecordingContextMenuControls(listOf(queued, queued))
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(LocalPlaybackControls provides controls) {
                    NowPlayingQueuePage(
                        PlaybackUiState().libraryPlayback(),
                        MobileSurfaceViewModel(),
                        SurfaceLayout.STACKED,
                    )
                }
            }
        }

        compose.onAllNodesWithTag("queue-track-row-41").assertCountEquals(2)
        compose.onAllNodesWithText("Twice Queued").assertCountEquals(2)
    }

    @Test
    fun theEnqueueAcknowledgementSitsBelowTheRowItAnswersFor() {
        val controls = RecordingContextMenuControls()
        val track = configurationTestTrack(41, "Menu Song")
        composeTitleRow(track, controls)

        openTitleMenu(track.id)
        compose.onNodeWithText("Play next").performClick()
        compose.awaitText("1 track queued")

        // The row is a clipped 72 dp Surface: a message dropped beside its
        // content lands on the cover and the title instead of below the row.
        val row = compose.onNodeWithTag("library-track-row-41").getUnclippedBoundsInRoot()
        val message = compose.onNodeWithText("1 track queued").getUnclippedBoundsInRoot()
        assertTrue(
            "message at ${message.top} must clear the row ending at ${row.bottom}",
            message.top >= row.bottom,
        )
    }

    @Test
    fun theNowPlayingDeletionMessageSitsBelowTheOverflowButton() {
        val controls = RecordingContextMenuControls(
            deletionOutcome = Result.success(
                AndroidTrashReport(
                    removedIds = emptyList(),
                    failures = listOf(
                        AndroidTrashFailure(
                            trackId = 41,
                            uri = "content://provider/document/41.flac",
                            error = "Os { code: 13, kind: PermissionDenied }",
                        ),
                    ),
                ),
            ),
        )
        composeNowPlayingMenu(SurfaceLayout.STACKED, controls)

        compose.onNodeWithTag("now-playing-overflow").performClick()
        compose.onNodeWithText("Delete from device…").performClick()
        passTheUndoWindow()

        // As a bare sibling the message becomes another cell of the actions
        // Row and squeezes the controls sideways; FavouriteHeartButton next
        // door already gives its failure a slot underneath.
        val button = compose.onNodeWithTag("now-playing-overflow").getUnclippedBoundsInRoot()
        val message = compose
            .onNodeWithText("1 of 1 could not be deleted")
            .getUnclippedBoundsInRoot()
        assertTrue(
            "message at ${message.top} must sit below the button ending at ${button.bottom}",
            message.top >= button.bottom,
        )
    }

    @Test
    fun aPartialDeletionReportsItsCountWithoutQuotingTheFilesystem() {
        val controls = RecordingContextMenuControls(
            deletionOutcome = Result.success(
                AndroidTrashReport(
                    removedIds = emptyList(),
                    failures = listOf(
                        AndroidTrashFailure(
                            trackId = 41,
                            uri = "content://provider/document/41.flac",
                            error = "Os { code: 13, kind: PermissionDenied }",
                        ),
                    ),
                ),
            ),
        )
        val track = configurationTestTrack(41, "Menu Song")
        composeTitleRow(track, controls)

        openTitleMenu(track.id)
        compose.onNodeWithText("Delete from device…").performClick()
        passTheUndoWindow()

        compose.onNodeWithText("1 of 1 could not be deleted").assertIsDisplayed()
        compose.onNodeWithText("PermissionDenied", substring = true).assertDoesNotExist()
    }

    @Test
    fun stackedNowPlayingActionsExposeTheSingleDeleteMenu() {
        composeNowPlayingMenu(SurfaceLayout.STACKED)

        compose.onNodeWithTag("now-playing-overflow").performClick()
        compose.onNodeWithText("Delete from device…").assertIsDisplayed()
    }

    @Test
    fun wideNowPlayingActionsExposeTheSingleDeleteMenu() {
        RuntimeEnvironment.setQualifiers("w916dp-h412dp-land")
        compose.activityRule.scenario.recreate()
        composeNowPlayingMenu(SurfaceLayout.WIDE_SHORT)

        compose.onNodeWithTag("now-playing-overflow").performClick()
        compose.onNodeWithText("Delete from device…").assertIsDisplayed()
    }

    private fun passTheUndoWindow() {
        compose.waitUntil(AWAIT_TIMEOUT_MS) {
            harness.surface.pendingDeletions.offers.current != null
        }
        compose.runOnIdle { harness.passTheWindow() }
        compose.waitForIdle()
    }

    private fun composeNowPlayingMenu(
        layout: SurfaceLayout,
        controls: RecordingContextMenuControls = RecordingContextMenuControls(),
    ) {
        val track = configurationTestTrack(41, "Now Playing Menu Song")
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(
                    LocalPlaybackControls provides controls,
                    LocalDeletionMessages provides harness.surface,
                ) {
                    NowPlayingSheet(
                        track = track,
                        playback = PlaybackUiState(currentTrackId = track.id),
                        surfaceLayout = layout,
                        surfaceState = MobileSurfaceViewModel(),
                        close = {},
                    )
                }
            }
        }
    }

    private fun composeTitleRow(
        track: LibraryTrack,
        controls: RecordingContextMenuControls,
    ) {
        compose.setContent {
            MaterialTheme {
                CompositionLocalProvider(
                    LocalPlaybackControls provides controls,
                    LocalDeletionMessages provides harness.surface,
                ) {
                    Box {
                        TrackRows(
                            surfaceLayout = SurfaceLayout.STACKED,
                            surfaceState = harness.surface,
                            listKey = LibraryListKey.TITLES,
                            tracks = LibraryWindow(total = 1, rows = listOf(track), hasMore = false),
                            playback = PlaybackUiState().libraryPlayback(),
                            lastRequestedOffset = null,
                            play = {},
                            loadMore = {},
                        )
                        DeletionMessageLine(harness.surface)
                        UndoSnackbarHost(harness.surface.pendingDeletions) { 0.dp }
                    }
                }
            }
        }
    }

    private fun openTitleMenu(trackId: Long) {
        compose.onNodeWithTag("library-track-row-$trackId").performTouchInput { longClick() }
    }

    /** The row's reorder actions, in the order TalkBack would offer them. */
    private fun reorderActionLabels(trackId: Long) = customActions(trackId).map { it.label }

    private fun invokeReorderAction(trackId: Long, label: String): Boolean =
        customActions(trackId).single { it.label == label }.action()

    private fun customActions(trackId: Long) = compose
        .onNodeWithTag("queue-track-row-$trackId")
        .fetchSemanticsNode()
        .config
        .getOrElse(SemanticsActions.CustomActions) { emptyList() }
}

internal class RecordingContextMenuControls(
    private val upcoming: List<LibraryTrack> = emptyList(),
    private val deletionOutcome: Result<AndroidTrashReport>? = null,
) : PlaybackControls {
    var playedIds: List<Long>? = null
    var playedStartIndex: Int? = null
    val queuedNext = mutableListOf<List<Long>>()
    val queuedLast = mutableListOf<List<Long>>()
    val deleted = mutableListOf<List<Long>>()
    val moved = mutableListOf<Triple<Int, Long, Int>>()

    override fun togglePause() = Unit
    override fun next() = Unit
    override fun skipCurrentOrStop() = Unit
    override fun previous() = Unit
    override fun seekTo(positionMs: Long) = Unit
    override fun setShuffle(enabled: Boolean) = Unit
    override fun setRepeat(mode: AndroidRepeatMode) = Unit
    override fun setFavourite(
        trackId: Long,
        favourite: Boolean,
        report: (String?) -> Unit,
    ) = report(null)

    override fun playTrackIds(trackIds: List<Long>, startIndex: Int) {
        playedIds = trackIds
        playedStartIndex = startIndex
    }

    override fun loadUpcomingTracks(
        window: LibraryWindowRange,
        report: (Result<LibraryWindow<LibraryTrack>>) -> Unit,
    ) = report(
        Result.success(
            LibraryWindow(
                total = upcoming.size.toLong(),
                rows = upcoming
                    .drop(window.offset.toInt().coerceAtLeast(0))
                    .take(window.limit.toInt()),
                hasMore = false,
            ),
        ),
    )

    override fun moveUpcomingTrack(
        fromPosition: Int,
        expectedTrackId: Long,
        toPosition: Int,
        report: (Result<Boolean>) -> Unit,
    ) {
        moved += Triple(fromPosition, expectedTrackId, toPosition)
        report(Result.success(true))
    }

    override fun queueTracksNext(trackIds: List<Long>, report: (Result<UInt>) -> Unit) {
        queuedNext += trackIds
        report(Result.success(trackIds.size.toUInt()))
    }

    override fun queueTracksLast(trackIds: List<Long>, report: (Result<UInt>) -> Unit) {
        queuedLast += trackIds
        report(Result.success(trackIds.size.toUInt()))
    }

    override fun deleteTracks(
        trackIds: List<Long>,
        report: (Result<AndroidTrashReport>) -> Unit,
    ) {
        deleted += trackIds
        report(
            deletionOutcome
                ?: Result.success(
                    AndroidTrashReport(removedIds = trackIds, failures = emptyList()),
                ),
        )
    }
}
