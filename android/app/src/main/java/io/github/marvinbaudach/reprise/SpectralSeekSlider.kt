package io.github.marvinbaudach.reprise

import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.IntSize

@Composable
@OptIn(ExperimentalMaterial3Api::class)
internal fun SpectralSeekSlider(
    trackId: Long,
    trackDurationMs: Long,
    playback: PlaybackUiState,
    surfaceState: MobileSurfaceViewModel,
    interactionSource: MutableInteractionSource? = null,
    cueRevision: Int = 0,
    animationsEnabled: Boolean = true,
    onSeekBounds: (Rect) -> Unit = {},
    onSeekSize: (IntSize) -> Unit = {},
) {
    val seekTo = LocalPlaybackControls.current::seekTo
    val sliderInteractionSource = interactionSource ?: remember { MutableInteractionSource() }
    LaunchedEffect(sliderInteractionSource, trackId) {
        sliderInteractionSource.interactions.collect { interaction ->
            if (interaction is DragInteraction.Cancel) {
                surfaceState.cancelScrub(trackId)
            }
        }
    }
    val position = surfaceState.seekPosition(trackId, playback.positionMs)
    LaunchedEffect(trackId, playback.positionMs) {
        surfaceState.acceptPlaybackSnapshot(trackId, playback.positionMs)
    }
    val durationMs = playback.durationMs.coerceAtLeast(0)
    // What the remaining label counts down from: the player's duration once it
    // reports one, the track's own until then. TalkBack has to say the same.
    val announcedDurationMs = playback.durationMs.takeIf { it > 0 } ?: trackDurationMs
    val sliderMaximum = durationMs.coerceAtLeast(1).toFloat()
    val displayed = position.positionMs.coerceIn(0, durationMs.coerceAtLeast(0))
    // Material3 1.5 dropped the value-based Slider that took custom thumb and
    // track slots; the slots now come with a SliderState, which this screen
    // keeps pinned to the displayed position exactly as the old overload did.
    val sliderState = remember(sliderMaximum) {
        SliderState(value = displayed.toFloat(), trackRange = 0f..sliderMaximum)
    }
    sliderState.value = displayed.toFloat()
    val resources = LocalResources.current
    val seekLabel = stringResource(R.string.player_seek)
    Column(
        modifier = Modifier.fillMaxWidth().semantics { testTagsAsResourceId = true },
    ) {
        Slider(
            state = sliderState,
            modifier = Modifier
                .onGloballyPositioned {
                    onSeekBounds(it.boundsInRoot())
                    onSeekSize(it.size)
                }
                .testTag("now-playing-seek")
                // The range info a slider carries says a percentage, which is
                // not what the visible clock says. Say the clock instead.
                .semantics {
                    contentDescription = seekLabel
                    stateDescription = if (announcedDurationMs > 0) {
                        resources.getString(
                            R.string.player_seek_position,
                            formatDuration(displayed),
                            formatDuration(announcedDurationMs),
                        )
                    } else {
                        formatDuration(displayed)
                    }
                },
            onValueChange = { value: Float -> surfaceState.dragTo(trackId, value.toLong()) },
            onValueChangeFinished = {
                surfaceState.releaseScrub(trackId)?.let { released ->
                    seekTo(released.positionMs)
                }
            },
            interactionSource = sliderInteractionSource,
            enabled = durationMs > 0,
            thumb = {},
            track = {
                SpectralSeekTrack(
                    trackId,
                    displayed,
                    durationMs,
                    cueRevision,
                    animationsEnabled,
                )
            },
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = formatDuration(displayed),
                modifier = Modifier.testTag("now-playing-position"),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.primary,
            )
            Text(
                text = remainingLabel(displayed, durationMs, trackDurationMs),
                modifier = Modifier.testTag("now-playing-remaining"),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
