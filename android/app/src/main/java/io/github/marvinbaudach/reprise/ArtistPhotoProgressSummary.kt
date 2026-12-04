package io.github.marvinbaudach.reprise

import android.content.res.Resources

internal fun artistPhotoProgressSummarySuffix(
    resources: Resources,
    progress: ArtistPhotoProgress?,
): String =
    when (progress?.phase) {
        null -> ""
        ArtistPhotoProgressPhase.PREPARING -> resources.getString(R.string.artist_photo_summary_preparing)
        ArtistPhotoProgressPhase.RUNNING -> resources.getString(
            R.string.artist_photo_summary_running,
            progress.done.toString(),
            progress.total.toString(),
        )
        ArtistPhotoProgressPhase.PAUSED -> ""
        ArtistPhotoProgressPhase.COMPLETE -> {
            if (progress.failed > 0L) {
                resources.getString(R.string.artist_photo_summary_failed, progress.failed.toString())
            } else {
                ""
            }
        }
    }
