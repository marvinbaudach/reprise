package io.github.marvinbaudach.reprise

import android.content.res.Resources

/**
 * The count line under the tab bar, as a function the caller reads where it is
 * drawn: the tab the bar marks can change mid-swipe, and only the line should
 * be invalidated by it.
 */
internal fun browseSummary(
    resources: Resources,
    shownTab: () -> BrowseTab,
    loadedTabs: Set<BrowseTab>,
    selectedTab: BrowseTab,
    visibleTitles: LibraryWindow<LibraryTrack>,
    selectedAlbum: AlbumTrackList?,
    selectedArtist: ArtistTrackList?,
    visibleArtists: LibraryWindow<LibraryArtist>,
): () -> String = {
    // A tab that is not loaded yet carries the unfiltered library total from
    // `withoutRows()`, which would not match an active search. Until the marked
    // tab is loaded the line keeps answering for the one that is.
    val counted = shownTab()
        .takeIf { it == BrowseTab.QUEUE || it in loadedTabs }
        ?: selectedTab
    when (counted) {
        BrowseTab.TITLES -> visibleTitles.totalCountLabel(resources, CountNoun.TITLES)
        BrowseTab.ARTISTS -> selectedAlbum?.tracks
            ?.totalCountLabel(resources, CountNoun.TRACKS)
            ?: selectedArtist?.artist?.details(resources)
            ?: visibleArtists.totalCountLabel(resources, CountNoun.ARTISTS)
        BrowseTab.QUEUE -> resources.getString(R.string.browse_tab_queue)
    }
}
