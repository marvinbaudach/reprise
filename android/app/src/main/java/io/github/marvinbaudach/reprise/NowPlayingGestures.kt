package io.github.marvinbaudach.reprise

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal data class PlayPanel(
    val index: Int,
    val track: LibraryTrack,
)

internal data class PlayPanelWindow(
    val panels: List<PlayPanel>,
    val firstIndex: Int,
    val lastIndex: Int,
)

internal fun placeholderPlayPanelWindow(
    track: LibraryTrack,
    currentIndex: Int,
): PlayPanelWindow = PlayPanelWindow(
    panels = listOf(PlayPanel(currentIndex, track)),
    firstIndex = currentIndex,
    lastIndex = currentIndex,
)

/**
 * Re-centres the window on [currentIndex] without waiting for the row reload.
 *
 * [currentTrackId] is the transport's answer and arrives together with the
 * index; [track] is the row the sheet has read for it and lags by one
 * database read. In that gap the two disagree, and the stale row must not be
 * seated at the new index: the panel already sitting there is the prefetched
 * neighbour for exactly this track, and replacing it disposed its subtree --
 * engine, frozen scene, decoded cover -- so the old cover popped into the
 * centre and the new track came back from scratch a moment later. Only when
 * nothing was prefetched for the new index does the stale row fill the
 * centre: the play view keeps its last answered row rather than going blank
 * (`MainActivityPlayViewStabilityTest`), and the row arrives a read later.
 */
internal fun PlayPanelWindow.withCurrentPanel(
    track: LibraryTrack,
    currentIndex: Int,
    currentTrackId: Long = track.id,
): PlayPanelWindow {
    val indexIsKnown = currentIndex in firstIndex..lastIndex
    val neighbours = panels.filter { panel ->
        panel.index != currentIndex && abs(panel.index - currentIndex) <= 1
    }
    val seated = panels.firstOrNull { panel -> panel.index == currentIndex }
    val centre = when {
        track.id == currentTrackId -> PlayPanel(currentIndex, track)
        seated != null && seated.track.id == currentTrackId -> seated
        else -> PlayPanel(currentIndex, track)
    }
    return PlayPanelWindow(
        panels = if (indexIsKnown) (neighbours + centre).sortedBy(PlayPanel::index) else listOf(centre),
        firstIndex = if (indexIsKnown) firstIndex else currentIndex,
        lastIndex = if (indexIsKnown) lastIndex else currentIndex,
    )
}

internal fun playPanelWindow(
    currentIndex: Int,
    currentTrackId: Long,
    rows: List<LibraryTrack>,
): PlayPanelWindow {
    val currentRow = rows.indexOfFirst { row -> row.id == currentTrackId }
    if (currentRow < 0) return PlayPanelWindow(emptyList(), currentIndex, currentIndex)
    val indexedRows = rows.mapIndexed { rowIndex, row ->
        PlayPanel(index = currentIndex + rowIndex - currentRow, track = row)
    }
    return PlayPanelWindow(
        panels = indexedRows.filter { panel -> abs(panel.index - currentIndex) <= 1 },
        firstIndex = indexedRows.first().index,
        lastIndex = indexedRows.last().index,
    )
}

/**
 * The rendered panel window, re-centred as the transport moves.
 *
 * [currentTrackId] is the transport's track and moves with [currentIndex];
 * [track] is the answered row and follows a read later. The rows are reloaded
 * once per transport move, not again when the answered row catches up -- that
 * second update only re-seats the centre through [withCurrentPanel].
 */
@Composable
internal fun rememberPlayPanelWindow(
    track: LibraryTrack,
    currentIndex: Int,
    currentTrackId: Long,
    controls: PlaybackControls,
): PlayPanelWindow {
    var generation by remember { mutableStateOf(0L) }
    // Keyed on the controls so a new transport reloads once, without holding a reference to it
    // inside composition state.
    var loadedFor by remember(controls) { mutableStateOf<Pair<Long, Int>?>(null) }
    var window by remember {
        mutableStateOf(placeholderPlayPanelWindow(track, currentIndex))
    }
    LaunchedEffect(currentTrackId, track.id, currentIndex, controls) {
        window = window.withCurrentPanel(track, currentIndex, currentTrackId)
        val request = currentTrackId to currentIndex
        if (loadedFor == request) return@LaunchedEffect
        loadedFor = request
        val requestGeneration = ++generation
        // Four rows: until a restored song is loaded, offset 0 is that song and not the next one.
        controls.loadUpcomingTracks(LibraryWindowRange(-2, 4)) { outcome ->
            if (generation != requestGeneration) return@loadUpcomingTracks
            outcome.getOrNull()?.rows?.let { rows ->
                window = playPanelWindow(currentIndex, currentTrackId, rows).takeIf {
                    it.panels.isNotEmpty()
                } ?: window
            }
        }
    }
    return window
}

internal fun Modifier.nowPlayingGestures(
    animationsEnabled: Boolean,
    seekBounds: State<Rect>,
    currentIndex: Int,
    firstIndex: Int,
    lastIndex: Int,
    positionPx: Float = Float.NaN,
    onHorizontalPosition: (Float) -> Unit,
    onVerticalOffset: (Float) -> Unit,
    onDragStateChanged: (Boolean) -> Unit,
    onSettle: (PlayGestureDecision) -> Unit,
    onDoubleTap: (leftHalf: Boolean) -> Unit,
    onTap: (Offset) -> Unit,
): Modifier = composed {
    val latestCurrentIndex by rememberUpdatedState(currentIndex)
    val latestFirstIndex by rememberUpdatedState(firstIndex)
    val latestLastIndex by rememberUpdatedState(lastIndex)
    val latestPositionPx by rememberUpdatedState(positionPx)
    // The callbacks age with the pointerInput block, which is only rebuilt when
    // its key changes -- and its key is `animationsEnabled` alone. Captured
    // directly, `onSettle` therefore kept the `currentIndex` of the very first
    // composition, so every settle after the first track change aimed at a panel
    // the queue had long left. Measured on the device: a gesture that anchored
    // correctly at 2160 px asked to settle at 1080 px, the reconciler saw a
    // settle heading somewhere the world had left and cut it off. The values
    // above are already read through `rememberUpdatedState`; the callbacks have
    // to be, for exactly the same reason.
    val latestOnHorizontalPosition by rememberUpdatedState(onHorizontalPosition)
    val latestOnVerticalOffset by rememberUpdatedState(onVerticalOffset)
    val latestOnDragStateChanged by rememberUpdatedState(onDragStateChanged)
    val latestOnSettle by rememberUpdatedState(onSettle)
    val latestOnDoubleTap by rememberUpdatedState(onDoubleTap)
    val latestOnTap by rememberUpdatedState(onTap)
    pointerInput(animationsEnabled) {
    val transportHeight = TRANSPORT_EXCLUSION_DP.dp.toPx()
    val seekTouchMargin = SEEK_TOUCH_MARGIN_DP.dp.toPx()
    val doubleTapDistance = DOUBLE_TAP_DISTANCE_DP.dp.toPx()
    coroutineScope {
        var lastTapTime = Long.MIN_VALUE
        var lastTapPosition = Offset.Unspecified
        var pendingTap: Job? = null

        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Main)
            val startY = down.position.y
            val startsOnSeek = seekBounds.value
                .expandedVertically(seekTouchMargin)
                .contains(down.position)
            val horizontalAllowed = !startsOnSeek && startY <= size.height * COVER_GESTURE_FRACTION
            val verticalAllowed = !startsOnSeek && startY < size.height - transportHeight
            val state = PlayGestureState(
                width = size.width.toFloat(),
                height = size.height.toFloat(),
                animationsEnabled = animationsEnabled,
                currentIndex = latestCurrentIndex,
                firstIndex = latestFirstIndex,
                lastIndex = latestLastIndex,
            ).apply { begin(horizontalAllowed, verticalAllowed) }
            var stateIndex = latestCurrentIndex
            var velocityOriginTime = down.uptimeMillis
            var velocityOriginPosition = down.position
            var dragged = false
            var childConsumed = down.isConsumed
            var upTime = down.uptimeMillis
            var upPosition = down.position
            latestOnDragStateChanged(true)
            // A new pointer stream owns the one position immediately. This also
            // seats a no-op transport commit if it interrupted the prior settle.
            if (latestPositionPx.isFinite() && latestPositionPx != state.positionPx) {
                latestOnHorizontalPosition(state.positionPx)
            }

            try {
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Main)
                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                    val delta = change.positionChange()
                    if (stateIndex != latestCurrentIndex) {
                        stateIndex = latestCurrentIndex
                        state.reanchor(stateIndex, latestFirstIndex, latestLastIndex)
                        latestOnHorizontalPosition(state.positionPx)
                        velocityOriginTime = change.uptimeMillis
                        velocityOriginPosition = change.position
                    }
                    childConsumed = childConsumed || change.isConsumed
                    if (!change.isConsumed && change.pressed && delta != Offset.Zero) {
                        state.dragBy(delta.x, delta.y)
                        if (state.axis != PlayGestureAxis.NONE) {
                            dragged = true
                            latestOnHorizontalPosition(state.positionPx)
                            latestOnVerticalOffset(state.verticalOffset)
                        }
                    }
                    upTime = change.uptimeMillis
                    upPosition = change.position
                    // Consume only what this layer owns. Until an axis is chosen the stream
                    // belongs to whichever child wants it — the seek slider's drag and tap
                    // detectors abort during their slop window as soon as anyone else has
                    // consumed the event. The pager behind the sheet needs no consume: the
                    // sheet is the hit sibling in front of it, and Compose stops hit-testing
                    // siblings behind a hit node (MobileBottomTabsTest proves it per band).
                    if (state.axis != PlayGestureAxis.NONE) change.consume()
                    if (!change.pressed) break
                }

                if (dragged) {
                    pendingTap?.cancel()
                    pendingTap = null
                    val measured = gestureVelocityPxPerSecond(
                        displacement = upPosition - velocityOriginPosition,
                        elapsedMs = upTime - velocityOriginTime,
                    )
                    latestOnSettle(state.settle(measured.x, measured.y))
                    lastTapTime = Long.MIN_VALUE
                    lastTapPosition = Offset.Unspecified
                } else {
                    val isDoubleTap = horizontalAllowed && !childConsumed &&
                        lastTapTime != Long.MIN_VALUE &&
                        upTime - lastTapTime <= DOUBLE_TAP_TIMEOUT_MS &&
                        abs(upPosition.x - lastTapPosition.x) <= doubleTapDistance &&
                        abs(upPosition.y - lastTapPosition.y) <= doubleTapDistance
                    if (isDoubleTap) {
                        pendingTap?.cancel()
                        pendingTap = null
                        latestOnDoubleTap(upPosition.x < size.width / 2f)
                        lastTapTime = Long.MIN_VALUE
                        lastTapPosition = Offset.Unspecified
                    } else if (horizontalAllowed && !childConsumed) {
                        lastTapTime = upTime
                        lastTapPosition = upPosition
                        val tapTime = upTime
                        val tapPosition = upPosition
                        pendingTap = launch {
                            delay(DOUBLE_TAP_TIMEOUT_MS)
                            latestOnTap(tapPosition)
                            if (lastTapTime == tapTime) {
                                lastTapTime = Long.MIN_VALUE
                                lastTapPosition = Offset.Unspecified
                                pendingTap = null
                            }
                        }
                    }
                }
            } finally {
                latestOnDragStateChanged(false)
            }
        }
    }
}
}

internal fun gestureVelocityPxPerSecond(displacement: Offset, elapsedMs: Long): Offset {
    val seconds = max(MINIMUM_FLING_SAMPLE_MS, elapsedMs).toFloat() / 1_000f
    return displacement / seconds
}

private fun Rect.expandedVertically(margin: Float): Rect = Rect(
    left = left,
    top = top - margin,
    right = right,
    bottom = bottom + margin,
)

private const val COVER_GESTURE_FRACTION = 0.62f
private const val SEEK_TOUCH_MARGIN_DP = 8
private const val TRANSPORT_EXCLUSION_DP = 132
private const val DOUBLE_TAP_TIMEOUT_MS = 300L
private const val DOUBLE_TAP_DISTANCE_DP = 48
private const val MINIMUM_FLING_SAMPLE_MS = 60L
