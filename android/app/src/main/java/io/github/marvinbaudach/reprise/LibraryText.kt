package io.github.marvinbaudach.reprise

import android.content.res.Resources
import androidx.annotation.StringRes
import java.util.Locale

/**
 * The short strings the library surface builds out of its rows.
 *
 * They live together because three different surfaces read them — the track
 * row, the album list, the artist list — and a duration is formatted by the
 * mini player and the Now Playing sheet as well.
 */

internal fun LibraryTrack.details(resources: Resources): String =
    listOf(artist, album).filter(String::isNotBlank).joinToString(" • ").ifBlank {
        resources.getString(R.string.track_unknown_artist)
    }

internal fun LibraryAlbum.details(resources: Resources): String = buildList {
    add(artist.ifBlank { resources.getString(R.string.track_unknown_artist) })
    year?.let { add(it.toString()) }
    add(resources.countLabel(CountNoun.TRACKS, trackCount))
}.joinToString(" • ")

internal fun LibraryArtist.details(resources: Resources): String =
    "${resources.countLabel(CountNoun.ALBUMS, albumCount)} • " +
        resources.countLabel(CountNoun.TRACKS, trackCount)

/**
 * A counted noun as two format strings, each taking the count as `%1$s`.
 *
 * The singular is chosen here, for exactly one, and not by a `<plurals>`
 * resource: those pick their quantity by the device locale's rules, so French
 * would say "0 title" and Russian "21 title" over the English text. The number
 * is passed as text for the same reason, so a locale's own digits cannot
 * replace the ASCII ones. A real translation can move to `<plurals>` together
 * with these helpers.
 */
internal class CountNoun(@StringRes val singular: Int, @StringRes val plural: Int) {
    companion object {
        val ALBUMS = CountNoun(R.string.library_albums_one, R.string.library_albums_other)
        val ARTISTS = CountNoun(R.string.library_artists_one, R.string.library_artists_other)
        val PLAYS = CountNoun(R.string.play_count_description_one, R.string.play_count_description_other)
        val TITLES = CountNoun(R.string.library_titles_one, R.string.library_titles_other)
        val TRACKS = CountNoun(R.string.library_tracks_one, R.string.library_tracks_other)
        val UPCOMING_TRACKS =
            CountNoun(R.string.queue_upcoming_tracks_one, R.string.queue_upcoming_tracks_other)
        val TRACKS_QUEUED =
            CountNoun(R.string.menu_tracks_queued_one, R.string.menu_tracks_queued_other)
    }
}

/** "N noun", with the singular for exactly one and the plural otherwise. */
internal fun Resources.countLabel(noun: CountNoun, count: Long): String =
    getString(if (count == 1L) noun.singular else noun.plural, count.toString())

/**
 * Formats a duration as `m:ss`, or `h:mm:ss` once the hour mark is reached.
 *
 * This is the Kotlin half of a rule that also exists in Rust as
 * `reprise_core::format::format_duration`. The two must agree: the same track
 * shows its length on the desktop and on the phone, and an album total or a
 * podcast episode routinely passes the hour mark.
 *
 * What holds them together is `scripts/check-duration-format-parity.sh`, run
 * from the architecture gate. It reads the assertions out of both
 * `crates/reprise-core/src/format.rs` and `DurationFormatTest` and fails if a
 * case the Rust side pins is missing or different here. Adding a case in Rust
 * without adding it here is a red gate, not a silent divergence.
 *
 * `Locale.ROOT` is deliberate: the Rust side emits ASCII digits, and a
 * locale-dependent `%d` would render them differently on the phone than on the
 * desktop for the same track.
 */
internal fun formatDuration(durationMs: Long): String {
    val totalSeconds = durationMs.coerceAtLeast(0) / 1_000
    val hours = totalSeconds / 3_600
    val minutes = (totalSeconds % 3_600) / 60
    val seconds = totalSeconds % 60
    return if (hours > 0) {
        String.format(Locale.ROOT, "%d:%02d:%02d", hours, minutes, seconds)
    } else {
        String.format(Locale.ROOT, "%d:%02d", minutes, seconds)
    }
}

internal fun Throwable.browseDetail(action: String): String =
    "Could not $action: ${message ?: javaClass.simpleName}"
