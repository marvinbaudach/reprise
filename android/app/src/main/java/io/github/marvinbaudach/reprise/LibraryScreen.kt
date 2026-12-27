package io.github.marvinbaudach.reprise

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import uniffi.reprise_android_ffi.AndroidReplayGainMode

@Composable
internal fun LibraryScreen(
    initialState: LibraryScreenState,
    playback: LibraryPlayback,
    playbackProgress: () -> Float,
    nowPlayingPlayback: () -> PlaybackUiState,
    playbackSettingsRevision: Long,
    surfaceLayout: SurfaceLayout,
    surfaceState: MobileSurfaceViewModel,
    chooseFolder: (Uri, (LibraryScreenState) -> Unit) -> Unit,
    rescan: ((LibraryScreenState) -> Unit) -> Unit,
    searchTitles: suspend (String, LibraryWindowRange) -> LibraryWindow<LibraryTrack>,
    listArtists: suspend (LibraryWindowRange) -> LibraryWindow<LibraryArtist>,
    searchArtists: suspend (String, LibraryWindowRange) -> LibraryWindow<LibraryArtist>,
    openAlbum: suspend (LibraryAlbum) -> AlbumTrackList,
    listAlbumTracks:
        suspend (LibraryAlbum, LibraryWindowRange) -> LibraryWindow<LibraryTrack>,
    openArtist: suspend (LibraryArtist) -> ArtistTrackList,
    listArtistTracks:
        suspend (LibraryArtist, LibraryWindowRange) -> LibraryWindow<LibraryTrack>,
    listArtistAlbums:
        suspend (LibraryArtist, LibraryWindowRange) -> LibraryWindow<LibraryAlbum>,
    listArtistUntaggedTracks:
        suspend (LibraryArtist, LibraryWindowRange) -> LibraryWindow<LibraryTrack>,
    loadTrack: (Long, (LibraryTrack?) -> Unit) -> Unit,
    playTracks: (PlaybackSelection, (String) -> Unit) -> Unit,
    loadPlaybackSettings: () -> PlaybackSettingsUiState,
    setEqualizerEnabled: (Boolean) -> PlaybackSettingsUiState,
    replaceEqualizerCurve: (List<EqualizerCurvePoint>) -> PlaybackSettingsUiState,
    setGaplessEnabled: (Boolean) -> PlaybackSettingsUiState,
    themeSelection: MobileThemeSelection,
    selectTheme: (MobileTheme) -> Unit,
    setVolumeKeySkipGestureEnabled: (Boolean) -> PlaybackSettingsUiState,
    setArtworkDownloadsEnabled: (Boolean) -> PlaybackSettingsUiState = { loadPlaybackSettings() },
    setReplayGainMode: (AndroidReplayGainMode) -> PlaybackSettingsUiState = {
        loadPlaybackSettings()
    },
) {
    var state by remember { mutableStateOf(initialState) }
    DisposableEffect(surfaceState) {
        val unbind = surfaceState.bindLibraryStateReporter { state = it }
        onDispose(unbind)
    }
    val folderPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocumentTree(),
    ) { treeUri ->
        if (treeUri != null) {
            chooseFolder(treeUri) { state = it }
        }
    }
    val launchFolderPicker = { folderPicker.launch(folderPickerInitialUri()) }

    when (val current = state) {
        is LibraryScreenState.NoFolder -> NoFolderScreen(
            message = current.message,
            chooseFolder = launchFolderPicker,
        )
        LibraryScreenState.TreeUnreadable -> TreeUnreadableScreen(
            chooseFolder = launchFolderPicker,
        )
        is LibraryScreenState.Scanning -> ScanningScreen(current)
        is LibraryScreenState.Browse -> BrowseScreen(
            state = current,
            playback = playback,
            playbackProgress = playbackProgress,
            nowPlayingPlayback = nowPlayingPlayback,
            playbackSettingsRevision = playbackSettingsRevision,
            surfaceLayout = surfaceLayout,
            surfaceState = surfaceState,
            chooseFolder = launchFolderPicker,
            rescan = { rescan { state = it } },
            searchTitles = offMainLibraryRead(searchTitles),
            listArtists = offMainLibraryRead(listArtists),
            searchArtists = offMainLibraryRead(searchArtists),
            openAlbum = offMainLibraryRead(openAlbum),
            listAlbumTracks = offMainLibraryRead(listAlbumTracks),
            openArtist = offMainLibraryRead(openArtist),
            listArtistTracks = offMainLibraryRead(listArtistTracks),
            listArtistAlbums = offMainLibraryRead(listArtistAlbums),
            listArtistUntaggedTracks = offMainLibraryRead(listArtistUntaggedTracks),
            loadTrack = loadTrack,
            playTracks = playTracks,
            loadPlaybackSettings = loadPlaybackSettings,
            setEqualizerEnabled = setEqualizerEnabled,
            replaceEqualizerCurve = replaceEqualizerCurve,
            setGaplessEnabled = setGaplessEnabled,
            setVolumeKeySkipGestureEnabled = setVolumeKeySkipGestureEnabled,
            setArtworkDownloadsEnabled = setArtworkDownloadsEnabled,
            setReplayGainMode = setReplayGainMode,
            themeSelection = themeSelection,
            selectTheme = selectTheme,
        )
    }
}
