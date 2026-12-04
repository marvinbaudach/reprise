package io.github.marvinbaudach.reprise

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.marvinbaudach.reprise.ui.theme.AmbientTrueBlack
import java.util.Date
import kotlinx.coroutines.delay
import uniffi.reprise_android_ffi.AndroidArtworkSize

private const val DOCK_COVER_DP = 290
private const val DOCK_PLAY_DP = 96
private const val DOCK_SKIP_DP = 76
private const val DOCK_HEART_DP = 64

@Composable
internal fun DockModeSurface(
    track: LibraryTrack,
    playback: LibraryPlayback,
    surfaceState: MobileSurfaceViewModel,
) {
    val visual = rememberTrackArtworkVisual(track.uri, AndroidArtworkSize.NOW_PLAYING)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(AmbientTrueBlack)
            .testTag("dock-surface"),
    ) {
        AmbientFields(visual?.ambientColors)
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .width(DOCK_COVER_DP.dp)
                    .fillMaxHeight(),
                contentAlignment = Alignment.Center,
            ) {
                ArtworkCover(
                    visual = visual,
                    size = DOCK_COVER_DP,
                    shape = RoundedCornerShape(28.dp),
                    modifier = Modifier.testTag("dock-cover"),
                )
            }
            Spacer(Modifier.width(24.dp))
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight(),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = rememberDockClock(),
                        style = MaterialTheme.typography.titleLarge,
                        modifier = Modifier.testTag("dock-clock"),
                    )
                    IconButton(
                        onClick = surfaceState::exitDockMode,
                        modifier = Modifier.size(48.dp),
                    ) {
                        MaterialSymbol("close", stringResource(R.string.dock_exit), sizeSp = 30)
                    }
                }
                Text(
                    text = track.title,
                    style = TextStyle(
                        fontSize = 46.sp,
                        lineHeight = 52.sp,
                        fontWeight = FontWeight.SemiBold,
                    ),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.testTag("dock-title"),
                )
                Text(
                    text = track.artist.ifBlank { stringResource(R.string.track_unknown_artist) },
                    style = TextStyle(fontSize = 22.sp, lineHeight = 28.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                playback.faultNotice?.let { message ->
                    Text(
                        text = message.text,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodyLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.weight(1f))
                DockTransport(track, playback, surfaceState)
            }
        }
    }
}

@Composable
internal fun DockModeWaitingSurface() {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(AmbientTrueBlack)
            .testTag("dock-surface"),
    ) {
        AmbientFields(null)
    }
}

@Composable
private fun DockTransport(
    track: LibraryTrack,
    playback: LibraryPlayback,
    surfaceState: MobileSurfaceViewModel,
) {
    val controls = LocalPlaybackControls.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DockTransportButton(
            "skip_previous",
            stringResource(R.string.player_previous_track),
            DOCK_SKIP_DP,
            "dock-previous",
        ) {
            controls.previousInQueueOrder()
        }
        DockTransportButton(
            symbol = playback.playPauseSymbol,
            description = stringResource(playback.playPauseLabelRes),
            size = DOCK_PLAY_DP,
            tag = "dock-play",
            primary = true,
            onClick = controls::togglePause,
        )
        DockTransportButton(
            "skip_next",
            stringResource(R.string.player_next_track),
            DOCK_SKIP_DP,
            "dock-next",
        ) {
            controls.next()
        }
        FavouriteHeartButton(
            track = track,
            surfaceState = surfaceState,
            sizeDp = DOCK_HEART_DP,
            iconSizeSp = 48,
            tag = "dock-heart",
            // The dock shows the same row the sheet does, so it has to be as
            // honest about it: while the row is the one answered for the
            // previous track, a heart tap would rate that previous track.
            enabled = LocalNowPlayingActionsEnabled.current,
        )
    }
}

@Composable
private fun DockTransportButton(
    symbol: String,
    description: String,
    size: Int,
    tag: String,
    primary: Boolean = false,
    onClick: () -> Unit,
) {
    IconButton(
        onClick = onClick,
        modifier = Modifier
            .size(size.dp)
            .testTag(tag)
            .then(
                if (primary) {
                    Modifier
                        .clip(MaterialTheme.shapes.extraLarge)
                        .background(MaterialTheme.colorScheme.primary)
                } else {
                    Modifier
                },
            ),
    ) {
        MaterialSymbol(
            symbol,
            description,
            tint = if (primary) {
                MaterialTheme.colorScheme.onPrimary
            } else {
                MaterialTheme.colorScheme.onSurface
            },
            sizeSp = if (primary) 56 else 44,
        )
    }
}

@Composable
private fun rememberDockClock(): String {
    val context = LocalContext.current
    val clock by produceState(initialValue = DateFormat.getTimeFormat(context).format(Date())) {
        while (true) {
            delay(60_000)
            value = DateFormat.getTimeFormat(context).format(Date())
        }
    }
    return clock
}
