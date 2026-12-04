package io.github.marvinbaudach.reprise

import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineName
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.reprise_android_ffi.AndroidArtworkSize

private const val TAG = "RepriseArtwork"

/**
 * Reads one track's cover off the main thread and hands it to the slot that
 * still wants it.
 *
 * Resolving is deliberately *not* part of listing tracks: a window is 200 rows
 * (`#253`), and reading 200 covers inside that query would stall the paging the
 * library screen depends on. One track, one lazy read, exactly like the desktop.
 *
 * A cover whose path comes from [artworkMemo] without a fresh read is checked
 * once afterwards, in the background ([ArtworkRevalidator]); when it turns out to
 * have changed, [coverRevision] moves and every surface of that track reads it
 * again.
 */
internal class TrackArtwork(
    private val resolve: (String, AndroidArtworkSize) -> String?,
    private val resolveArtistPortraitCached: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    private val resolveArtistPortraitFetched: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    private val resolveAlbumCoverFetched: (String, AndroidArtworkSize) -> String? = { _, _ -> null },
    private val forgetAlbumArtworkMisses: () -> Unit = {},
    private val decode: (String) -> android.graphics.Bitmap? = BitmapFactory::decodeFile,
    private val fallback: (String, String, Int) -> android.graphics.Bitmap = ::fallbackCoverBitmap,
    private val cache: ArtworkCache = SharedArtworkCache,
    private val artworkMemo: () -> ArtworkPathMemo? = ::currentArtworkMemo,
    private val dispatcher: CoroutineDispatcher = artworkListLane(),
    private val fullSizeDispatcher: CoroutineDispatcher = artworkFullSizeLane(),
    private val fetchDispatcher: CoroutineDispatcher = artworkFetchLane(),
    private val checkDispatcher: CoroutineDispatcher = artworkCheckLane(),
    private val onMainThread: (() -> Unit) -> Unit = { work ->
        Handler(Looper.getMainLooper()).post(work)
    },
) {
    private val job = SupervisorJob()
    private val scope = CoroutineScope(job + dispatcher + CoroutineName("reprise-artwork-list"))
    private val fullSizeJob = SupervisorJob()
    private val fullSizeScope =
        CoroutineScope(fullSizeJob + fullSizeDispatcher + CoroutineName("reprise-artwork-full"))
    private val fetchJob = SupervisorJob()
    private val fetchScope =
        CoroutineScope(fetchJob + fetchDispatcher + CoroutineName("reprise-artwork-fetch"))
    private val checkJob = SupervisorJob()
    private val checkScope =
        CoroutineScope(checkJob + checkDispatcher + CoroutineName("reprise-artwork-check"))

    /** The requests of the list lane that have no answer yet: all a re-check yields to. */
    private val pendingListRequests = AtomicInteger()
    private val coverRevisions = mutableStateMapOf<String, Long>()
    private val revalidator = ArtworkRevalidator(
        memo = artworkMemo,
        resolve = resolve,
        cache = cache,
        lane = checkScope,
        requestsPending = { pendingListRequests.get() > 0 },
        coverChanged = ::trackCoverChanged,
    )

    var artistPortraitRevision by mutableStateOf(0L)
        private set

    var albumCoverRevision by mutableStateOf(0L)
        private set

    var networkReturnRevision by mutableStateOf(0L)
        private set

    /**
     * How often [trackUri]'s cover was found to have changed since the app
     * started. A surface that keys an effect on it reads the track's cover again
     * when it moves; every other track's value stays put, so the effect of any
     * other track does not run. The values live in one snapshot map, though, so
     * a bump recomposes every host that read *any* track's revision — each such
     * host finds its own value unchanged and does nothing more. A change is rare
     * (once per changed cover and epoch), which is why one map is enough.
     */
    fun coverRevision(trackUri: String): Long = coverRevisions[trackUri] ?: 0L

    private fun trackCoverChanged(trackUri: String) = onMainThread {
        coverRevisions[trackUri] = coverRevision(trackUri) + 1
    }

    /**
     * Resolves `request` and delivers the image on the main thread — but only
     * while `gate` still admits it. The gate is checked before the work as
     * well: during a fling most queued requests belong to rows that are long
     * gone, and reading their covers would delay the ones on screen.
     */
    fun load(
        request: ArtworkRequest,
        gate: ArtworkRequestGate,
        deliver: (ImageBitmap?) -> Unit,
    ) = loadVisual(request, gate) { visual -> deliver(visual?.image) }

    /**
     * The full-size lane also derives the three bounded ambient colour fields.
     *
     * A read that throws is answered with the generated cover, unless
     * [placeholderOnFailure] is false: a surface that already shows a cover and
     * only wants to know what *replaces* it would take that placeholder for the
     * truth, so it is answered with nothing and keeps what it has.
     */
    fun loadVisual(
        request: ArtworkRequest,
        gate: ArtworkRequestGate,
        placeholderOnFailure: Boolean = true,
        deliver: (ArtworkVisual?) -> Unit,
    ) {
        val albumGeneration = cache.albumInvalidationGeneration()
        val coverRevision = cache.trackRevision(request.trackUri)
        cache.artwork(request)?.takeIf { cached -> cached.answers(request) }?.let { cached ->
            if (gate.accepts(request)) deliver(cached)
            // A real cover from a shelf may predate a scan that has not
            // confirmed it yet; the memo knows, and says so once.
            if (!cached.generated) revalidator.served(request)
            return
        }
        val lane = laneFor(request)
        if (!lane.isActive) {
            val rejected = RejectedExecutionException("artwork loader is shut down")
            Log.d(TAG, "Not loading artwork for ${request.trackUri}: the library is closing", rejected)
            return
        }
        val listRequest = lane === scope
        if (listRequest) pendingListRequests.incrementAndGet()
        lane.launch {
            if (!gate.accepts(request)) {
                return@launch
            }
            val visual = visualOrFallback(
                request,
                failure = "Could not read artwork for",
                fallbackFailure = "Could not generate artwork for",
                placeholderOnFailure = placeholderOnFailure,
            ) { resolveLocal(request, albumGeneration) }
            if (visual == null && request.mayDownloadTrackCover()) {
                downloadInBackground(request, gate, albumGeneration, coverRevision, deliver)
                return@launch
            }
            currentCoroutineContext().ensureActive()
            deliverToSlot(request, gate, coverRevision, visual, deliver)
        }.invokeOnCompletion { if (listRequest) pendingListRequests.decrementAndGet() }
    }

    /**
     * The network half of a track request whose local read found nothing. It
     * runs on its own lane, so a download that sits out its timeout never
     * queues ahead of another request's local read. The slot is answered once,
     * from here: it already shows the generated seed, so an intermediate
     * placeholder would only add a second delivery.
     */
    private fun downloadInBackground(
        request: ArtworkRequest,
        gate: ArtworkRequestGate,
        albumGeneration: Long,
        coverRevision: Long,
        deliver: (ArtworkVisual?) -> Unit,
    ) {
        if (!fetchScope.isActive) {
            val rejected = RejectedExecutionException("artwork loader is shut down")
            Log.d(TAG, "Not downloading artwork for ${request.trackUri}: the library is closing", rejected)
            return
        }
        fetchScope.launch {
            if (!gate.accepts(request)) {
                return@launch
            }
            val visual = visualOrFallback(
                request,
                failure = "Could not download artwork for",
                fallbackFailure = "Could not generate artwork for",
            ) { resolveDownloaded(request, albumGeneration) }
            currentCoroutineContext().ensureActive()
            deliverToSlot(request, gate, coverRevision, visual, deliver)
        }
    }

    /**
     * Answers the slot, unless the request's track changed its cover while it
     * was being read: what was read is the old cover, and the surface is already
     * reading the new one.
     */
    private suspend fun deliverToSlot(
        request: ArtworkRequest,
        gate: ArtworkRequestGate,
        coverRevision: Long,
        visual: ArtworkVisual?,
        deliver: (ArtworkVisual?) -> Unit,
    ) {
        currentCoroutineContext().ensureActive()
        if (!gate.accepts(request)) {
            return
        }
        if (request.kind == ArtworkKind.TRACK && cache.trackRevision(request.trackUri) != coverRevision) {
            return
        }
        onMainThread {
            if (gate.accepts(request)) {
                deliver(visual)
            }
        }
    }

    /**
     * Runs [read]; if it fails, answers with the generated cover instead, and
     * with null only when even that cannot be drawn — or when the caller asked
     * for no placeholder ([placeholderOnFailure]).
     *
     * Catching here is load-bearing rather than tidy: Android ends the
     * process for an exception that escapes *any* thread, and one of the
     * failures this catches is teardown itself — a read that reaches the
     * library handle after `MainActivity.onDestroy` closed it is refused
     * with `IllegalStateException`. See [shutdown].
     */
    private fun visualOrFallback(
        request: ArtworkRequest,
        failure: String,
        fallbackFailure: String,
        placeholderOnFailure: Boolean = true,
        read: () -> ArtworkVisual?,
    ): ArtworkVisual? = try {
        read()
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Throwable) {
        Log.w(TAG, "$failure ${request.trackUri}", error)
        if (placeholderOnFailure) {
            try {
                generatedVisual(request, resolved = false)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (fallbackError: Throwable) {
                Log.w(TAG, "$fallbackFailure ${request.trackUri}", fallbackError)
                null
            }
        } else {
            null
        }
    }

    private fun laneFor(request: ArtworkRequest): CoroutineScope = when {
        // An artist request that may download fetches inside its own read.
        request.kind == ArtworkKind.ARTIST && request.allowFetch -> fetchScope
        request.size == AndroidArtworkSize.LIST -> scope
        else -> fullSizeScope
    }

    /** Fills both cover and fog LRUs without claiming a visible slot. */
    fun prefetch(request: ArtworkRequest) {
        if (cache.artwork(request) != null) return
        val albumGeneration = cache.albumInvalidationGeneration()
        val lane = laneFor(request)
        if (!lane.isActive) {
            val rejected = RejectedExecutionException("artwork loader is shut down")
            Log.d(TAG, "Not prefetching artwork for ${request.trackUri}: the library is closing", rejected)
            return
        }
        lane.launch {
            val visual = visualOrFallback(
                request,
                failure = "Could not prefetch artwork for",
                fallbackFailure = "Could not generate prefetched artwork for",
            ) { resolveLocal(request, albumGeneration) }
                // A track that would first need a download is not warmed: prefetching
                // never starts one.
                ?: return@launch
            currentCoroutineContext().ensureActive()
            if (cache.fog(visual.image) == null) {
                val fog = prepareCoverFogBitmap(
                    visual.image.asAndroidBitmap(),
                    android.graphics.Color.BLACK,
                )
                cache.putFog(visual.image, fog)
            }
        }
    }

    /** Immediate composition seed: cached source first, generated cover otherwise. */
    fun seedVisual(request: ArtworkRequest): ArtworkVisual =
        cache.seedArtwork(request) ?: generatedVisual(request, resolved = false)

    /** Drops artist-only resolved entries after the portrait worker writes files. */
    fun artistPortraitsChanged() {
        cache.invalidateArtistArtwork()
        artistPortraitRevision += 1
    }

    internal fun albumCoversChanged() {
        forgetAlbumArtworkMisses()
        cache.invalidateAlbumArtwork()
        albumCoverRevision += 1
    }

    internal fun networkReturned() {
        networkReturnRevision += 1
    }

    /**
     * Everything that can be answered without the network. This itself returns
     * null in exactly one case: a track request that may download found nothing
     * locally, and [resolveDownloaded] is what is left.
     *
     * What [loadVisual] and [prefetch] see is that, *or* the null of
     * [visualOrFallback], which answers null when the read threw and the
     * placeholder could not be drawn either. A request that may download then
     * downloads — the one thing left to try — and any other request is answered
     * with null, which the surface shows as the plain placeholder.
     */
    private fun resolveLocal(request: ArtworkRequest, albumGeneration: Long): ArtworkVisual? {
        cache.artwork(request)?.takeIf { cached -> cached.answers(request) }?.let { return it }
        if (request.kind == ArtworkKind.ARTIST) return resolveArtist(request, albumGeneration)
        val coverRevision = cache.trackRevision(request.trackUri)
        val decoded = decodeRememberedCover(request)
        if (decoded != null) return realVisual(request, decoded, coverRevision)
        cache.resolvedArtworkAcrossSizes(request)?.let { return it }
        if (request.mayDownloadTrackCover()) return null
        return generatedVisual(
            request,
            resolved = true,
            resolvedAtAlbumGeneration = albumGeneration,
        )
    }

    /**
     * The thumbnail the memo (or the provider) names for [request], decoded.
     *
     * A remembered path is handed out without looking at the file, so a
     * thumbnail that Android purged while the process lives, or that is damaged,
     * decodes to nothing. That is forgotten and resolved again once, which
     * writes the thumbnail anew; if even that cannot be decoded the memo keeps a
     * miss for the key until the next scan instead of asking on every load.
     * Without a memo there is nothing to forget, so nothing is asked twice.
     */
    private fun decodeRememberedCover(request: ArtworkRequest): android.graphics.Bitmap? {
        val path = resolve(request.trackUri, request.size)
            .also { revalidator.served(request) }
            ?: return null
        decode(path)?.let { return it }
        val memo = artworkMemo() ?: return null
        val key = ArtworkPathKey(request.trackUri, request.size)
        memo.forgetPath(key, path)
        val again = resolve(request.trackUri, request.size) ?: return null
        decode(again)?.let { return it }
        memo.rejectPath(key, again)
        return null
    }

    private fun resolveDownloaded(request: ArtworkRequest, albumGeneration: Long): ArtworkVisual {
        val bitmap = fetchedAlbumCoverBitmap(request)
            ?: return generatedVisual(
                request,
                resolved = true,
                resolvedAtAlbumGeneration = albumGeneration,
            )
        return realVisual(request, bitmap)
    }

    private fun resolveArtist(request: ArtworkRequest, albumGeneration: Long): ArtworkVisual {
        val portraitPath = if (request.allowFetch) {
            resolveArtistPortraitFetched(request.artistName, request.size)
        } else {
            resolveArtistPortraitCached(request.artistName, request.size)
        }
        val portrait = portraitPath?.let(decode)
        if (portrait != null && request.refreshesArtistPortrait()) {
            cache.invalidateArtistArtwork(request)
        }
        return if (portrait != null) {
            realVisual(request, portrait)
        } else {
            generatedVisual(
                request,
                resolved = true,
                resolvedAtAlbumGeneration = albumGeneration,
            )
        }
    }

    private fun realVisual(
        request: ArtworkRequest,
        bitmap: android.graphics.Bitmap,
        coverRevision: Long? = null,
    ): ArtworkVisual =
        ArtworkVisual(
            image = bitmap.asImageBitmap(),
            ambientColors = if (request.size == AndroidArtworkSize.NOW_PLAYING) {
                extractAmbientArtworkColors(bitmap)
            } else {
                null
            },
        ).also { visual -> cache.putArtwork(request, visual, coverRevision) }

    /**
     * The one network-shaped resolution step: only for a track request that
     * asked for it (`allowFetch`, decision 9) — the now-playing rung and the
     * album detail page, never a list row, since a list request never sets
     * it (`ArtworkRequestGate.kt`).
     */
    private fun fetchedAlbumCoverBitmap(request: ArtworkRequest): android.graphics.Bitmap? {
        if (!request.allowFetch) return null
        val bitmap = resolveAlbumCoverFetched(request.trackUri, request.size)?.let(decode)
        if (bitmap != null) onMainThread(::albumCoversChanged)
        return bitmap
    }

    private fun generatedVisual(
        request: ArtworkRequest,
        resolved: Boolean,
        resolvedAtAlbumGeneration: Long = cache.albumInvalidationGeneration(),
    ): ArtworkVisual {
        cache.generated(request)?.let { visual ->
            if (resolved) {
                cache.putGenerated(
                    request,
                    visual,
                    resolved = true,
                    resolvedAtAlbumGeneration = resolvedAtAlbumGeneration,
                )
            }
            return visual
        }
        val bitmap = fallback(request.title, request.artist, request.size.fallbackSizePx())
        return ArtworkVisual(
            image = bitmap.asImageBitmap(),
            ambientColors = if (request.size == AndroidArtworkSize.NOW_PLAYING) {
                extractAmbientArtworkColors(bitmap)
            } else {
                null
            },
            generated = true,
        ).also { visual ->
            cache.putGenerated(
                request,
                visual,
                resolved,
                resolvedAtAlbumGeneration,
            )
        }
    }

    /**
     * Stops reading covers. It does not wait for the read in progress, and it
     * must not: a cover request that never finishes is a request whose loss
     * costs nothing, so discarding the queue is the whole point of stopping.
     *
     * That is where this parts company with [LibraryWrites.shutdown], which sits
     * beside it in `onDestroy` and briefly drains answered writes. The difference
     * is not how careful the two are, it is what they carry. An answered write has
     * to report exactly once; a cover is a read, and an abandoned read is
     * indistinguishable from a row that scrolled away.
     *
     * Cancelling both scopes is that discard and nothing more — it is not what
     * makes the close below it safe. Cancellation cannot stop a native call
     * already in progress, here or anywhere.
     *
     * What makes it safe is `MusicLibrary` itself. The generated bindings count
     * a handle's in-flight calls and free the Rust object only when the last one
     * is out, so a `trackArtwork` still running when the handle is closed keeps
     * it alive and frees it itself on the way out; and a read that starts after
     * the close is refused before it reaches native code, which [load] catches.
     * Both halves are pinned by `TrackArtworkTest`, because both are properties
     * of a generated file that a UniFFI upgrade rewrites.
     */
    fun shutdown() {
        scope.cancel()
        fullSizeScope.cancel()
        fetchScope.cancel()
        checkScope.cancel()
    }
}

/** No artwork unless an activity provides a reader — previews stay honest. */
internal val LocalTrackArtwork = staticCompositionLocalOf<TrackArtwork?> { null }

internal data class ArtworkVisual(
    val image: ImageBitmap,
    val ambientColors: AmbientArtworkColors?,
    val generated: Boolean = false,
)

/**
 * A track's cover, or its deterministic generated cover while one resolves.
 * Tracks without local artwork keep the generated image: nothing is downloaded.
 *
 * [decorative] drops the cover's own description for the covers that sit inside
 * a node which already announces the track. A content description anywhere
 * under such a node is merged into it and then wins over the merged title and
 * artist, so a described cover there would be the *only* thing a screen reader
 * reads out.
 */
@Composable
internal fun TrackCover(
    trackUri: String,
    title: String = "",
    artist: String = "",
    size: Int,
    modifier: Modifier = Modifier,
    artworkSize: AndroidArtworkSize = AndroidArtworkSize.LIST,
    shape: Shape? = null,
    decorative: Boolean = false,
) {
    val visual = rememberTrackArtworkVisual(trackUri, artworkSize, title, artist)
    ArtworkCover(visual, size, modifier, shape, decorative)
}

@Composable
internal fun rememberTrackArtworkVisual(
    trackUri: String,
    artworkSize: AndroidArtworkSize,
    title: String = "",
    artist: String = "",
    allowFetch: Boolean = false,
): ArtworkVisual? {
    val artwork = LocalTrackArtwork.current
    val gate = remember { ArtworkRequestGate() }
    val albumRevisionGate = remember { ArtworkRequestGate() }
    val networkRevisionGate = remember { ArtworkRequestGate() }
    val request = remember(trackUri, artworkSize, title, artist, allowFetch) {
        ArtworkRequest(trackUri, artworkSize, title, artist, allowFetch = allowFetch)
    }
    var visual by remember(request, artwork) {
        mutableStateOf(artwork?.seedVisual(request))
    }
    val albumCoverRevision = artwork?.albumCoverRevision ?: 0L
    val enteredAtAlbumRevision = remember(request, artwork) { albumCoverRevision }
    val networkReturnRevision = artwork?.networkReturnRevision ?: 0L
    val enteredAtNetworkRevision = remember(request, artwork) { networkReturnRevision }
    val coverRevisionGate = remember { ArtworkRequestGate() }
    val coverRevision = artwork?.coverRevision(trackUri) ?: 0L
    val enteredAtCoverRevision = remember(request, artwork) { coverRevision }
    DisposableEffect(request, artwork) {
        val admitted = gate.begin(trackUri, artworkSize, title, artist, allowFetch = allowFetch)
        artwork?.loadVisual(admitted, gate) { loaded ->
            visual = visual.withoutGeneratedDowngrade(loaded)
        }
        onDispose { gate.invalidate(admitted) }
    }
    DisposableEffect(request, artwork, albumCoverRevision) {
        val admitted = if (
            artwork != null &&
            albumCoverRevision != enteredAtAlbumRevision &&
            visual?.generated == true
        ) {
            albumRevisionGate.begin(
                trackUri,
                artworkSize,
                title,
                artist,
                allowFetch = false,
            ).also { localRequest ->
                artwork.loadVisual(localRequest, albumRevisionGate) { loaded ->
                    visual = visual.withoutGeneratedDowngrade(loaded)
                }
            }
        } else {
            null
        }
        onDispose {
            if (admitted != null) albumRevisionGate.invalidate(admitted)
        }
    }
    // The track's cover turned out to have changed (a re-check of what was served
    // from the memo): read it again and take whatever comes, a real cover or the
    // placeholder of a cover that is really gone, because the one on screen is
    // known to be wrong. A read that merely failed answers nothing, so the cover
    // stays rather than giving way to a placeholder the library did not ask for.
    // A fresh gate request keeps a row recycled meanwhile from being answered.
    DisposableEffect(request, artwork, coverRevision) {
        val admitted = if (artwork != null && coverRevision != enteredAtCoverRevision) {
            coverRevisionGate.begin(
                trackUri,
                artworkSize,
                title,
                artist,
                allowFetch = false,
            ).also { rereadRequest ->
                artwork.loadVisual(
                    rereadRequest,
                    coverRevisionGate,
                    placeholderOnFailure = false,
                ) { loaded ->
                    if (loaded != null) visual = loaded
                }
            }
        } else {
            null
        }
        onDispose {
            if (admitted != null) coverRevisionGate.invalidate(admitted)
        }
    }
    DisposableEffect(request, artwork, networkReturnRevision) {
        val admitted = if (
            artwork != null &&
            allowFetch &&
            networkReturnRevision != enteredAtNetworkRevision &&
            visual?.generated == true
        ) {
            networkRevisionGate.begin(
                trackUri,
                artworkSize,
                title,
                artist,
                allowFetch = true,
            ).also { retryRequest ->
                artwork.loadVisual(retryRequest, networkRevisionGate) { loaded ->
                    val outcome = if (loaded?.generated == false) "hit" else "empty"
                    Log.i(
                        COVER_RETRY_TAG,
                        "Network-return cover fetch ${trackUri.shortenedForLog()}: $outcome",
                    )
                    visual = visual.withoutGeneratedDowngrade(loaded)
                }
            }
        } else {
            null
        }
        onDispose {
            if (admitted != null) networkRevisionGate.invalidate(admitted)
        }
    }
    return visual
}

@Composable
internal fun ArtworkCover(
    visual: ArtworkVisual?,
    size: Int,
    modifier: Modifier = Modifier,
    shape: Shape? = null,
    decorative: Boolean = false,
) {
    val cover = visual?.image
    if (cover == null) {
        CoverPlaceholder(size, shape, decorative, modifier)
        return
    }
    Image(
        bitmap = cover,
        contentDescription = if (decorative) null else "Album artwork",
        contentScale = ContentScale.Crop,
        modifier = modifier
            .size(size.dp)
            .clip(shape ?: MaterialTheme.shapes.small),
    )
}

/**
 * Two reads at once for the rows on screen: after a cold start every one of
 * them waits on a document provider, and the second thread halves that wait.
 * `MusicLibrary.trackArtwork` holds no library lock beyond cloning the tree
 * handle, publishes thumbnails through unique temporary files, and already runs
 * concurrently from the full-size lane, so no further serialisation is needed.
 */
@OptIn(ExperimentalCoroutinesApi::class)
private fun artworkListLane(): CoroutineDispatcher = Dispatchers.IO.limitedParallelism(2)

@OptIn(ExperimentalCoroutinesApi::class)
private fun artworkFullSizeLane(): CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)

/**
 * Downloads wait on the network for as long as their timeout, so they get a
 * lane that no local read ever queues behind. One thread, not two: the core
 * checks for a local cover before it downloads and records an attempt only once
 * it finished, so the previous, current and next panels of one album — all of
 * which miss locally at the same time — rely on running one after the other. The
 * first download lands the cover and the other two find it on disk without
 * touching the network.
 */
@OptIn(ExperimentalCoroutinesApi::class)
private fun artworkFetchLane(): CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)

/**
 * Only an artist request that just fetched invalidates the portrait shelves
 * ([ArtworkCache.invalidateArtistArtwork]) — the cache-bypass decision above
 * is the wider `allowFetch` check, which also covers a track request.
 */
private fun ArtworkRequest.refreshesArtistPortrait(): Boolean =
    kind == ArtworkKind.ARTIST && allowFetch

private fun ArtworkRequest.mayDownloadTrackCover(): Boolean =
    allowFetch && kind == ArtworkKind.TRACK

/**
 * Whether this cached visual settles [request] without another read.
 *
 * A request that may not download trusts whatever is cached. One that may
 * (`allowFetch`) never trusts a cached *placeholder*: a miss it remembered
 * permanently would make the B3 backfill's later download, or a transient
 * failure the FFI never memoises, unreachable from here. Re-resolving is safe
 * — the FFI side already memoises a definitive miss per process. A real track
 * cover, though, has nothing left to find (NET-7a: a surface that already shows
 * a real cover is not read again), so it answers an `allowFetch` request too.
 *
 * Artist requests keep the re-resolve: their fetch publishes the portrait
 * credit and refreshes the other artist shelves as a side effect.
 */
private fun ArtworkVisual.answers(request: ArtworkRequest): Boolean =
    !request.allowFetch || (!generated && request.kind == ArtworkKind.TRACK)

private fun String.shortenedForLog(): String = takeLast(48)

private fun ArtworkVisual?.withoutGeneratedDowngrade(loaded: ArtworkVisual?): ArtworkVisual? =
    if (loaded?.generated == true && this?.generated == false) this else loaded

private fun AndroidArtworkSize.fallbackSizePx(): Int = when (this) {
    AndroidArtworkSize.LIST -> 168
    AndroidArtworkSize.NOW_PLAYING -> 1_092
    AndroidArtworkSize.ARTIST_DETAIL -> 640
}
