package io.github.marvinbaudach.reprise

import androidx.annotation.StringRes

/**
 * How long the screen has to have been still before a tab nobody is looking at
 * is fetched. Long enough for the opening composition to be done with the main
 * thread, short enough to be over before a first swipe can plausibly land.
 */
internal const val NEIGHBOUR_PREFETCH_IDLE_MS = 400L

internal class BrowseReadJobs {
    var latestSearch = 0L
    var latestAlbumOpen = 0L
    var latestArtistOpen = 0L
}

internal sealed interface BrowseErrorOrigin {
    data class Tab(val tab: BrowseTab) : BrowseErrorOrigin
    data class Artist(val artist: LibraryArtist?) : BrowseErrorOrigin
    data class Album(val album: LibraryAlbum) : BrowseErrorOrigin
}

internal enum class BrowseTab(
    @StringRes val labelRes: Int,
    @StringRes val searchLabelRes: Int,
    @StringRes val noMatchRes: Int,
    val symbol: String,
) {
    TITLES(
        R.string.browse_tab_titles,
        R.string.browse_search_titles,
        R.string.browse_no_matching_titles,
        "library_music",
    ),
    ARTISTS(
        R.string.browse_tab_artists,
        R.string.browse_search_artists,
        R.string.browse_no_matching_artists,
        "artist",
    ),
    QUEUE(
        R.string.browse_tab_queue,
        R.string.browse_search_queue,
        R.string.browse_no_matching_queue,
        "queue_music",
    ),
}
