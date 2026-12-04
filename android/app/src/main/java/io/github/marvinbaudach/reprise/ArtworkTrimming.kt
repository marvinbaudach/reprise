package io.github.marvinbaudach.reprise

import android.app.Application
import android.content.ComponentCallbacks2
import android.content.res.Configuration

/** The level `onLowMemory` stands for: the same as `ComponentCallbacks2.TRIM_MEMORY_COMPLETE`. */
private const val LOW_MEMORY_LEVEL = 80

/**
 * Hands the system's memory pressure to the cover cache. It lives on the
 * application context, beside the one library handle it serves, so it needs no
 * help from any activity and survives a rotation.
 */
private class ArtworkTrimming(
    private val cache: ArtworkCache,
) : ComponentCallbacks2 {
    override fun onTrimMemory(level: Int) = cache.onTrimMemory(level)

    @Suppress("OVERRIDE_DEPRECATION")
    override fun onLowMemory() = cache.onTrimMemory(LOW_MEMORY_LEVEL)

    override fun onConfigurationChanged(newConfig: Configuration) = Unit
}

internal fun registerArtworkTrimming(
    app: Application,
    cache: ArtworkCache = SharedArtworkCache,
) {
    app.registerComponentCallbacks(ArtworkTrimming(cache))
}
