package io.github.marvinbaudach.reprise

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarDefaults
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailDefaults
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.marvinbaudach.reprise.ui.theme.MaterialSymbolsRounded
import io.github.marvinbaudach.reprise.ui.theme.MaterialSymbolsRoundedFilled

@Composable
internal fun LibrarySummaryActions(
    tab: BrowseTab,
    summary: () -> String,
    searching: Boolean,
    toggleSearch: () -> Unit,
    rescan: () -> Unit,
    openSettings: () -> Unit,
    artworkProgress: ArtistPhotoProgress? = null,
    stopArtworkDownload: () -> Unit = {},
) {
    var menuExpanded by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp)
            .testTag("library-summary-row")
            .padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            // Called here rather than taken as a value: the count follows the
            // page, and the page turns over mid-swipe. Read one scope higher it
            // would invalidate the whole browse screen on every turn — read
            // inside the text, it invalidates the text.
            text = summary(),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .weight(1f)
                .testTag("library-summary-text"),
        )
        // Only while the field is shut. Once it is open it carries its own
        // trailing action — clear the text, then close — and a second cross
        // one row below it says the same thing twice. The queue is also
        // exempt: it is the one tab a filter never reaches (see
        // MobileSurfaceViewModel.selectTab), so no button here offers a field
        // that would do nothing but silently seed the next tab's filter.
        if (!searching && tab != BrowseTab.QUEUE) {
            IconButton(
                onClick = toggleSearch,
                modifier = Modifier.size(48.dp).testTag("library-summary-search"),
            ) {
                MaterialSymbol("search", stringResource(R.string.library_search))
            }
        }
        Box {
            IconButton(
                onClick = { menuExpanded = true },
                modifier = Modifier.size(48.dp).testTag("library-summary-overflow"),
            ) {
                MaterialSymbol("more_vert", stringResource(R.string.library_actions))
            }
            DropdownMenu(
                expanded = menuExpanded,
                onDismissRequest = { menuExpanded = false },
            ) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.library_rescan)) },
                    leadingIcon = { MaterialSymbol("refresh", "") },
                    onClick = {
                        menuExpanded = false
                        rescan()
                    },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.library_settings)) },
                    leadingIcon = { MaterialSymbol("settings", "") },
                    onClick = {
                        menuExpanded = false
                        openSettings()
                    },
                )
                if (
                    artworkProgress?.phase == ArtistPhotoProgressPhase.PREPARING ||
                    artworkProgress?.phase == ArtistPhotoProgressPhase.RUNNING
                ) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.library_stop_artwork_download)) },
                        leadingIcon = { MaterialSymbol("stop", "") },
                        onClick = {
                            menuExpanded = false
                            stopArtworkDownload()
                        },
                    )
                }
            }
        }
    }
}

@Composable
internal fun LibraryBottomFrame(
    surfaceLayout: SurfaceLayout,
    currentTrack: LibraryTrack?,
    playback: LibraryPlayback,
    progress: () -> Float,
    shownTab: () -> BrowseTab,
    selectTab: (BrowseTab) -> Unit,
    openNowPlaying: () -> Unit,
    nowPlayingExpanded: Boolean = false,
) {
    val metrics = libraryFrameMetrics(surfaceLayout)
    val hiddenFraction by animateFloatAsState(
        targetValue = if (nowPlayingExpanded) 1f else 0f,
        label = "library-bottom-frame-visibility",
    )
    Column(
        modifier = Modifier.graphicsLayer {
            translationY = size.height * hiddenFraction
            alpha = 1f - hiddenFraction
        },
    ) {
        if (currentTrack != null) {
            MiniPlayer(
                metrics = metrics,
                insetSides = miniPlayerInsetSides(surfaceLayout),
                track = currentTrack,
                playback = playback,
                progress = progress,
                openNowPlaying = openNowPlaying,
            )
        }
        if (surfaceLayout == SurfaceLayout.WIDE_SHORT) {
            // The rail on the left edge spends the side insets, but nothing in
            // this layout spends the bottom one, and the root leaves it alone:
            // without this the gesture handle is drawn over the mini-player.
            // Reserving it here, inside the frame, also moves the list's
            // bottom padding and the undo snackbar, which both read the frame.
            Spacer(Modifier.windowInsetsBottomHeight(NavigationBarDefaults.windowInsets))
            return@Column
        }
        // Material 3 pads the item row *inside* this component by the system
        // bar inset, so a bare 80 dp on the outside would be spent on the
        // inset instead of on the bar: with gesture navigation ~19 dp of it,
        // with three buttons ~48 dp, which is less than one active pill needs.
        // Adding the very same inset to the height leaves the plan's 80 dp of
        // bar intact and puts the system's area below it. The root consumes
        // only the status bar, so this is the one place the bottom inset is
        // spent.
        val systemBarInsets = NavigationBarDefaults.windowInsets
        val minimumNavigationBarHeight = metrics.navigationBarHeightDp.dp +
            systemBarInsets.asPaddingValues().calculateBottomPadding()
        NavigationBar(
            modifier = Modifier
                .heightIn(
                    min = minimumNavigationBarHeight,
                    max = if (LocalDensity.current.fontScale <= 1f) {
                        minimumNavigationBarHeight
                    } else {
                        Dp.Unspecified
                    },
                )
                .testTag("library-navigation-bar"),
            containerColor = MaterialTheme.colorScheme.surface,
            windowInsets = systemBarInsets,
        ) {
            libraryDestinations.forEach { destination ->
                NavigationBarItem(
                    selected = destination == shownTab(),
                    onClick = { selectTab(destination) },
                    icon = { MaterialSymbol(destination.symbol, stringResource(destination.labelRes)) },
                    label = { Text(stringResource(destination.labelRes)) },
                    modifier = Modifier.testTag("library-destination-${destination.name}"),
                )
            }
        }
    }
}

/**
 * The wide-short arrangement's navigation, on the left edge.
 *
 * The active entry carries Material 3's own 56 × 32 dp indicator, which is the
 * pill 17a asks for. It is not declared a second time in
 * [LibraryFrameMetrics]: this component cannot be handed an indicator size, so
 * a constant would be a number the rail never reads and a test of it would only
 * prove that a constant equals itself.
 */
@Composable
internal fun LibraryNavigationRail(
    surfaceLayout: SurfaceLayout,
    shownTab: () -> BrowseTab,
    selectTab: (BrowseTab) -> Unit,
) {
    check(surfaceLayout == SurfaceLayout.WIDE_SHORT)
    val metrics = libraryFrameMetrics(surfaceLayout)
    // The same arithmetic the bottom bar needs below, on the other edge and for
    // the same reason: Material 3 pads the item column *inside* this component
    // by the system bar inset, so a bare 80 dp would be spent on the inset
    // rather than on the rail. Turned sideways that inset is where a
    // three-button navigation bar goes — wider than a rail item — and where a
    // rounded corner or a camera cut-out sits on the devices that have one.
    val systemBarInsets = NavigationRailDefaults.windowInsets
    val startInset = systemBarInsets
        .asPaddingValues()
        .calculateStartPadding(LocalLayoutDirection.current)
    NavigationRail(
        modifier = Modifier
            .width(metrics.navigationRailWidthDp.dp + startInset)
            .fillMaxHeight()
            .testTag("library-navigation-rail"),
        containerColor = MaterialTheme.colorScheme.surface,
        windowInsets = systemBarInsets,
    ) {
        Spacer(Modifier.weight(1f))
        libraryDestinations.forEach { destination ->
            NavigationRailItem(
                selected = destination == shownTab(),
                onClick = { selectTab(destination) },
                icon = { MaterialSymbol(destination.symbol, stringResource(destination.labelRes)) },
                label = { Text(stringResource(destination.labelRes)) },
                modifier = Modifier.testTag("library-destination-${destination.name}"),
            )
        }
        Spacer(Modifier.weight(1f))
    }
}

/**
 * The sides of the screen the mini-player keeps clear of the navigation bar.
 *
 * The Scaffold pads its content by the system bars but not its bottom bar, so
 * a three-button navigation bar at the side of a landscape screen would be
 * drawn over the player's controls. The rail of the wide-short layout already
 * spends the start inset, so only the end is left to the player there.
 */
internal fun miniPlayerInsetSides(surfaceLayout: SurfaceLayout): WindowInsetsSides =
    when (surfaceLayout) {
        SurfaceLayout.STACKED -> WindowInsetsSides.Horizontal
        SurfaceLayout.WIDE_SHORT -> WindowInsetsSides.End
    }

@Composable
private fun MiniPlayer(
    metrics: LibraryFrameMetrics,
    insetSides: WindowInsetsSides,
    track: LibraryTrack,
    playback: LibraryPlayback,
    progress: () -> Float,
    openNowPlaying: () -> Unit,
) {
    val controls = LocalPlaybackControls.current
    val performanceObserver = LocalLibraryPerformanceObserver.current
    val progressRail = MaterialTheme.colorScheme.outlineVariant
    val progressFill = MaterialTheme.colorScheme.primary
    val minimumHeight = metrics.miniPlayerHeightDp.dp
    val needsTextClearance = LocalDensity.current.fontScale > 1f
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .windowInsetsPadding(NavigationBarDefaults.windowInsets.only(insetSides))
            .heightIn(min = minimumHeight)
            .testTag("library-mini-player")
            .padding(horizontal = 12.dp)
            // The label names the *action*; it does not replace what this node
            // announces. A content description would: it wins over the merged
            // descendants, and the one thing a screen-reader user needs here is
            // which track is playing.
            .clickable(
                onClickLabel = stringResource(R.string.library_open_now_playing),
                onClick = openNowPlaying,
            ),
        color = MaterialTheme.colorScheme.surfaceContainer,
        shape = MaterialTheme.shapes.large,
    ) {
        Box {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TrackCover(
                    trackUri = track.uri,
                    size = metrics.trackCoverSizeDp,
                    modifier = Modifier.testTag("library-mini-player-cover"),
                    decorative = true,
                )
                Spacer(Modifier.width(12.dp))
                Column(
                    modifier = Modifier.weight(1f).testTag("library-mini-player-text"),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    if (needsTextClearance) {
                        Spacer(Modifier.height(8.dp))
                    }
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.titleMedium,
                        textAlign = TextAlign.Center,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = track.artist.ifBlank { stringResource(R.string.track_unknown_artist) },
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (needsTextClearance) {
                        Spacer(Modifier.height(8.dp))
                    }
                }
                IconButton(onClick = controls::previous, modifier = Modifier.size(48.dp)) {
                    MaterialSymbol("skip_previous", stringResource(R.string.player_previous_track))
                }
                IconButton(
                    onClick = controls::togglePause,
                    modifier = Modifier
                        .size(48.dp)
                        .clip(MaterialTheme.shapes.large)
                        .background(MaterialTheme.colorScheme.primary),
                ) {
                    MaterialSymbol(
                        name = playback.playPauseSymbol,
                        contentDescription = stringResource(playback.playPauseLabelRes),
                        tint = MaterialTheme.colorScheme.onPrimary,
                        sizeSp = 30,
                    )
                }
                IconButton(onClick = controls::next, modifier = Modifier.size(48.dp)) {
                    MaterialSymbol("skip_next", stringResource(R.string.player_next_track))
                }
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(3.dp)
                    .align(Alignment.BottomStart)
                    .drawBehind {
                        val fraction = progress()
                        performanceObserver.miniPlayerProgressDrawn(fraction)
                        drawRect(color = progressRail)
                        drawRect(
                            color = progressFill,
                            size = Size(size.width * fraction, size.height),
                        )
                    },
            )
        }
    }
}

@Composable
internal fun CoverPlaceholder(
    size: Int,
    shape: androidx.compose.ui.graphics.Shape? = null,
    decorative: Boolean = false,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .size(size.dp)
            .clip(shape ?: MaterialTheme.shapes.small)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        contentAlignment = Alignment.Center,
    ) {
        MaterialSymbol(
            name = "music_note",
            contentDescription = if (decorative) "" else stringResource(R.string.cover_no_artwork),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            sizeSp = 28,
        )
    }
}

@Composable
internal fun PlayingBars(animate: Boolean) {
    val transition = rememberInfiniteTransition(label = "playing-row-bars")
    val heights = listOf(10f, 16f, 7f, 13f).mapIndexed { index, target ->
        if (!animate) {
            target
        } else {
            val height by transition.animateFloat(
                initialValue = 4f + index,
                targetValue = target,
                animationSpec = infiniteRepeatable(
                    animation = tween(durationMillis = 420 + index * 90),
                    repeatMode = RepeatMode.Reverse,
                ),
                label = "playing-row-bar-$index",
            )
            height
        }
    }
    Row(
        modifier = Modifier
            .width(24.dp)
            .height(16.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        heights.forEach { height ->
            Box(
                modifier = Modifier
                    .width(3.dp)
                    .height(height.dp)
                    .background(
                        MaterialTheme.colorScheme.primary,
                        RoundedCornerShape(2.dp),
                    ),
            )
        }
    }
}

/**
 * One Material Symbols glyph, named by its ligature.
 *
 * [filled] is a *separate* parameter and not another [name] on purpose: fill is
 * a variable-font axis in this font, so the "filled" and "outlined" spellings of
 * a symbol are one and the same glyph — see [MaterialSymbolsRoundedFilled].
 * A caller that carried an on/off state in the name drew the same pixels twice.
 */
@Composable
internal fun MaterialSymbol(
    name: String,
    contentDescription: String,
    tint: Color = LocalContentColor.current,
    sizeSp: Int = 24,
    filled: Boolean = false,
) {
    Text(
        text = name,
        color = tint,
        fontFamily = if (filled) MaterialSymbolsRoundedFilled else MaterialSymbolsRounded,
        fontSize = sizeSp.sp,
        lineHeight = sizeSp.sp,
        maxLines = 1,
        modifier = Modifier
            .widthIn(min = sizeSp.dp)
            .then(
                if (contentDescription.isBlank()) {
                    Modifier.clearAndSetSemantics {}
                } else {
                    Modifier.clearAndSetSemantics {
                        this.contentDescription = contentDescription
                    }
                },
            ),
    )
}
