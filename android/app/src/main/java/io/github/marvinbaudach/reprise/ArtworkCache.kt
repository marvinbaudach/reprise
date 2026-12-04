package io.github.marvinbaudach.reprise

import androidx.compose.ui.graphics.ImageBitmap
import java.util.LinkedHashMap
import uniffi.reprise_android_ffi.AndroidArtworkSize

// A phone fits about 11 rows at the smallest 72 dp row height, so 128 real
// covers keep about ten screens of scrollback. A LIST cover is decoded from a
// PNG whose longest edge is at most 168 px (the measured 56 dp slot at 3x, and
// the thumbnail is never upscaled), and `BitmapFactory.decodeFile` hands back
// ARGB_8888, 4 bytes a pixel: at most 168 x 168 x 4 = 110 KiB a cover, so a
// full shelf is at most about 14 MiB — a small part of the app's heap, and the
// price of not reading a document provider again on every scroll back.
private const val LIST_ARTWORK_CAPACITY = 128
private const val NOW_PLAYING_ARTWORK_CAPACITY = 3
private const val ARTIST_DETAIL_ARTWORK_CAPACITY = 1

// Generated placeholders live on shelves of their own, so a screen of
// cover-less rows can never push a real cover out: drawing one again costs
// milliseconds, a real cover costs a provider read and a decode. They are
// ARGB_8888 too. A LIST placeholder is 168 px (110 KiB), so 32 of them are
// about 3.5 MiB. A NOW_PLAYING one is 1092 px (about 4.5 MiB) and an
// ARTIST_DETAIL one 640 px (about 1.6 MiB): those shelves hold one each, on
// top of the real ones, and no more.
private const val LIST_GENERATED_CAPACITY = 32
private const val NOW_PLAYING_GENERATED_CAPACITY = 1
private const val ARTIST_DETAIL_GENERATED_CAPACITY = 1

private data class TrackArtworkKey(
    val trackUri: String,
    val size: AndroidArtworkSize,
    val kind: ArtworkKind,
)

private data class GeneratedArtworkKey(
    val title: String,
    val artist: String,
    val size: AndroidArtworkSize,
    val kind: ArtworkKind,
)

private class ArtworkIdentity(
    private val image: ImageBitmap,
) {
    override fun equals(other: Any?): Boolean =
        other is ArtworkIdentity && image === other.image

    override fun hashCode(): Int = System.identityHashCode(image)
}

internal data class ArtworkCacheStats(
    val hits: Long,
    val misses: Long,
)

/**
 * Small synchronized LRUs shared by the list, player and prefetch workers. Real
 * covers and generated placeholders sit on separate shelves per size.
 */
internal class ArtworkCache(
    private val listArtworkCapacity: Int = LIST_ARTWORK_CAPACITY,
    private val nowPlayingArtworkCapacity: Int = NOW_PLAYING_ARTWORK_CAPACITY,
    private val artistDetailArtworkCapacity: Int = ARTIST_DETAIL_ARTWORK_CAPACITY,
    private val fogCapacity: Int = 6,
    listGeneratedCapacity: Int = LIST_GENERATED_CAPACITY,
    nowPlayingGeneratedCapacity: Int = NOW_PLAYING_GENERATED_CAPACITY,
    artistDetailGeneratedCapacity: Int = ARTIST_DETAIL_GENERATED_CAPACITY,
) {
    init {
        require(listArtworkCapacity > 0)
        require(nowPlayingArtworkCapacity > 0)
        require(artistDetailArtworkCapacity > 0)
        require(fogCapacity > 0)
        require(listGeneratedCapacity > 0)
        require(nowPlayingGeneratedCapacity > 0)
        require(artistDetailGeneratedCapacity > 0)
    }

    private val visualShelves = mapOf(
        AndroidArtworkSize.LIST to
            lruMap<TrackArtworkKey, ArtworkVisual>(listArtworkCapacity),
        AndroidArtworkSize.NOW_PLAYING to
            lruMap<TrackArtworkKey, ArtworkVisual>(nowPlayingArtworkCapacity),
        AndroidArtworkSize.ARTIST_DETAIL to
            lruMap<TrackArtworkKey, ArtworkVisual>(artistDetailArtworkCapacity),
    )
    private val generatedShelves = mapOf(
        AndroidArtworkSize.LIST to
            lruMap<GeneratedArtworkKey, ArtworkVisual>(listGeneratedCapacity),
        AndroidArtworkSize.NOW_PLAYING to
            lruMap<GeneratedArtworkKey, ArtworkVisual>(nowPlayingGeneratedCapacity),
        AndroidArtworkSize.ARTIST_DETAIL to
            lruMap<GeneratedArtworkKey, ArtworkVisual>(artistDetailGeneratedCapacity),
    )
    private val resolvedFallbackShelves = mapOf(
        AndroidArtworkSize.LIST to
            lruMap<TrackArtworkKey, GeneratedArtworkKey>(listArtworkCapacity),
        AndroidArtworkSize.NOW_PLAYING to
            lruMap<TrackArtworkKey, GeneratedArtworkKey>(nowPlayingArtworkCapacity),
        AndroidArtworkSize.ARTIST_DETAIL to
            lruMap<TrackArtworkKey, GeneratedArtworkKey>(artistDetailArtworkCapacity),
    )
    private val fogs = lruMap<ArtworkIdentity, CoverFogBitmap>(fogCapacity)
    private var artworkHits = 0L
    private var artworkMisses = 0L
    private var albumInvalidationGeneration = 0L

    @Synchronized
    fun artwork(request: ArtworkRequest): ArtworkVisual? {
        val sourceKey = request.trackKey()
        val visuals = visuals(request.size)
        val resolvedFallbacks = resolvedFallbacks(request.size)
        visuals[sourceKey]?.let { visual ->
            artworkHits += 1
            return visual
        }
        val fallbackKey = resolvedFallbacks[sourceKey]
        val visual = fallbackKey?.let(generatedShelf(request.size)::get)
        if (visual == null) {
            artworkMisses += 1
            if (fallbackKey != null) resolvedFallbacks.remove(sourceKey)
        } else {
            artworkHits += 1
        }
        return visual
    }

    @Synchronized
    fun artworkStats() = ArtworkCacheStats(hits = artworkHits, misses = artworkMisses)

    /**
     * Best immediate visual for a surface that will still resolve its own size.
     * Reusing another size here keeps list-to-detail navigation continuous;
     * [artwork] stays exact-size so this seed can never suppress that resolve.
     */
    @Synchronized
    fun seedArtwork(request: ArtworkRequest): ArtworkVisual? {
        artwork(request)?.let { return it }
        resolvedArtworkAcrossSizes(request)?.let { visual ->
            artworkHits += 1
            return visual
        }
        val fallbackKey = resolvedFallbackShelves.values
            .asSequence()
            .flatMap { fallbacks -> fallbacks.entries.asSequence() }
            .lastOrNull { (key, _) -> key.matchesIdentity(request) }
            ?.value
        fallbackKey?.let { key ->
            generatedShelf(key.size)[key]?.let { visual ->
                artworkHits += 1
                return visual
            }
        }
        val generatedKey = generatedShelves.values
            .asSequence()
            .flatMap { generated -> generated.keys.asSequence() }
            .lastOrNull { key -> key.matchesIdentity(request) }
        return generatedKey?.let { key -> generatedShelf(key.size)[key] }.also { visual ->
            if (visual != null) artworkHits += 1
        }
    }

    /**
     * This track's real cover at whatever size some shelf already holds it.
     *
     * Two callers need the same answer for opposite reasons. [seedArtwork] uses
     * it to put a cover on screen immediately while the exact size still
     * resolves. The full-size read uses it to refuse a downgrade: a read that
     * comes back empty must not hand a generated cover to a track whose real one
     * is already in memory, because the viewer sees that as the cover appearing
     * and then falling back to the note.
     *
     * It deliberately ignores generated entries. A generated cover is never a
     * reason to keep another size's answer.
     */
    @Synchronized
    fun resolvedArtworkAcrossSizes(request: ArtworkRequest): ArtworkVisual? {
        val sourceKey = visualShelves.values
            .asSequence()
            .flatMap { visuals -> visuals.keys.asSequence() }
            .lastOrNull { key -> key.matchesIdentity(request) }
            ?: return null
        return visuals(sourceKey.size)[sourceKey]
    }

    @Synchronized
    fun putArtwork(request: ArtworkRequest, visual: ArtworkVisual) {
        visuals(request.size)[request.trackKey()] = visual
        resolvedFallbacks(request.size).remove(request.trackKey())
    }

    @Synchronized
    fun invalidateArtistArtwork(request: ArtworkRequest) {
        if (request.kind != ArtworkKind.ARTIST) return
        visualShelves.values.forEach { visuals ->
            visuals.keys.removeAll { key ->
                key.trackUri == request.trackUri && key.kind == ArtworkKind.ARTIST
            }
        }
        resolvedFallbackShelves.values.forEach { fallbacks ->
            fallbacks.keys.removeAll { key ->
                key.trackUri == request.trackUri && key.kind == ArtworkKind.ARTIST
            }
        }
    }

    @Synchronized
    fun invalidateArtistArtwork() {
        visualShelves.values.forEach { visuals ->
            visuals.keys.removeAll { key -> key.kind == ArtworkKind.ARTIST }
        }
        resolvedFallbackShelves.values.forEach { fallbacks ->
            fallbacks.keys.removeAll { key -> key.kind == ArtworkKind.ARTIST }
        }
    }

    /** Makes every resolved track placeholder eligible for a local re-read. */
    @Synchronized
    fun invalidateAlbumArtwork() {
        albumInvalidationGeneration += 1
        resolvedFallbackShelves.values.forEach { fallbacks ->
            fallbacks.keys.removeAll { key -> key.kind == ArtworkKind.TRACK }
        }
    }

    @Synchronized
    fun albumInvalidationGeneration(): Long = albumInvalidationGeneration

    @Synchronized
    fun generated(request: ArtworkRequest): ArtworkVisual? =
        generatedShelf(request.size)[request.generatedKey()]

    @Synchronized
    fun putGenerated(
        request: ArtworkRequest,
        visual: ArtworkVisual,
        resolved: Boolean = false,
        resolvedAtAlbumGeneration: Long = albumInvalidationGeneration,
    ) {
        val generatedKey = request.generatedKey()
        generatedShelf(request.size)[generatedKey] = visual
        if (
            resolved &&
            (request.kind != ArtworkKind.TRACK ||
                resolvedAtAlbumGeneration == albumInvalidationGeneration)
        ) {
            resolvedFallbacks(request.size)[request.trackKey()] = generatedKey
        }
    }

    @Synchronized
    fun fog(image: ImageBitmap): CoverFogBitmap? = fogs[ArtworkIdentity(image)]

    @Synchronized
    fun putFog(image: ImageBitmap, fog: CoverFogBitmap) {
        fogs[ArtworkIdentity(image)] = fog
    }

    private fun ArtworkRequest.trackKey() = TrackArtworkKey(trackUri, size, kind)

    private fun ArtworkRequest.generatedKey() = GeneratedArtworkKey(
        title = title.trim().lowercase(),
        artist = artist.trim().lowercase(),
        size = size,
        kind = kind,
    )

    private fun visuals(size: AndroidArtworkSize) = visualShelves.getValue(size)

    private fun generatedShelf(size: AndroidArtworkSize) = generatedShelves.getValue(size)

    private fun resolvedFallbacks(size: AndroidArtworkSize) =
        resolvedFallbackShelves.getValue(size)

    private fun TrackArtworkKey.matchesIdentity(request: ArtworkRequest): Boolean =
        trackUri == request.trackUri && kind == request.kind

    private fun GeneratedArtworkKey.matchesIdentity(request: ArtworkRequest): Boolean =
        title == request.title.trim().lowercase() &&
            artist == request.artist.trim().lowercase() &&
            kind == request.kind

    private fun <K, V> lruMap(capacity: Int) =
        object : LinkedHashMap<K, V>(capacity + 1, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K, V>?): Boolean =
                size > capacity
        }
}

internal val SharedArtworkCache = ArtworkCache()
