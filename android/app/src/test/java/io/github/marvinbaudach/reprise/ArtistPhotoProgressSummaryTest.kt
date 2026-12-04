package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class ArtistPhotoProgressSummaryTest {
    private val resources get() = RuntimeEnvironment.getApplication().resources

    @Test
    fun net_7e_everyPhaseMapsToItsSummarySuffixWithAndWithoutFailures() {
        val cases = listOf(
            progress(ArtistPhotoProgressPhase.PREPARING) to " · Preparing artwork",
            progress(ArtistPhotoProgressPhase.PREPARING, failed = 2) to " · Preparing artwork",
            progress(ArtistPhotoProgressPhase.RUNNING) to " · Artwork 3/8",
            progress(ArtistPhotoProgressPhase.RUNNING, failed = 2) to " · Artwork 3/8",
            progress(ArtistPhotoProgressPhase.PAUSED) to "",
            progress(ArtistPhotoProgressPhase.PAUSED, failed = 2) to "",
            progress(ArtistPhotoProgressPhase.COMPLETE) to "",
            progress(ArtistPhotoProgressPhase.COMPLETE, failed = 2) to " · 2 without a photo",
        )

        cases.forEach { (progress, expected) ->
            assertEquals(expected, artistPhotoProgressSummarySuffix(resources, progress))
        }
        assertEquals("", artistPhotoProgressSummarySuffix(resources, null))
    }

    private fun progress(
        phase: ArtistPhotoProgressPhase,
        failed: Long = 0,
    ) = ArtistPhotoProgress(
        runId = 7,
        phase = phase,
        done = 3,
        failed = failed,
        total = 8,
    )
}
