package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class LibraryTextTest {
    private val resources get() = RuntimeEnvironment.getApplication().resources

    // The app ships English only, so the wording must not depend on the device
    // locale's plural categories or digits: French treats 0 as "one", Russian
    // treats 21 as "one", Japanese has no singular and Arabic has its own digits.
    private fun assertEnglishCounts() {
        assertEquals("0 titles", resources.countLabel(CountNoun.TITLES, 0))
        assertEquals("1 title", resources.countLabel(CountNoun.TITLES, 1))
        assertEquals("21 titles", resources.countLabel(CountNoun.TITLES, 21))
        assertEquals("101 tracks queued", resources.countLabel(CountNoun.TRACKS_QUEUED, 101))
    }

    @Test
    @Config(qualifiers = "fr")
    fun countLabelsStayEnglishOnFrench() = assertEnglishCounts()

    @Test
    @Config(qualifiers = "ru")
    fun countLabelsStayEnglishOnRussian() = assertEnglishCounts()

    @Test
    @Config(qualifiers = "ja")
    fun countLabelsStayEnglishOnJapanese() = assertEnglishCounts()

    @Test
    @Config(qualifiers = "ar")
    fun countLabelsStayEnglishOnArabic() = assertEnglishCounts()

    @Test
    fun countLabelsUseTheSingularOnlyForOne() {
        assertEquals("0 tracks", resources.countLabel(CountNoun.TRACKS, 0))
        assertEquals("1 track", resources.countLabel(CountNoun.TRACKS, 1))
        assertEquals("2 tracks", resources.countLabel(CountNoun.TRACKS, 2))
    }

    @Test
    fun albumAndArtistDetailsUseTheSharedCountLabels() {
        val album = LibraryAlbum("One", "Artist", "content://one", 1, 2026, 58_000)
        val artist = LibraryArtist("Artist", 1, 1, "content://one")

        assertEquals("Artist • 2026 • 1 track", album.details(resources))
        assertEquals("1 album • 1 track", artist.details(resources))
    }
}
