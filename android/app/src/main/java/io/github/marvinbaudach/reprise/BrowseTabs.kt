package io.github.marvinbaudach.reprise

import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Button
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import uniffi.reprise_android_ffi.AndroidArtworkSize
import uniffi.reprise_android_ffi.AndroidPlaybackState

private const val ARTIST_TITLE_ROW_SEED_DP = 48
private const val ARTIST_PLAY_AREA_SEED_DP = 48
private const val ARTIST_HEAD_SEED_DP =
    ARTIST_PLAY_AREA_SEED_DP + ARTIST_PORTRAIT_DIAMETER_DP + ARTIST_PORTRAIT_BOTTOM_GAP_DP

@StringRes
internal fun BrowseTab.emptyMessageRes(searchText: String): Int = if (searchText.isNotBlank()) {
    noMatchRes
} else {
    when (this) {
        BrowseTab.TITLES -> R.string.browse_empty_titles
        BrowseTab.ARTISTS -> R.string.browse_empty_artists
        // Unreachable in practice — the queue page speaks for itself.
        BrowseTab.QUEUE -> R.string.queue_exhausted
    }
}

@Composable
internal fun TitlesTab(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    tracks: LibraryWindow<LibraryTrack>,
    searchText: String,
    playback: LibraryPlayback,
    lastRequestedOffset: Long?,
    play: (Int) -> Unit,
    loadMore: suspend (LibraryWindowRange) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        if (tracks.rows.isEmpty()) {
            Text(
                text = stringResource(BrowseTab.TITLES.emptyMessageRes(searchText)),
                modifier = Modifier.padding(16.dp),
            )
        } else {
            TrackRows(
                surfaceLayout = surfaceLayout,
                surfaceState = surfaceState,
                listKey = LibraryListKey.TITLES,
                tracks = tracks,
                playback = playback,
                lastRequestedOffset = lastRequestedOffset,
                play = play,
                loadMore = loadMore,
            )
        }
    }
}

@Composable
internal fun LibrarySearchField(
    tab: BrowseTab,
    searchText: String,
    search: (String) -> Unit,
    close: () -> Unit,
) {
    val focusRequester = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) {
        focusRequester.requestFocus()
        keyboard?.show()
    }
    BackHandler(onBack = close)
    OutlinedTextField(
        value = searchText,
        onValueChange = search,
        label = {
            Text(
                stringResource(tab.searchLabelRes),
            )
        },
        leadingIcon = { MaterialSymbol("search", "") },
        trailingIcon = {
            IconButton(onClick = { if (searchText.isEmpty()) close() else search("") }) {
                MaterialSymbol(
                    name = if (searchText.isEmpty()) "close" else "clear",
                    contentDescription = stringResource(
                        if (searchText.isEmpty()) R.string.browse_search_close else R.string.browse_search_clear,
                    ),
                )
            }
        },
        singleLine = true,
        modifier = Modifier
            .fillMaxWidth()
            .focusRequester(focusRequester)
            .padding(horizontal = 16.dp, vertical = 4.dp),
    )
}

@Composable
internal fun AlbumDetailPage(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    selectedAlbum: AlbumTrackList,
    playback: LibraryPlayback,
    closeAlbum: () -> Unit,
    play: (Int) -> Unit,
    albumRequestedOffset: Long?,
    loadMoreAlbumTracks: suspend (LibraryWindowRange) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        AlbumDetailHeader(selectedAlbum.album, closeAlbum) {
            if (selectedAlbum.tracks.rows.isEmpty()) {
                Text(
                    stringResource(R.string.browse_empty_album),
                    modifier = Modifier.padding(16.dp),
                )
            } else {
                ListPlayButton(
                    description = stringResource(R.string.browse_play_named, selectedAlbum.album.title),
                    modifier = Modifier.testTag("album-detail-play"),
                    onClick = { play(0) },
                )
            }
        }
        if (selectedAlbum.tracks.rows.isNotEmpty()) {
            TrackRows(
                surfaceLayout = surfaceLayout,
                surfaceState = surfaceState,
                listKey = LibraryListKey.ALBUM_TRACKS,
                tracks = selectedAlbum.tracks,
                playback = playback,
                lastRequestedOffset = albumRequestedOffset,
                play = play,
                loadMore = loadMoreAlbumTracks,
                owner = selectedAlbum.album.identity(),
            )
        }
    }
}

@Composable
private fun AlbumLoadingPage(album: LibraryAlbum, closeAlbum: () -> Unit) {
    Column(modifier = Modifier.fillMaxSize()) {
        AlbumDetailHeader(album, closeAlbum)
        LoadingWindowRow()
    }
}

@Composable
internal fun AlbumDetailHeader(
    album: LibraryAlbum,
    closeAlbum: () -> Unit,
    below: @Composable ColumnScope.() -> Unit = {},
) {
    // ARTIST_DETAIL, not LIST, despite the 40 dp slot below: `TrackArtwork`
    // picks the lane of the *local* read from `size` (`TrackCover.kt`'s
    // `laneFor`). LIST goes to the lane the visible rows' reads share, so a
    // header cover asked for at LIST would queue behind them and delay them;
    // ARTIST_DETAIL and NOW_PLAYING use the single full-size lane. The download
    // itself is on neither: a track request that may download (`allowFetch`)
    // and found nothing locally hands its network half to the dedicated fetch
    // lane (`downloadInBackground`), so the wait on the network never blocks a
    // local read (decision 9: "never on the list lane").
    val artwork = rememberTrackArtworkVisual(
        album.representativeUri,
        AndroidArtworkSize.ARTIST_DETAIL,
        album.title,
        album.artist,
        allowFetch = true,
    )
    Column(modifier = Modifier.reportLibraryStatusTopInset("album-detail-header")) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClick = closeAlbum)
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            MaterialSymbol("arrow_back", stringResource(R.string.common_back))
            ArtworkCover(
                artwork,
                size = 40,
                modifier = Modifier.padding(horizontal = 8.dp),
                decorative = true,
            )
            Text(album.title, style = MaterialTheme.typography.titleLarge)
        }
        Text(
            album.artist,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 16.dp),
        )
        below()
    }
}

@Composable
private fun ArtistLoadingPage(artist: LibraryArtist, closeArtist: () -> Unit) {
    Column(modifier = Modifier.fillMaxSize()) {
        ArtistDetailTitleRow(
            artist = artist,
            closeArtist = closeArtist,
            scrolled = false,
            withMenu = false,
        )
        LoadingWindowRow()
    }
}

/** Every track by [artist], resolved unwindowed when a menu item needs it. */
@Composable
internal fun artistMenuTarget(artist: LibraryArtist): LibraryTrackMenuTarget {
    val artistTrackIds = LocalArtistTrackIds.current
    val controls = LocalPlaybackControls.current
    return LibraryTrackMenuTarget(
        label = artist.name,
        trackCount = artist.trackCount,
        resolveTrackIds = { artistTrackIds(artist) },
        play = { ids -> controls.playTrackIds(ids, 0) },
    )
}

@Composable
internal fun ArtistsTab(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    artists: LibraryWindow<LibraryArtist>,
    searchText: String,
    selectedArtist: ArtistTrackList?,
    selectedAlbum: AlbumTrackList? = null,
    pendingAlbum: LibraryAlbum? = null,
    pendingArtist: LibraryArtist? = null,
    playback: LibraryPlayback,
    openArtist: (LibraryArtist) -> Unit,
    openAlbum: (LibraryAlbum) -> Unit = {},
    closeArtist: () -> Unit,
    closeAlbum: () -> Unit = {},
    play: (Int) -> Unit,
    playAlbum: (Int) -> Unit = {},
    lastRequestedOffset: Long?,
    artistRequestedOffset: Long?,
    artistAlbumsRequestedOffset: Long? = null,
    albumRequestedOffset: Long? = null,
    loadMoreArtists: suspend (LibraryWindowRange) -> Unit,
    loadMoreArtistTracks: suspend (LibraryWindowRange) -> Unit,
    loadMoreArtistAlbums: suspend (LibraryWindowRange) -> Unit = {},
    loadMoreAlbumTracks: suspend (LibraryWindowRange) -> Unit = {},
) {
    if (pendingAlbum != null) {
        AlbumLoadingPage(pendingAlbum, closeAlbum)
        return
    }
    if (selectedAlbum != null) {
        AlbumDetailPage(
            surfaceLayout = surfaceLayout,
            surfaceState = surfaceState,
            selectedAlbum = selectedAlbum,
            playback = playback,
            closeAlbum = closeAlbum,
            play = playAlbum,
            albumRequestedOffset = albumRequestedOffset,
            loadMoreAlbumTracks = loadMoreAlbumTracks,
        )
        return
    }
    if (pendingArtist != null) {
        ArtistLoadingPage(pendingArtist, closeArtist)
        return
    }
    if (selectedArtist != null) {
        val hasAlbums = selectedArtist.albums.rows.isNotEmpty()
        val hasOtherTitles = selectedArtist.untaggedTracks.rows.isNotEmpty()
        if (!hasAlbums && !hasOtherTitles) {
            ArtistDetailTitleRow(selectedArtist.artist, closeArtist, scrolled = false) {
                Text(
                    stringResource(R.string.browse_empty_artist_tracks),
                    modifier = Modifier.padding(16.dp),
                )
            }
            return
        }
        ArtistDetailSections(
            surfaceLayout = surfaceLayout,
            surfaceState = surfaceState,
            artist = selectedArtist.artist,
            albums = selectedArtist.albums,
            untaggedTracks = selectedArtist.untaggedTracks,
            playback = playback,
            albumsRequestedOffset = artistAlbumsRequestedOffset,
            tracksRequestedOffset = artistRequestedOffset,
            openAlbum = openAlbum,
            closeArtist = closeArtist,
            play = play,
            loadMoreAlbums = loadMoreArtistAlbums,
            loadMoreTracks = loadMoreArtistTracks,
        )
        return
    }

    if (artists.rows.isEmpty()) {
        Text(
            stringResource(BrowseTab.ARTISTS.emptyMessageRes(searchText)),
            modifier = Modifier.padding(16.dp),
        )
        return
    }
    Column(modifier = Modifier.fillMaxSize()) {
        ArtistRows(
            surfaceLayout = surfaceLayout,
            surfaceState = surfaceState,
            artists = artists,
            requestedOffset = lastRequestedOffset,
            openArtist = openArtist,
            loadMore = loadMoreArtists,
        )
    }
}

@Composable
private fun ArtistDetailSections(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    artist: LibraryArtist,
    albums: LibraryWindow<LibraryAlbum>,
    untaggedTracks: LibraryWindow<LibraryTrack>,
    playback: LibraryPlayback,
    albumsRequestedOffset: Long?,
    tracksRequestedOffset: Long?,
    openAlbum: (LibraryAlbum) -> Unit,
    closeArtist: () -> Unit,
    play: (Int) -> Unit,
    loadMoreAlbums: suspend (LibraryWindowRange) -> Unit,
    loadMoreTracks: suspend (LibraryWindowRange) -> Unit,
) {
    key(artist.name) {
        ArtistDetailSectionsKeyed(
            surfaceLayout = surfaceLayout,
            surfaceState = surfaceState,
            artist = artist,
            albums = albums,
            untaggedTracks = untaggedTracks,
            playback = playback,
            albumsRequestedOffset = albumsRequestedOffset,
            tracksRequestedOffset = tracksRequestedOffset,
            openAlbum = openAlbum,
            closeArtist = closeArtist,
            play = play,
            loadMoreAlbums = loadMoreAlbums,
            loadMoreTracks = loadMoreTracks,
        )
    }
}

@Composable
private fun ArtistDetailSectionsKeyed(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    artist: LibraryArtist,
    albums: LibraryWindow<LibraryAlbum>,
    untaggedTracks: LibraryWindow<LibraryTrack>,
    playback: LibraryPlayback,
    albumsRequestedOffset: Long?,
    tracksRequestedOffset: Long?,
    openAlbum: (LibraryAlbum) -> Unit,
    closeArtist: () -> Unit,
    play: (Int) -> Unit,
    loadMoreAlbums: suspend (LibraryWindowRange) -> Unit,
    loadMoreTracks: suspend (LibraryWindowRange) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var resolving by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<TransientMessage?>(null) }
    val key = LibraryListKey.ARTIST_ALBUMS
    val owner = artist.name
    val head = rememberArtistArtworkVisual(
        name = artist.name,
        representativeUri = artist.representativeUri,
        artworkSize = AndroidArtworkSize.ARTIST_DETAIL,
        allowFetch = true,
    )
    val trackContent = trackListContent(untaggedTracks, tracksRequestedOffset)
    val albumContinuation = albums.nextRequest(albumsRequestedOffset)
    val albumItemCount = albums.rows.size + if (albums.rows.isEmpty()) 0 else 1
    val itemCount = albumItemCount + trackContent.size +
        (if (albumContinuation == null) 0 else 1) +
        (if (untaggedTracks.rows.isEmpty()) 0 else 1) + 1
    val anchor = surfaceState.scrollPosition(key, owner).within(itemCount)
    val listState = rememberLibraryListState(anchor)
    ObserveLibraryListAnchor(key, listState, surfaceState, owner)
    val metrics = libraryFrameMetrics(surfaceLayout)
    val density = LocalDensity.current
    var titleHeightPx by rememberSaveable(artist.name) {
        mutableIntStateOf(with(density) { ARTIST_TITLE_ROW_SEED_DP.dp.roundToPx() })
    }
    var headHeightPx by rememberSaveable(artist.name) {
        mutableIntStateOf(with(density) { ARTIST_HEAD_SEED_DP.dp.roundToPx() })
    }
    var playAreaHeightPx by rememberSaveable(artist.name) {
        mutableIntStateOf(with(density) { ARTIST_PLAY_AREA_SEED_DP.dp.roundToPx() })
    }
    val scrolled by remember(listState) {
        derivedStateOf {
            listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0
        }
    }
    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val titleHeightDp = with(density) { titleHeightPx.toDp() }
        val statusInsetHeightDp = with(density) {
            (titleHeightPx + if (scrolled) 0 else playAreaHeightPx).toDp()
        }
        val headHeightDp = with(density) { headHeightPx.toDp() }
        val portraitCenterDp = titleHeightDp.value + headHeightDp.value -
            ARTIST_PORTRAIT_BOTTOM_GAP_DP.toFloat() - ARTIST_PORTRAIT_DIAMETER_DP / 2f
        val portraitCenterFraction = if (maxHeight.value > 0f) {
            (portraitCenterDp / maxHeight.value).coerceIn(0f, 1f)
        } else {
            0f
        }
        ArtistPortraitShimmer(
            visual = head,
            playing = playback.state == AndroidPlaybackState.PLAYING,
            coverDiameterDp = ARTIST_PORTRAIT_DIAMETER_DP.toFloat(),
            centerFraction = portraitCenterFraction,
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val transform = artistHeadShimmerTransform(
                        firstVisibleIndex = listState.firstVisibleItemIndex,
                        offsetPx = listState.firstVisibleItemScrollOffset,
                        headHeightPx = headHeightPx,
                    )
                    translationY = transform.translationY
                    alpha = transform.alpha
                },
        )
        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(top = titleHeightDp),
            modifier = Modifier.fillMaxSize().testTag(key.testTag()),
        ) {
            item(key = "artist-portrait-head") {
                ArtistDetailHead(
                    artist = artist,
                    visual = head,
                    scope = scope,
                    resolving = resolving,
                    message = message,
                    onResolvingChanged = { resolving = it },
                    onMessageChanged = { message = it },
                    modifier = Modifier.onSizeChanged { headHeightPx = it.height },
                    onPlayAreaSizeChanged = { playAreaHeightPx = it },
                )
            }
            if (albums.rows.isNotEmpty()) {
                item(key = "artist-albums-heading") { SectionHeading(stringResource(R.string.browse_section_albums)) }
                items(
                    albums.rows,
                    key = { album -> "artist-album-${album.identity()}" },
                ) { album -> AlbumRow(album, surfaceLayout, openAlbum) }
                albumContinuation?.let { request ->
                    item(key = "artist-albums-load-${request.offset}") {
                        LaunchedEffect(request.offset) { loadMoreAlbums(request) }
                        LoadingWindowRow()
                    }
                }
            }
            if (untaggedTracks.rows.isNotEmpty()) {
                item(key = "artist-tracks-heading") { SectionHeading(stringResource(R.string.browse_section_other_titles)) }
                items(
                    trackContent,
                    key = { content ->
                        when (content) {
                            is TrackListContent.Row -> "artist-track-${content.track.id}"
                            is TrackListContent.Continuation ->
                                "artist-tracks-load-${content.request.offset}"
                        }
                    },
                ) { content ->
                    TrackListItem(
                        content = content,
                        surfaceState = surfaceState,
                        metrics = metrics,
                        playback = playback,
                        play = play,
                        loadMore = loadMoreTracks,
                        subtitle = TrackRowSubtitle.ALBUM_ONLY,
                        onFavouriteChanged = { _, _ -> },
                        queueActions = null,
                        rowCount = untaggedTracks.rows.size,
                    )
                }
            }
        }
        ArtistDetailStatusInset(
            height = statusInsetHeightDp,
            modifier = Modifier.align(Alignment.TopStart),
        )
        ArtistDetailTitleRow(
            artist = artist,
            closeArtist = closeArtist,
            scrolled = scrolled,
            reportStatusInset = false,
            modifier = Modifier
                .align(Alignment.TopStart)
                .onSizeChanged { titleHeightPx = it.height },
        )
    }
}

@Composable
private fun SectionHeading(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
internal fun ListPlayButton(
    description: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .then(modifier),
    ) {
        MaterialSymbol("play_arrow", description)
        Text(stringResource(R.string.player_play))
    }
}

@Composable
private fun AlbumRows(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    albums: LibraryWindow<LibraryAlbum>,
    requestedOffset: Long?,
    openAlbum: (LibraryAlbum) -> Unit,
    loadMore: suspend (LibraryWindowRange) -> Unit,
    key: LibraryListKey,
) {
    val anchor = surfaceState.scrollPosition(key).within(albums.itemCount(requestedOffset))
    if (surfaceLayout == SurfaceLayout.WIDE_SHORT) {
        val metrics = libraryFrameMetrics(surfaceLayout)
        val gridState = rememberLibraryGridState(anchor)
        ObserveLibraryGridAnchor(key, gridState, surfaceState)
        LazyVerticalGrid(
            columns = GridCells.Fixed(2),
            state = gridState,
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(
                metrics.listColumnGapDp.dp,
            ),
            modifier = Modifier.fillMaxSize().testTag(key.testTag()),
        ) {
            gridItems(
                items = albums.rows,
                key = { album -> "${album.artist}\u0000${album.title}" },
            ) { album -> AlbumRow(album, surfaceLayout, openAlbum) }
            albums.nextRequest(requestedOffset)?.let { request ->
                item(key = "load-window-${request.offset}", span = { GridItemSpan(maxLineSpan) }) {
                    LaunchedEffect(request.offset) { loadMore(request) }
                    LoadingWindowRow()
                }
            }
        }
        return
    }
    val listState = rememberLibraryListState(anchor)
    ObserveLibraryListAnchor(key, listState, surfaceState)
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize().testTag(key.testTag()),
    ) {
        items(albums.rows, key = { album -> "${album.artist}\u0000${album.title}" }) { album ->
            AlbumRow(album, surfaceLayout, openAlbum)
        }
        windowContinuation(albums, requestedOffset, loadMore)
    }
}

@Composable
private fun AlbumRow(
    album: LibraryAlbum,
    surfaceLayout: SurfaceLayout,
    openAlbum: (LibraryAlbum) -> Unit,
) {
    val contextMenu = rememberTrackContextMenuAnchorState()
    val albumTrackIds = LocalAlbumTrackIds.current
    val controls = LocalPlaybackControls.current
    val coverSizeDp = libraryFrameMetrics(surfaceLayout).trackCoverSizeDp
    // The acknowledgement sits below the row, not inside the Box it would
    // otherwise cover — see TrackContextMenuMessage.
    Column {
        Box {
            ListItem(
                headlineContent = { Text(album.title) },
                supportingContent = { Text(album.details(LocalResources.current)) },
                leadingContent = {
                    TrackCover(
                        trackUri = album.representativeUri,
                        title = album.title,
                        artist = album.artist,
                        size = coverSizeDp,
                        modifier = Modifier.testTag("library-album-row-cover"),
                        artworkSize = AndroidArtworkSize.LIST,
                        decorative = true,
                    )
                },
                trailingContent = { Text(formatDuration(album.totalDurationMs)) },
                modifier = Modifier
                    .fillMaxWidth()
                    .trackContextMenuAnchor(contextMenu) { openAlbum(album) },
            )
            TrackContextMenu(
                anchor = contextMenu,
                target = LibraryTrackMenuTarget(
                    label = album.title,
                    trackCount = album.trackCount,
                    resolveTrackIds = { albumTrackIds(album) },
                    play = { ids -> controls.playTrackIds(ids, 0) },
                ),
            )
        }
        TrackContextMenuMessage(contextMenu)
    }
    HorizontalDivider()
}

@Composable
private fun ArtistRows(
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    artists: LibraryWindow<LibraryArtist>,
    requestedOffset: Long?,
    openArtist: (LibraryArtist) -> Unit,
    loadMore: suspend (LibraryWindowRange) -> Unit,
) {
    val key = LibraryListKey.ARTISTS
    val anchor = surfaceState.scrollPosition(key).within(artists.itemCount(requestedOffset))
    if (surfaceLayout == SurfaceLayout.WIDE_SHORT) {
        val metrics = libraryFrameMetrics(surfaceLayout)
        val gridState = rememberLibraryGridState(anchor)
        ObserveLibraryGridAnchor(key, gridState, surfaceState)
        LazyVerticalGrid(
            columns = GridCells.Fixed(2),
            state = gridState,
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(
                metrics.listColumnGapDp.dp,
            ),
            modifier = Modifier.fillMaxSize().testTag("library-artists-list"),
        ) {
            gridItems(artists.rows, key = LibraryArtist::name) { artist ->
                ArtistRow(artist, openArtist)
            }
            artists.nextRequest(requestedOffset)?.let { request ->
                item(key = "load-window-${request.offset}", span = { GridItemSpan(maxLineSpan) }) {
                    LaunchedEffect(request.offset) { loadMore(request) }
                    LoadingWindowRow()
                }
            }
        }
        return
    }
    val listState = rememberLibraryListState(anchor)
    ObserveLibraryListAnchor(key, listState, surfaceState)
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize().testTag("library-artists-list"),
    ) {
        items(artists.rows, key = LibraryArtist::name) { artist ->
            ArtistRow(artist, openArtist)
        }
        windowContinuation(artists, requestedOffset, loadMore)
    }
}

@Composable
private fun ArtistRow(artist: LibraryArtist, openArtist: (LibraryArtist) -> Unit) {
    val visual = rememberArtistArtworkVisual(
        name = artist.name,
        representativeUri = artist.representativeUri,
        artworkSize = AndroidArtworkSize.LIST,
        allowFetch = false,
    )
    val contextMenu = rememberTrackContextMenuAnchorState()
    // The acknowledgement sits below the row, as in AlbumRow — see
    // TrackContextMenuMessage.
    Column {
        Box {
            ListItem(
                headlineContent = { Text(artist.name) },
                supportingContent = { Text(artist.details(LocalResources.current)) },
                leadingContent = { ArtistAvatar(visual, sizeDp = 40) },
                modifier = Modifier
                    .fillMaxWidth()
                    .trackContextMenuAnchor(contextMenu) { openArtist(artist) },
            )
            TrackContextMenu(anchor = contextMenu, target = artistMenuTarget(artist))
        }
        TrackContextMenuMessage(contextMenu)
    }
    HorizontalDivider()
}

private fun <T> LazyListScope.windowContinuation(
    window: LibraryWindow<T>,
    lastRequestedOffset: Long?,
    loadMore: suspend (LibraryWindowRange) -> Unit,
) {
    val request = window.nextRequest(lastRequestedOffset) ?: return
    item(key = "load-window-${request.offset}") {
        LaunchedEffect(request.offset) { loadMore(request) }
        LoadingWindowRow()
    }
}
