package io.github.marvinbaudach.reprise

import android.content.ContentResolver
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.util.Log
import androidx.core.content.edit
import androidx.core.net.toUri
import uniffi.reprise_android_ffi.AlbumRow
import uniffi.reprise_android_ffi.AndroidArtworkSize
import uniffi.reprise_android_ffi.AndroidPortraitCredit
import uniffi.reprise_android_ffi.AlbumWindow as FfiAlbumWindow
import uniffi.reprise_android_ffi.ArtistRow
import uniffi.reprise_android_ffi.ArtistWindow as FfiArtistWindow
import uniffi.reprise_android_ffi.MusicLibrary
import uniffi.reprise_android_ffi.ScanSummary
import uniffi.reprise_android_ffi.TrackRow
import uniffi.reprise_android_ffi.TrackWindow as FfiTrackWindow
import uniffi.reprise_android_ffi.WindowRange as FfiWindowRange

private const val TAG = "RepriseScan"
internal const val TREE_URI_PREFERENCE = "library_tree_uri"
internal const val LAST_SCAN_COMPLETED_AT_PREFERENCE = "last_scan_completed_at_ms"

internal class AndroidLibrarySessionPort(
    private val resolver: ContentResolver,
    private val preferences: SharedPreferences,
    private val library: MusicLibrary,
    private val afterScan: (ScanSummary) -> Unit = {},
) : LibrarySessionPort {
    override fun rememberedTreeUri(): String? =
        preferences.getString(TREE_URI_PREFERENCE, null)

    override fun rememberTreeUri(treeUri: String) {
        check(preferences.edit().putString(TREE_URI_PREFERENCE, treeUri).commit()) {
            "Could not save the selected folder"
        }
    }

    override fun persistTreePermission(treeUri: String) {
        resolver.takePersistableUriPermission(
            Uri.parse(treeUri),
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        )
    }

    override fun isTreeReadable(treeUri: String): Boolean {
        val uri = Uri.parse(treeUri)
        val hasGrant = resolver.persistedUriPermissions.any { permission ->
            permission.isReadPermission && permission.uri == uri
        }
        if (!hasGrant) {
            return false
        }
        return runCatching {
            AndroidSafSource(resolver, uri).probe(treeUri, false) != null
        }.getOrDefault(false)
    }

    override fun configureTree(treeUri: String, previousTreeReadable: Boolean) {
        val uri = Uri.parse(treeUri)
        library.setTreeUri(treeUri, AndroidSafSource(resolver, uri), previousTreeReadable)
        publishListenReport(uri)
    }

    override fun scan(report: (LibraryScreenState.Scanning) -> Unit) {
        val summary = library.scan(UiProgress(report))
        Log.i(
            TAG,
            "Scan completed: added=${summary.added} updated=${summary.updated} " +
                "errors=${summary.errors}",
        )
        rememberMirrorRoot()
        afterScan(summary)
    }

    /**
     * Remembers the desktop mirror this scan followed, for the listen report's
     * location (MTP-71), and publishes the report there: the first scan that
     * follows a mirror moves the report into it.
     */
    private fun rememberMirrorRoot() {
        val mirrorRoot = runCatching { library.mirrorRootUri() }
            .onFailure { error -> Log.w(TAG, "Could not read the followed desktop mirror", error) }
            .getOrNull()
        preferences.edit(commit = true) {
            if (mirrorRoot == null) {
                remove(MIRROR_ROOT_URI_PREFERENCE)
            } else {
                putString(MIRROR_ROOT_URI_PREFERENCE, mirrorRoot)
            }
        }
        rememberedTreeUri()?.let { treeUri -> publishListenReport(Uri.parse(treeUri)) }
    }

    override fun lastScanCompletedAtMs(): Long =
        preferences.getLong(LAST_SCAN_COMPLETED_AT_PREFERENCE, 0L)

    override fun rememberScanCompletedAtMs(completedAtMs: Long) {
        preferences.edit(commit = true) {
            putLong(LAST_SCAN_COMPLETED_AT_PREFERENCE, completedAtMs)
        }
    }

    override fun searchTracks(
        text: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> = library.searchTracks(text, window.toFfi()).toLibraryTracks()

    override fun searchAlbums(
        text: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryAlbum> = library.searchAlbums(text, window.toFfi()).toLibraryAlbums()

    override fun listArtists(window: LibraryWindowRange): LibraryWindow<LibraryArtist> =
        library.listArtists(window.toFfi()).toLibraryArtists()

    override fun searchArtists(
        text: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryArtist> = library.searchArtists(text, window.toFfi()).toLibraryArtists()

    override fun listArtistAlbums(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryAlbum> =
        library.listArtistAlbums(artist, window.toFfi()).toLibraryAlbums()

    override fun listArtistUntaggedTracks(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> =
        library.listArtistUntaggedTracks(artist, window.toFfi()).toLibraryTracks()

    override fun listArtistTracks(
        artist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> =
        library.listArtistTracks(artist, window.toFfi()).toLibraryTracks()

    override fun listAlbumTracks(
        album: String,
        albumArtist: String,
        window: LibraryWindowRange,
    ): LibraryWindow<LibraryTrack> =
        library.listAlbumTracks(album, albumArtist, window.toFfi()).toLibraryTracks()

    override fun albumTrackIds(album: String, albumArtist: String): List<Long> =
        library.albumTrackIds(album, albumArtist)

    override fun artistTrackIds(artist: String): List<Long> = library.artistTrackIds(artist)

    override fun trackById(trackId: Long): LibraryTrack? =
        library.trackById(trackId)?.toLibraryTrack()

    override fun artworkFor(trackUri: String, size: AndroidArtworkSize): String? =
        library.trackArtwork(trackUri, size)

    override fun artworkMemo(): ArtworkPathMemo? = library.artworkPathMemo()

    override fun artworkFetched(trackUri: String, size: AndroidArtworkSize): String? =
        runCatching { library.albumCoverFetch(trackUri, size) }
            .onFailure { error -> Log.w(TAG, "Could not fetch album cover", error) }
            .getOrNull()

    override fun artistPortraitCached(name: String, size: AndroidArtworkSize): String? =
        library.artistPortraitCached(name, size)

    override fun artistPortraitFetched(name: String, size: AndroidArtworkSize): String? =
        runCatching { library.artistPortraitFetch(name, size) }
            .onFailure { error -> Log.w(TAG, "Could not fetch artist portrait", error) }
            .getOrNull()

    override fun artistPortraitCredit(name: String): AndroidPortraitCredit? =
        runCatching { library.artistPortraitCredit(name) }
            .onFailure { error -> Log.w(TAG, "Could not read artist portrait credit", error) }
            .getOrNull()

    override fun artistsMissingPortraits(limit: UInt): List<String> =
        runCatching { library.artistsMissingPortraits(limit) }
            .onFailure { error -> Log.w(TAG, "Could not list artists missing portraits", error) }
            .getOrDefault(emptyList())

    override fun setFavourite(trackId: Long, favourite: Boolean) {
        library.setTrackRating(trackId, if (favourite) 5 else 0)
        rememberedTreeUri()?.let { treeUri -> publishListenReport(treeUri.toUri()) }
    }

    private fun publishListenReport(treeUri: Uri) {
        val files = listenReportFiles(
            resolver,
            treeUri,
            preferences.getString(MIRROR_ROOT_URI_PREFERENCE, null),
        )
        ListenReportWriter(
            readAcknowledgement = files::readAcknowledgement,
            produceReport = library::prepareListenReport,
            writeReport = files::writeReport,
        ).publish().onFailure { error ->
            Log.w(TAG, "Could not publish phone listening report", error)
        }
    }
}

internal fun LibraryWindowRange.toFfi() = FfiWindowRange(offset = offset, limit = limit)

internal fun FfiTrackWindow.toLibraryTracks() = LibraryWindow(
    total = total,
    rows = rows.map(TrackRow::toLibraryTrack),
    hasMore = hasMore,
)

private fun FfiAlbumWindow.toLibraryAlbums() = LibraryWindow(
    total = total,
    rows = rows.map(AlbumRow::toLibraryAlbum),
    hasMore = hasMore,
)

private fun FfiArtistWindow.toLibraryArtists() = LibraryWindow(
    total = total,
    rows = rows.map(ArtistRow::toLibraryArtist),
    hasMore = hasMore,
)

private fun TrackRow.toLibraryTrack() = LibraryTrack(
    id = id,
    uri = uri,
    title = title,
    artist = artist,
    album = album,
    durationMs = durationMs,
    playCount = playCount,
    rating = rating,
)

private fun AlbumRow.toLibraryAlbum() = LibraryAlbum(
    title = album,
    artist = albumArtist,
    representativeUri = representativeUri,
    trackCount = trackCount,
    year = year,
    totalDurationMs = totalDurationMs,
)

private fun ArtistRow.toLibraryArtist() = LibraryArtist(
    name = artist,
    trackCount = trackCount,
    albumCount = albumCount,
    representativeUri = representativeUri,
)
