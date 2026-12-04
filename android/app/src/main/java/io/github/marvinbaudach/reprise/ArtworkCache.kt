package io.github.marvinbaudach.reprise

import androidx.compose.ui.graphics.ImageBitmap
import java.util.LinkedHashMap
import uniffi.reprise_android_ffi.AndroidArtworkSize

// A phone fits about 11 rows at the smallest 72 dp row height, so 128 real
// covers keep about ten screens of scrollback. A LIST cover is decoded from a
// PNG whose longest edge is at most 168 px (the measured 56 dp slot at 3x, and
// the thumbnail is never upscaled), and `BitmapFactory.decodeFile` hands back
// ARGB_8888, 4 bytes a pixel: at most 168 x 168 x 4 = 110 KiB a cover, so a
// full shelf is at most about 14 MiB. Pixel memory is native on API 26+, so it
// does not count against the Java heap limit: nothing but the low-memory
// killer bounds it, which is why [ArtworkCache.onTrimMemory] gives it back.
private const val LIST_ARTWORK_CAPACITY = 128
private const val NOW_PLAYING_ARTWORK_CAPACITY = 3
private const val ARTIST_DETAIL_ARTWORK_CAPACITY = 1

// Generated placeholders live on shelves of their own, so a screen of
// cover-less rows can never push a real cover out: drawing one again costs
// milliseconds, a real cover costs a provider read and a decode. They are
// ARGB_8888 too. A LIST placeholder is 168 px (110 KiB), so 32 of them are
// about 3.5 MiB. A NOW_PLAYING one is 1092 px (about 4.5 MiB): the pager shows
// three panels, and with two or three cover-less neighbours a shelf of one
// would evict a placeholder on every swipe and draw a 1092 px bitmap (and its
// fog) again, so that shelf holds three, about 13.5 MiB. An ARTIST_DETAIL one
// is 640 px (about 1.6 MiB) and its shelf holds one.
//
// Worst case, every shelf full: 14 + 3.5 + 13.5 (real now playing) + 13.5
// (placeholder now playing) + 3 (artist detail, real and placeholder), about
// 48 MiB of native pixels, plus the fog bitmaps.
private const val LIST_GENERATED_CAPACITY = 32
private const val NOW_PLAYING_GENERATED_CAPACITY = 3
private const val ARTIST_DETAIL_GENERATED_CAPACITY = 1

// ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW (10) and RUNNING_CRITICAL (15): the
// app is on screen and the system is short of memory. Both are deprecated since
// API 35, and the platform may no longer deliver them; they are handled for the
// releases that still do.
private const val TRIM_FOREGROUND_SHORTAGE_LEVEL = 10

// ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN, which fires each time the app leaves
// the screen, however briefly. It is the one level every release still delivers.
private const val TRIM_UI_HIDDEN_LEVEL = 20

// ComponentCallbacks2.TRIM_MEMORY_BACKGROUND: the process is on the LRU list.
private const val TRIM_EVERYTHING_LEVEL = 40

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
    private val trackRevisions = HashMap<String, Long>()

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

    /**
     * Shelves [visual]. A read that started at [startedAtRevision] of the track's
     * cover (see [trackRevision]) is refused when the cover changed since: it
     * decoded the old one, and putting it back would undo [dropTrackArtwork].
     */
    @Synchronized
    fun putArtwork(
        request: ArtworkRequest,
        visual: ArtworkVisual,
        startedAtRevision: Long? = null,
    ) {
        if (startedAtRevision != null && startedAtRevision != trackRevision(request.trackUri)) return
        visuals(request.size)[request.trackKey()] = visual
        resolvedFallbacks(request.size).remove(request.trackKey())
    }

    /** How often this track's cover was found to have changed; starts at zero. */
    @Synchronized
    fun trackRevision(trackUri: String): Long = trackRevisions[trackUri] ?: 0L

    /**
     * The track's cover changed: forgets what every size holds for it, real
     * covers and the placeholder it settled on alike, so the next read starts
     * from the provider. Placeholders themselves stay on their shelves; they are
     * keyed by title and artist and belong to no one track.
     */
    @Synchronized
    fun dropTrackArtwork(trackUri: String) {
        trackRevisions[trackUri] = trackRevision(trackUri) + 1
        visualShelves.values.forEach { visuals ->
            visuals.keys.removeAll { key -> key.trackUri == trackUri && key.kind == ArtworkKind.TRACK }
        }
        resolvedFallbackShelves.values.forEach { fallbacks ->
            fallbacks.keys.removeAll { key -> key.trackUri == trackUri && key.kind == ArtworkKind.TRACK }
        }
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

    /**
     * Gives memory back when the system asks for it ([ComponentCallbacks2]
     * levels), in steps that follow what coming back costs:
     *
     * - UI hidden (20): only the generated now-playing covers go, the 1092 px
     *   ones at 4.5 MiB each, which are redrawn in milliseconds. The app is left
     *   for a moment far more often than it is killed, and the list shelf and
     *   the list placeholders are what the user sees first on coming back: a
     *   thumbnail decode each, and a pop-in of every row if they are gone. They
     *   free little (about 17 MiB at the most) for that price.
     * - the app is on screen and short of memory (10, 15): the list shelf and
     *   every placeholder go too, the cheapest to rebuild — a thumbnail decode
     *   and a few milliseconds of drawing, the paths being remembered by
     *   [ArtworkPathMemo].
     * - a background candidate (40) and above, and a low-memory call: everything,
     *   the real now-playing and artist covers and the fogs included.
     *
     * Surfaces that are on screen hold their own bitmap and keep drawing.
     */
    @Synchronized
    fun onTrimMemory(level: Int) {
        when {
            level >= TRIM_EVERYTHING_LEVEL -> {
                visualShelves.values.forEach { it.clear() }
                fogs.clear()
                clearGenerated(AndroidArtworkSize.entries)
            }
            level >= TRIM_UI_HIDDEN_LEVEL -> clearGenerated(listOf(AndroidArtworkSize.NOW_PLAYING))
            level >= TRIM_FOREGROUND_SHORTAGE_LEVEL -> {
                visuals(AndroidArtworkSize.LIST).clear()
                clearGenerated(AndroidArtworkSize.entries)
            }
        }
    }

    /** The placeholders of [sizes] and the markers of the tracks that had settled on one. */
    private fun clearGenerated(sizes: List<AndroidArtworkSize>) {
        sizes.forEach { size ->
            generatedShelf(size).clear()
            resolvedFallbacks(size).clear()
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
