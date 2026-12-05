package io.github.marvinbaudach.reprise

import androidx.compose.runtime.staticCompositionLocalOf
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import uniffi.reprise_android_ffi.AndroidArtworkSize
import uniffi.reprise_android_ffi.AndroidPortraitCredit

private const val REMEMBERED_PORTRAIT_CREDITS = 64
private const val COUNT_ONLY_WINDOW_SIZE = 1L
internal const val AUTOMATIC_SCAN_INTERVAL_MS = 5 * 60 * 1_000L

internal interface LibrarySessionPort {
    fun rememberedTreeUri(): String?

    fun rememberTreeUri(treeUri: String)

    fun persistTreePermission(treeUri: String)

    fun isTreeReadable(treeUri: String): Boolean

    /**
     * Points the library at [treeUri]. [previousTreeReadable] says whether the
     * tree the library used before can still be read: when it cannot, the
     * library reattaches that tree's tracks to the same files under [treeUri].
     */
    fun configureTree(treeUri: String, previousTreeReadable: Boolean = true)

    fun scan(report: (LibraryScreenState.Scanning) -> Unit)

    fun lastScanCompletedAtMs(): Long = 0L

    fun rememberScanCompletedAtMs(completedAtMs: Long) = Unit

    fun searchTracks(text: String, window: LibraryWindowRange): LibraryWindow<LibraryTrack>

    fun searchAlbums(text: String, window: LibraryWindowRange): LibraryWindow<LibraryAlbum>

    fun listArtists(window: LibraryWindowRange): LibraryWindow<LibraryArtist>

    fun searchArtists(text: String, window: LibraryWindowRange): LibraryWindow<LibraryArtist>

    fun listArtistAlbums(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryAlbum>

    fun listArtistUntaggedTracks(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack>

    fun listArtistTracks(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack>

    fun listAlbumTracks(
        album: String,
        albumArtist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack>

    fun albumTrackIds(album: String, albumArtist: String): List<Long>

    fun artistTrackIds(artist: String): List<Long>

    fun trackById(trackId: Long): LibraryTrack?

    fun artworkFor(trackUri: String, size: AndroidArtworkSize): String?

    /**
     * The process-wide memo of resolved cover paths, or null for a session that
     * keeps its own in memory only (previews, tests).
     */
    fun artworkMemo(): ArtworkPathMemo? = null

    /** Fetches an album cover on demand (decision 9). No fake implements
     * this unless it has to — a plain miss is the harmless default. */
    fun artworkFetched(trackUri: String, size: AndroidArtworkSize): String? = null

    fun artistPortraitCached(name: String, size: AndroidArtworkSize): String?

    fun artistPortraitFetched(name: String, size: AndroidArtworkSize): String?

    fun artistPortraitCredit(name: String): AndroidPortraitCredit? = null

    fun artistsMissingPortraits(limit: UInt): List<String>

    fun setFavourite(trackId: Long, favourite: Boolean)
}

internal class LibrarySession(
    private val port: LibrarySessionPort,
    private val startPortraitPrefetch: () -> Unit = {},
    private val afterRestoreConfigured: () -> Unit = {},
    private val nowMillis: () -> Long = System::currentTimeMillis,
    private val scanMonitor: Any = Any(),
) {
    private val portraitCredits =
        MutableStateFlow<Map<String, AndroidPortraitCredit?>>(emptyMap())

    /**
     * Resolved cover paths. The port may hand over a process-wide memo that
     * also survives restarts; without one this session keeps its own in memory.
     * Every invalidation below goes through it, so the restored paths are
     * treated exactly like the in-memory ones.
     */
    private val artworkPaths = port.artworkMemo() ?: ArtworkPathMemo()

    fun restore(selectedTab: BrowseTab = BrowseTab.TITLES): LibraryScreenState {
        val treeUri = port.rememberedTreeUri() ?: return LibraryScreenState.NoFolder()
        if (!port.isTreeReadable(treeUri)) {
            return LibraryScreenState.TreeUnreadable
        }
        port.configureTree(treeUri)
        afterRestoreConfigured()
        val state = browseState(selectedTab = selectedTab)
        startPortraitPrefetch()
        return state
    }

    fun chooseTree(
        treeUri: String,
        report: (LibraryScreenState.Scanning) -> Unit,
    ): LibraryScreenState = synchronized(scanMonitor) {
        // A restored backup remembers a tree whose grant is gone; asking before
        // the new choice overwrites it tells the library to adopt that tree's rows.
        val previousTreeReadable = port.rememberedTreeUri()
            ?.takeIf { it != treeUri }
            ?.let(port::isTreeReadable)
            ?: true
        port.persistTreePermission(treeUri)
        port.rememberTreeUri(treeUri)
        scanTree(treeUri, report, newTree = true, previousTreeReadable = previousTreeReadable)
    }

    fun rescan(report: (LibraryScreenState.Scanning) -> Unit): LibraryScreenState =
        synchronized(scanMonitor) {
            val treeUri = port.rememberedTreeUri()
                ?: return@synchronized LibraryScreenState.NoFolder()
            scanTree(treeUri, report, newTree = false)
        }

    /** Refreshes a configured library without replacing it with the scan screen. */
    fun autoScan(): LibraryScreenState.Browse? = synchronized(scanMonitor) {
        val treeUri = port.rememberedTreeUri() ?: return@synchronized null
        val now = nowMillis()
        val elapsed = now - port.lastScanCompletedAtMs()
        if (elapsed < AUTOMATIC_SCAN_INTERVAL_MS) return@synchronized null
        if (!port.isTreeReadable(treeUri)) return@synchronized null

        try {
            port.configureTree(treeUri)
            port.scan { }
        } finally {
            // A failed attempt waits for the normal interval instead of being
            // retried on every Activity resume.
            port.rememberScanCompletedAtMs(now)
        }
        artworkPaths.markAllUnverified()
        val state = browseState()
        startPortraitPrefetch()
        state
    }

    /**
     * Reads the library again after tracks were deleted, without a scan.
     *
     * Runs under the scan monitor so it never interleaves with a scan's writes.
     * [previous] is what the screen had open; it comes back rebuilt in
     * [RefreshedLibrary.windows], or null when there was nothing to rebuild or
     * the rebuild failed (then [RefreshedLibrary.reloadFailure] says why).
     */
    fun refreshBrowse(previous: LoadedLibraryWindows?): RefreshedLibrary =
        synchronized(scanMonitor) {
            val state = browseState()
            if (previous == null) {
                return@synchronized RefreshedLibrary(state, windows = null)
            }
            runCatching { rebuildWindows(state, previous) }.fold(
                onSuccess = { windows -> RefreshedLibrary(state, windows) },
                onFailure = { error -> RefreshedLibrary(state, windows = null, reloadFailure = error) },
            )
        }

    fun stateAfterFailure(message: String): LibraryScreenState {
        val treeUri = port.rememberedTreeUri() ?: return LibraryScreenState.NoFolder(message)
        if (!port.isTreeReadable(treeUri)) {
            return LibraryScreenState.TreeUnreadable
        }
        return runCatching {
            port.configureTree(treeUri)
            browseState(message)
        }.getOrElse {
            LibraryScreenState.Browse(
                titles = LibraryWindow.empty(),
                artists = LibraryWindow.empty(),
                message = message,
                folderUri = treeUri,
            )
        }
    }

    fun searchTitles(
        text: String,
        window: LibraryWindowRange = firstLibraryWindow(),
    ): LibraryWindow<LibraryTrack> = port.searchTracks(text, window)

    fun searchAlbums(
        text: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryAlbum> = port.searchAlbums(text, window)

    fun listArtists(window: LibraryWindowRange): LibraryWindow<LibraryArtist> =
        port.listArtists(window)

    fun searchArtists(
        text: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryArtist> = port.searchArtists(text, window)

    fun listArtistAlbums(
        artist: LibraryArtist,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryAlbum> = port.listArtistAlbums(artist.name, window)

    fun listArtistUntaggedTracks(
        artist: LibraryArtist,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> = port.listArtistUntaggedTracks(artist.name, window)

    fun openAlbum(album: LibraryAlbum): AlbumTrackList = AlbumTrackList(
        album = album,
        tracks = listAlbumTracks(album, firstLibraryWindow()),
    )

    fun openArtist(artist: LibraryArtist): ArtistTrackList = ArtistTrackList(
        artist = artist,
        albums = listArtistAlbums(artist, firstLibraryWindow()),
        untaggedTracks = listArtistUntaggedTracks(artist, firstLibraryWindow()),
    )

    fun listAlbumTracks(
        album: LibraryAlbum,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> = port.listAlbumTracks(album.title, album.artist, window)

    fun albumTrackIds(album: LibraryAlbum): List<Long> =
        port.albumTrackIds(album.title, album.artist)

    fun artistTrackIds(artist: LibraryArtist): List<Long> = port.artistTrackIds(artist.name)

    fun listArtistTracks(
        artist: LibraryArtist,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> = port.listArtistTracks(artist.name, window)

    fun trackById(trackId: Long): LibraryTrack? = port.trackById(trackId)

    fun setFavourite(trackId: Long, favourite: Boolean) {
        port.setFavourite(trackId, favourite)
    }

    /**
     * The cached cover for one track, asked of the core at most once per track.
     * Resolving reads the file's tags through the document provider, which is
     * far too expensive to repeat every time a row scrolls back into view.
     *
     * The memo's monitor covers its map accesses only, never the resolve
     * itself: a tag read plus thumbnail generation is slow enough that holding
     * it would make [rescan] wait for a cover it is about to throw away.
     */
    fun artworkFor(
        trackUri: String,
        size: AndroidArtworkSize = AndroidArtworkSize.LIST,
    ): String? {
        val key = ArtworkPathKey(trackUri, size)
        val ticket = when (val recalled = artworkPaths.recall(key)) {
            is ArtworkPathRecall.Known -> return recalled.path
            is ArtworkPathRecall.Unknown -> recalled.ticket
        }
        val path = port.artworkFor(trackUri, size)
        artworkPaths.remember(key, path, ticket)
        return path
    }

    /**
     * Fetches an album cover on demand and, on success, drops this track's
     * memo entries so the next [artworkFor] resolves it instead of the
     * placeholder path it remembered before the fetch. The generation bump
     * matters as much as the removal: a call to [artworkFor] already in flight for this track
     * still writes back after this returns, and without it that write would
     * restore the stale `null` it started with.
     */
    fun artworkFetched(
        trackUri: String,
        size: AndroidArtworkSize = AndroidArtworkSize.NOW_PLAYING,
    ): String? {
        val path = port.artworkFetched(trackUri, size)
        if (path != null) artworkPaths.forgetTrack(trackUri)
        return path
    }

    /**
     * Forgets only resolved misses after an album cover arrives elsewhere.
     * Real paths remain memoised, while the generation bump prevents a miss
     * already being resolved from restoring its stale answer afterwards.
     */
    fun forgetArtworkMisses() {
        artworkPaths.forgetMisses()
    }

    fun artistPortraitCached(name: String, size: AndroidArtworkSize): String? =
        port.artistPortraitCached(name, size)

    fun artistPortraitFetched(name: String, size: AndroidArtworkSize): String? {
        val path = port.artistPortraitFetched(name, size)
        publishArtistPortraitCredit(name, artistPortraitCredit(name))
        return path
    }

    /**
     * The credit of each fetched artist portrait, by trimmed artist name. A name
     * is absent until its first fetch finishes, so a page never shows a line that
     * a slower fetch is about to retract. This session's own state: nothing is
     * shared with another session or process.
     */
    val artistPortraitCredits: StateFlow<Map<String, AndroidPortraitCredit?>> =
        portraitCredits.asStateFlow()

    fun artistPortraitCredit(name: String): AndroidPortraitCredit? =
        port.artistPortraitCredit(name)

    private fun publishArtistPortraitCredit(name: String, credit: AndroidPortraitCredit?) {
        val key = name.trim()
        if (key.isEmpty()) return
        portraitCredits.update { current ->
            val updated = (current - key) + (key to credit)
            if (updated.size <= REMEMBERED_PORTRAIT_CREDITS) {
                updated
            } else {
                updated.entries.drop(updated.size - REMEMBERED_PORTRAIT_CREDITS)
                    .associate { it.key to it.value }
            }
        }
    }

    /**
     * A scan of the remembered tree keeps what the cover memo knows, marked as
     * owed a re-check; choosing another tree drops it, because that tree's URIs
     * are not the old one's.
     */
    private fun scanTree(
        treeUri: String,
        report: (LibraryScreenState.Scanning) -> Unit,
        newTree: Boolean,
        previousTreeReadable: Boolean = true,
    ): LibraryScreenState {
        if (!port.isTreeReadable(treeUri)) {
            return LibraryScreenState.TreeUnreadable
        }
        port.configureTree(treeUri, previousTreeReadable)
        report(LibraryScreenState.Scanning())
        port.scan(report)
        port.rememberScanCompletedAtMs(nowMillis())
        // The files behind those paths may have just changed underneath us.
        if (newTree) artworkPaths.clear() else artworkPaths.markAllUnverified()
        val state = browseState()
        startPortraitPrefetch()
        return state
    }

    private fun browseState(
        message: String? = null,
        selectedTab: BrowseTab? = null,
    ): LibraryScreenState.Browse =
        LibraryScreenState.Browse(
            titles = if (selectedTab == null || selectedTab == BrowseTab.TITLES) {
                port.searchTracks("", firstLibraryWindow())
            } else {
                port.searchTracks("", countOnlyLibraryWindow()).withoutRows()
            },
            artists = if (selectedTab == null || selectedTab == BrowseTab.ARTISTS) {
                port.listArtists(firstLibraryWindow())
            } else {
                port.listArtists(countOnlyLibraryWindow()).withoutRows()
            },
            albumCount = port.searchAlbums("", countOnlyLibraryWindow()).total,
            message = message,
            folderUri = port.rememberedTreeUri(),
            loadedTabs = selectedTab?.let(::setOf) ?: BrowseTab.entries.toSet(),
        )
}

/**
 * The session's portrait credits, for the artist page. The default is an empty
 * map, so a preview or a test that provides no session shows no credit.
 */
internal val LocalArtistPortraitCredits =
    staticCompositionLocalOf<StateFlow<Map<String, AndroidPortraitCredit?>>> {
        MutableStateFlow(emptyMap())
    }

private fun countOnlyLibraryWindow() =
    LibraryWindowRange(offset = 0, limit = COUNT_ONLY_WINDOW_SIZE)

internal fun <T> LibraryWindow<T>.withoutRows() = copy(rows = emptyList(), hasMore = false)

/** The unwindowed album identity query used only by whole-album actions. */
internal val LocalAlbumTrackIds =
    staticCompositionLocalOf<(LibraryAlbum) -> List<Long>> {
        { throw IllegalStateException("library is not connected") }
    }

/** The unwindowed artist identity query used only by whole-artist actions. */
internal val LocalArtistTrackIds =
    staticCompositionLocalOf<(LibraryArtist) -> List<Long>> {
        { throw IllegalStateException("library is not connected") }
    }
