package io.github.marvinbaudach.reprise

import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import android.util.Log
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.core.graphics.withTranslation
import io.github.marvinbaudach.reprise.ui.theme.AmbientTrueBlack
import io.github.marvinbaudach.reprise.ui.theme.spectralColour
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import uniffi.reprise_android_ffi.AndroidBassPressure
import uniffi.reprise_android_ffi.AndroidVisualEngine
import uniffi.reprise_android_ffi.AndroidVisualEngineInterface
import uniffi.reprise_android_ffi.AndroidVisualFrame

internal interface VisualSceneEngine : AutoCloseable {
    fun setAccent(red: Float, green: Float, blue: Float)
    fun setPlaying(playing: Boolean)
    fun noteTrackChanged()
    fun ingestBands(bands: FloatArray)

    /**
     * The engine's currently displayed bar values. A panel taking over the
     * live slot during a swipe gets a new lease over the shared live engine.
     * Its explicit `noteTrackChanged()` resets that engine's CAVA history; the
     * shape it carries across that reset is [adoptableBands], read before the
     * reset (see [shouldAdoptLiveShape]), because the display may already have
     * decayed.
     */
    fun currentBands(): FloatArray = FloatArray(0)

    /**
     * The shape a panel taking over the live slot should adopt: the last bars live audio drew,
     * which survives a stop or a transport blip that has already decayed [currentBands] by the
     * time the new panel composes. Falls back to [currentBands] when no live audio has drawn, or
     * when the last live shape is older than the stale-audio window plus the transport's answer
     * grace (a song that ended or stalled long ago).
     */
    fun adoptableBands(): FloatArray = currentBands()

    /** Whether [adoptableBands] is the last live shape rather than the [currentBands] fallback. */
    fun adoptableBandsAreLive(): Boolean = false

    /** Seeds a freshly created engine with another engine's [adoptableBands]. */
    fun adoptShape(bands: FloatArray) = Unit
    fun hasLiveAudio(): Boolean = false
    fun bassPressure(): VisualBassPressure = VisualBassPressure.SILENT
    fun tick()
    // This list seam keeps Strand-B test engines compatible; real callers must use sceneBytes(),
    // so the default throws instead of turning an accidental production call into an empty frame.
    fun scene(width: Float, height: Float): List<Float> = throw UnsupportedOperationException(
        "VisualSceneEngine.scene() is a test seam; use sceneBytes()",
    )
    fun sceneBytes(width: Float, height: Float): ByteArray = scene(width, height).toFloatBytes()

    /**
     * The same scene as [sceneBytes], painted in the given accent instead of the
     * engine's own. A neighbour panel mirrors the live panel's engine this way
     * during a swipe, in its own cover's colour, without a second analysis.
     */
    fun sceneBytesTinted(
        width: Float,
        height: Float,
        red: Float,
        green: Float,
        blue: Float,
    ): ByteArray = sceneBytes(width, height)
}

internal data class VisualBassPressure(
    val levelDbfs: Float,
    val baselineDbfs: Float,
    val impact: Float,
    val aura: Float,
    val kick: Float,
    val pressure: Float,
) {
    companion object {
        val SILENT = VisualBassPressure(
            levelDbfs = -140f,
            baselineDbfs = -140f,
            impact = 0f,
            aura = 0f,
            kick = 0f,
            pressure = 0f,
        )
    }
}

internal fun interface VisualSceneEngineFactory {
    fun create(): VisualSceneEngine
}

internal val LocalVisualSceneEngineFactory = staticCompositionLocalOf<VisualSceneEngineFactory> {
    NativeVisualSceneEngineFactory
}

internal object NativeVisualSceneEngineFactory : VisualSceneEngineFactory {
    override fun create(): VisualSceneEngine = NativeVisualSceneEngine(AndroidVisualEngine())
}

/**
 * The phone-side owner of one native visual engine.
 *
 * Every call below crosses the UniFFI/JNA boundary, which costs more than the
 * Rust behind many of them, and this class runs on the UI thread once per
 * display frame. So a frame costs two crossings: [tick] advances the engine
 * and brings back what [hasLiveAudio] and [bassPressure] would be asked next
 * (kept in [sampledFrame] and served from there for [FRAME_ANSWER_MAX_AGE_NANOS]),
 * and the draw phase reads [sceneBytes]. [setPlaying] and [setAccent] cross
 * only when their value changed.
 */
internal class NativeVisualSceneEngine(
    private val native: AndroidVisualEngineInterface,
    private val nanoClock: () -> Long = System::nanoTime,
) : VisualSceneEngine, LivePcmConsumer {
    private var sceneCallsUntilCounterLog = 0

    // Written from the UI thread and, for the resets, from the audio thread.
    @Volatile private var sampledFrame: SampledFrame? = null

    // Bumped by every stream boundary, so a frame answer already in flight when
    // one lands is born stale instead of outliving it.
    private val boundaryEpoch = AtomicInteger()

    @Volatile private var sentPlaying: Boolean? = null
    @Volatile private var sentAccent: SentAccent? = null

    // Once set, no call reaches [native] again. The service destroys this engine in onDestroy,
    // which can run while the stopped activity's composition still holds a lease over it and no
    // frame has run to dispose that lease; the first draw on return would otherwise hit a
    // destroyed UniFFI object ("AndroidVisualEngine object has already been destroyed").
    // The draw/tick calls run on the UI thread, but PCM and the stream resets arrive from the
    // audio thread, hence an atomic. A call that passed the check just before close() is still
    // safe: UniFFI frees the object only after its in-flight calls return, and the PCM sink
    // discards the exception of a call that loses the race.
    private val closed = AtomicBoolean(false)

    override fun setAccent(red: Float, green: Float, blue: Float) {
        if (closed.get()) return
        if (sentAccent?.matches(red, green, blue) == true) return
        native.setAccent(red, green, blue)
        sentAccent = SentAccent(red, green, blue)
    }

    override fun setPlaying(playing: Boolean) {
        if (closed.get()) return
        if (sentPlaying == playing) return
        native.setPlaying(playing)
        sentPlaying = playing
        // A pause silences the pressure and a start can bring live audio back.
        forgetSampledFrame()
    }

    override fun noteTrackChanged() {
        if (closed.get()) return
        forgetSampledState()
        native.noteTrackChanged()
        forgetSampledState()
    }

    override fun ingestBands(bands: FloatArray) {
        if (closed.get()) return
        native.ingestBands(bands.asList())
    }

    override fun currentBands(): FloatArray =
        if (closed.get()) FloatArray(0) else native.currentBands().toFloatArray()

    override fun adoptableBands(): FloatArray =
        if (closed.get()) FloatArray(0) else native.adoptableBands().toFloatArray()

    override fun adoptableBandsAreLive(): Boolean =
        !closed.get() && native.adoptableBandsAreLive()

    override fun adoptShape(bands: FloatArray) {
        if (closed.get()) return
        forgetSampledState()
        native.adoptShape(bands.asList())
        forgetSampledState()
    }

    override fun setPlaybackIntent(playbackIntended: Boolean) {
        if (closed.get()) return
        forgetSampledFrame()
        native.setPlaybackIntended(playbackIntended)
        forgetSampledFrame()
    }

    override fun ingestPcm16(
        bytes: ByteArray,
        byteCount: Int,
        sampleRateHz: Int,
        channelCount: Int,
    ) {
        if (closed.get()) return
        native.ingestPcmI16(
            bytes,
            byteCount.toUInt(),
            sampleRateHz.toUInt(),
            channelCount.toUInt(),
        )
    }

    override fun resetAudioStream() {
        if (closed.get()) return
        VisualizerEdgeLog.resetAudioStream()
        forgetSampledState()
        native.resetAudioStream()
        forgetSampledState()
    }

    override fun resetAudioHistory() {
        if (closed.get()) return
        VisualizerEdgeLog.resetAudioHistoryCall(nanoClock() / NANOS_PER_MILLI)
        forgetSampledFrame()
        native.resetAudioHistory()
        forgetSampledFrame()
    }

    override fun hasLiveAudio(): Boolean {
        if (closed.get()) return false
        return freshSampledFrame()?.frame?.hasLiveAudio ?: native.hasLiveAudio()
    }

    override fun bassPressure(): VisualBassPressure {
        if (closed.get()) return VisualBassPressure.SILENT
        return (freshSampledFrame()?.frame?.bassPressure ?: native.bassPressure())
            .toVisualBassPressure()
    }

    override fun tick() {
        if (closed.get()) return
        val epoch = boundaryEpoch.get()
        val frame = native.frame()
        val nowNanos = nanoClock()
        sampledFrame = SampledFrame(frame, nowNanos, epoch)
        if (frame.events.isNotEmpty()) {
            VisualizerEdgeLog.engineEvents(frame, nowNanos / NANOS_PER_MILLI)
        }
    }

    /** The last [tick]'s answer, unless something since could have changed it. */
    private fun freshSampledFrame(): SampledFrame? = sampledFrame?.takeIf {
        it.epoch == boundaryEpoch.get() && nanoClock() - it.atNanos <= FRAME_ANSWER_MAX_AGE_NANOS
    }

    /**
     * Drops what the native engine may have changed behind our back: its
     * stream boundaries re-open the stored state, so the next [setPlaying] must
     * reach it and the next frame answer must come from it.
     */
    private fun forgetSampledState() {
        forgetSampledFrame()
        sentPlaying = null
    }

    private fun forgetSampledFrame() {
        boundaryEpoch.incrementAndGet()
        sampledFrame = null
    }

    override fun sceneBytes(width: Float, height: Float): ByteArray {
        if (closed.get()) return EMPTY_SCENE
        return native.scene(width, height).also { logDroppedAudioFrames() }
    }

    override fun sceneBytesTinted(
        width: Float,
        height: Float,
        red: Float,
        green: Float,
        blue: Float,
    ): ByteArray {
        if (closed.get()) return EMPTY_SCENE
        return native.sceneTinted(width, height, red, green, blue)
    }

    private fun logDroppedAudioFrames() {
        if (sceneCallsUntilCounterLog > 0) {
            sceneCallsUntilCounterLog -= 1
            return
        }
        sceneCallsUntilCounterLog = COUNTER_LOG_EVERY_SCENE_CALLS - 1
        val dropped = native.droppedAudioFrames()
        Log.i(VISUAL_SCENE_LOG_TAG, "dropped_audio_frames=$dropped")
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        forgetSampledFrame()
        (native as? AutoCloseable)?.close()
    }

    private class SampledFrame(
        val frame: AndroidVisualFrame,
        val atNanos: Long,
        val epoch: Int,
    )

    private class SentAccent(val red: Float, val green: Float, val blue: Float) {
        fun matches(red: Float, green: Float, blue: Float): Boolean =
            red.toRawBits() == this.red.toRawBits() &&
                green.toRawBits() == this.green.toRawBits() &&
                blue.toRawBits() == this.blue.toRawBits()
    }

    private companion object {
        /**
         * How long a [tick]'s answer still stands in for a fresh query: about
         * three 60 Hz frames. A longer gap (a janky frame, a closed power gate)
         * asks the native engine again, whose live-audio window is 500 ms.
         */
        const val FRAME_ANSWER_MAX_AGE_NANOS = 50_000_000L

        const val NANOS_PER_MILLI = 1_000_000L

        /** What a closed engine draws: [drawVisualizerScene] paints nothing for an empty buffer. */
        val EMPTY_SCENE = ByteArray(0)
    }
}

private fun AndroidBassPressure.toVisualBassPressure() = VisualBassPressure(
    levelDbfs = levelDbfs,
    baselineDbfs = baselineDbfs,
    impact = impact,
    aura = aura,
    kick = kick,
    pressure = pressure,
)

internal fun DrawScope.drawPlayedVisualizer(
    buffer: ByteArray,
    center: Offset,
    side: Float,
    radius: Float,
    shadow: CoverShadowBitmap?,
    opacity: Float = 1f,
) {
    val rect = playedCoverRect(center, side)
    shadow?.let { drawCoverShadow(it, rect) }
    if (opacity <= 0f) return
    val safeOpacity = opacity.coerceIn(0f, 1f)
    val path = Path().apply { addRoundRect(RoundRect(rect, CornerRadius(radius))) }
    clipPath(path) {
        drawRect(
            AmbientTrueBlack.copy(alpha = safeOpacity),
            topLeft = rect.topLeft,
            size = rect.size,
        )
        drawVisualizerScene(buffer = buffer, bounds = rect, opacity = safeOpacity)
    }
}

/**
 * Draws the flat scene emitted by `AndroidVisualEngine.scene` without rebuilding
 * the portable geometry as a Kotlin object graph.
 *
 * Each record is `[kind, r, g, b, a, width, glow, pointCount, geometry...]`:
 * kind 0 is a four-scalar rectangle, 1 is a polyline with `pointCount` pairs,
 * and 2 is a three-scalar radial glow. Malformed records fail closed.
 */
internal fun DrawScope.drawVisualizerScene(
    buffer: ByteArray,
    bounds: Rect,
    opacity: Float = 1f,
) {
    if (buffer.isEmpty() || bounds.isEmpty || opacity <= 0f) return
    val cursor = FlatSceneCursor(buffer)
    val polylinePath = Path()
    // withInitial installs a painter on the first touch of each thread, so the
    // nullable return type of ThreadLocal.get() cannot be observed here.
    val radialGlowPainter = RADIAL_GLOW_PAINTER.get()!!
    clipRect(bounds.left, bounds.top, bounds.right, bounds.bottom) {
        while (cursor.hasRecord) {
            if (!cursor.readHeader(opacity)) return@clipRect
            when (cursor.kind) {
                RECT_KIND -> drawFlatRect(cursor, bounds)
                POLYLINE_KIND -> drawFlatPolyline(cursor, bounds, polylinePath)
                RADIAL_GLOW_KIND -> drawFlatRadialGlow(cursor, bounds, radialGlowPainter)
                else -> return@clipRect
            }
        }
    }
}

private fun DrawScope.drawFlatRect(
    cursor: FlatSceneCursor,
    bounds: Rect,
) {
    if (cursor.pointCount != RECT_SCALAR_COUNT) return cursor.invalidate()
    if (!cursor.prepareGeometry(RECT_SCALAR_COUNT)) return
    val x = cursor.next()
    val y = cursor.next()
    val width = cursor.next()
    val height = cursor.next()
    drawRect(
        color = cursor.color,
        topLeft = bounds.topLeft + Offset(x, y),
        size = Size(width.coerceAtLeast(0f), height.coerceAtLeast(0f)),
    )
}

private fun DrawScope.drawFlatPolyline(
    cursor: FlatSceneCursor,
    bounds: Rect,
    path: Path,
) {
    val pointCount = cursor.pointCount
    val width = cursor.width
    val glow = cursor.glow
    val color = cursor.color
    val scalarCount = pointCount.safePairCount() ?: return cursor.invalidate()
    if (!cursor.prepareGeometry(scalarCount)) return
    if (pointCount < 2) return cursor.invalidate()
    if (width <= 0f) {
        repeat(scalarCount) { cursor.next() }
        return
    }
    path.reset()
    path.moveTo(bounds.left + cursor.next(), bounds.top + cursor.next())
    var point = 1
    while (point < pointCount) {
        path.lineTo(
            bounds.left + cursor.next(),
            bounds.top + cursor.next(),
        )
        point += 1
    }
    if (glow > 0f) {
        drawPath(
            path = path,
            color = color.copy(alpha = color.alpha * glow),
            style = Stroke(width = width * GLOW_STROKE_MULTIPLIER),
        )
    }
    drawPath(path = path, color = color, style = Stroke(width = width))
}

private fun DrawScope.drawFlatRadialGlow(
    cursor: FlatSceneCursor,
    bounds: Rect,
    painter: RadialGlowPainter,
) {
    if (cursor.pointCount != RADIAL_SCALAR_COUNT) return cursor.invalidate()
    if (!cursor.prepareGeometry(RADIAL_SCALAR_COUNT)) return
    val center = bounds.topLeft + Offset(cursor.next(), cursor.next())
    val radius = cursor.next()
    if (radius <= 0f) return
    painter.draw(drawContext.canvas.nativeCanvas, center, radius, cursor.color)
}

internal class RadialGlowPainter {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    // Insertion-order eviction is safe while bars is the only mode emitting radial glows: its RGB
    // comes only from the bar index, for at most BAR_COUNT (currently 64) bit-identical keys. A future
    // mode with continuously varying glow colours would make the eviction policy matter.
    private val shaders = LinkedHashMap<Int, RadialGradient>()

    fun draw(canvas: android.graphics.Canvas, center: Offset, radius: Float, color: Color) {
        val argb = color.toArgb()
        val rgb = argb and RGB_MASK
        // The gradient lives in the unit circle and the canvas places it. Shader.setLocalMatrix
        // discards the native shader, so positioning it per draw made Paint.getNativeInstance
        // rebuild it every frame: simpleperf on a Pixel (release, spectrum visualizer playing)
        // put RadialGradient_create at 2.8 % of the main thread, about 4 % with the Skia
        // gradient setup. The shader now stays at its identity matrix and is built once per colour.
        paint.shader = shaderFor(rgb)
        paint.alpha = argb ushr ALPHA_SHIFT
        canvas.withTranslation(center.x, center.y) {
            scale(radius, radius)
            drawCircle(0f, 0f, 1f, paint)
        }
    }

    internal fun shaderFor(rgb: Int): RadialGradient {
        shaders[rgb]?.let { return it }
        if (shaders.size == MAX_CACHED_GLOW_COLOURS) {
            val oldest = shaders.entries.iterator()
            oldest.next()
            oldest.remove()
        }
        return RadialGradient(
            0f,
            0f,
            1f,
            rgb or OPAQUE_ALPHA,
            rgb,
            Shader.TileMode.CLAMP,
        ).also { shaders[rgb] = it }
    }
}

private class FlatSceneCursor(bytes: ByteArray) {
    private val values = ByteBuffer.wrap(bytes)
        .order(ByteOrder.LITTLE_ENDIAN)
        .asFloatBuffer()
    private var index = 0
    private var valid = bytes.size % Float.SIZE_BYTES == 0

    // The current record's header. It lives on the cursor instead of in a per-shape object so a
    // frame allocates nothing per shape; every field is overwritten by each successful readHeader.
    var kind = 0
        private set
    var color = Color.Unspecified
        private set
    var width = 0f
        private set
    var glow = 0f
        private set
    var pointCount = 0
        private set

    val hasRecord: Boolean
        get() = valid && index < values.limit()

    /** Reads the next header into the fields above; false means the scene is now invalid. */
    fun readHeader(opacity: Float): Boolean {
        if (!hasFinite(HEADER_SCALAR_COUNT)) return invalidateWithFalse()
        val kind = values.get(index).toInt()
        val color = spectralColour(
            red = values.get(index + 1),
            green = values.get(index + 2),
            blue = values.get(index + 3),
            alpha = values.get(index + 4).coerceIn(0f, 1f) * opacity.coerceIn(0f, 1f),
        )
        val width = values.get(index + 5).coerceAtLeast(0f)
        val glow = values.get(index + 6).coerceIn(0f, 1f)
        val rawPointCount = values.get(index + 7)
        if (rawPointCount < 0f || rawPointCount > MAX_POINT_COUNT || rawPointCount % 1f != 0f) {
            return invalidateWithFalse()
        }
        index += HEADER_SCALAR_COUNT
        this.kind = kind
        this.color = color
        this.width = width
        this.glow = glow
        pointCount = rawPointCount.toInt()
        return true
    }

    fun prepareGeometry(count: Int): Boolean {
        if (hasFinite(count)) return true
        invalidate()
        return false
    }

    fun next(): Float = values.get(index++)

    fun invalidate() {
        valid = false
    }

    // A plain index loop: a range with all {} allocates an IntRange and an iterator per call.
    private fun hasFinite(count: Int): Boolean {
        if (count < 0 || index > values.limit() - count) return false
        val end = index + count
        var i = index
        while (i < end) {
            if (!values.get(i).isFinite()) return false
            i++
        }
        return true
    }

    private fun invalidateWithFalse(): Boolean {
        invalidate()
        return false
    }
}

private fun List<Float>.toFloatBytes(): ByteArray =
    ByteBuffer.allocate(size * Float.SIZE_BYTES)
        .order(ByteOrder.LITTLE_ENDIAN)
        .apply { this@toFloatBytes.forEach(::putFloat) }
        .array()

private fun Int.safePairCount(): Int? = if (this <= MAX_POINT_COUNT_INT / 2) this * 2 else null

private const val RECT_KIND = 0
private const val POLYLINE_KIND = 1
private const val RADIAL_GLOW_KIND = 2
private const val HEADER_SCALAR_COUNT = 8
private const val RECT_SCALAR_COUNT = 4
private const val RADIAL_SCALAR_COUNT = 3
private const val GLOW_STROKE_MULTIPLIER = 3f
private const val MAX_POINT_COUNT = 1_000_000f
private const val MAX_POINT_COUNT_INT = 1_000_000
private const val COUNTER_LOG_EVERY_SCENE_CALLS = 12
private const val VISUAL_SCENE_LOG_TAG = "RepriseVisualScene"
private const val MAX_CACHED_GLOW_COLOURS = 128
private const val RGB_MASK = 0x00ffffff
private const val OPAQUE_ALPHA = -0x1000000
private const val ALPHA_SHIFT = 24
// Intentionally process-lifetime per thread, not remember-scoped: reuse is the point. The painter
// owns no bitmap or native buffer beyond its capped shader cache, so this lifetime is not a leak.
private val RADIAL_GLOW_PAINTER = ThreadLocal.withInitial(::RadialGlowPainter)
