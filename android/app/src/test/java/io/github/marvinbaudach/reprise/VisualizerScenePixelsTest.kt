package io.github.marvinbaudach.reprise

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class VisualizerScenePixelsTest {
    @Test
    fun barsAreVisibleUnderSignalAndTheSharedRestingScene() {
        val signal = render(
            flatScene(flatRect(x = 12f, y = 16f, width = 14f, height = 64f)),
        )
        val resting = render(
            flatScene(flatRect(x = 42f, y = 68f, width = 14f, height = 12f)),
        )

        assertTrue(signal.litPixels() > 700)
        assertTrue(resting.litPixels() > 100)
    }

    @Test
    fun noSceneBufferDrawsNothing() {
        assertEquals(0, render(byteArrayOf()).litPixels())
    }

    @Test
    fun everyFlatGeometryKindUsesTheDocumentedRecordLayout() {
        val scene = flatScene(
            flatRect(x = 5f, y = 5f, width = 15f, height = 15f),
            floatArrayOf(
                1f, 0f, 1f, 0f, 1f, 2f, 0.6f, 3f,
                30f, 10f, 45f, 25f, 60f, 10f,
            ),
            floatArrayOf(
                2f, 0f, 0f, 1f, 0.8f, 0f, 0f, 3f,
                80f, 25f, 14f,
            ),
        )

        val bitmap = render(scene)

        assertTrue(Color.red(bitmap.getPixel(10, 10)) > 150)
        assertTrue(Color.green(bitmap.getPixel(45, 24)) > 80)
        assertTrue(Color.blue(bitmap.getPixel(80, 25)) > 80)
    }

    @Test
    fun aTruncatedBufferFailsClosed() {
        val complete = flatScene(flatRect(x = 12f, y = 16f, width = 14f, height = 64f))
        val hostilePointCount = flatScene(
            floatArrayOf(
                1f, 1f, 1f, 1f, 1f, 2f, 0f, 1_000_001f,
            ),
        )

        assertEquals(0, render(complete.copyOf(complete.size - 1)).litPixels())
        assertEquals(0, render(hostilePointCount).litPixels())
    }

    @Test
    fun aFiniteSceneDrawsEveryRecordInOrder() {
        val bitmap = render(
            flatScene(
                flatRect(x = 5f, y = 5f, width = 15f, height = 15f),
                flatRect(x = 40f, y = 40f, width = 15f, height = 15f),
                flatRect(x = 70f, y = 70f, width = 15f, height = 15f),
            ),
        )

        assertTrue(bitmap.litPixels() > 3 * 150)
        assertTrue(Color.red(bitmap.getPixel(10, 10)) > 150)
        assertTrue(Color.red(bitmap.getPixel(45, 45)) > 150)
        assertTrue(Color.red(bitmap.getPixel(75, 75)) > 150)
    }

    @Test
    fun aNonFiniteHeaderScalarStopsTheSceneFromThatRecordOn() {
        for (scalar in 0 until HEADER_SCALARS) {
            for (bad in NON_FINITE) {
                val header = flatRect(x = 30f, y = 30f, width = 15f, height = 15f)
                header[scalar] = bad
                assertStopsAfterTheFirstRecord(header)
            }
        }
    }

    @Test
    fun aNonFiniteRectGeometryScalarStopsTheSceneFromThatRecordOn() {
        for (scalar in HEADER_SCALARS until HEADER_SCALARS + 4) {
            for (bad in NON_FINITE) {
                val rect = flatRect(x = 30f, y = 30f, width = 15f, height = 15f)
                rect[scalar] = bad
                assertStopsAfterTheFirstRecord(rect)
            }
        }
    }

    @Test
    fun aNonFinitePolylineGeometryScalarStopsTheSceneFromThatRecordOn() {
        for (scalar in HEADER_SCALARS until HEADER_SCALARS + 6) {
            for (bad in NON_FINITE) {
                val polyline = floatArrayOf(
                    1f, 0f, 1f, 0f, 1f, 2f, 0.6f, 3f,
                    30f, 40f, 45f, 55f, 60f, 40f,
                )
                polyline[scalar] = bad
                assertStopsAfterTheFirstRecord(polyline)
            }
        }
    }

    @Test
    fun aNonFiniteRadialGlowGeometryScalarStopsTheSceneFromThatRecordOn() {
        for (scalar in HEADER_SCALARS until HEADER_SCALARS + 3) {
            for (bad in NON_FINITE) {
                val glow = floatArrayOf(
                    2f, 0f, 0f, 1f, 0.8f, 0f, 0f, 3f,
                    45f, 45f, 14f,
                )
                glow[scalar] = bad
                assertStopsAfterTheFirstRecord(glow)
            }
        }
    }

    @Test
    fun aNegativeFractionalOrOversizedPointCountStopsTheScene() {
        for (count in listOf(-1f, 3.5f, 0.5f, 1_000_001f, 2_000_000f)) {
            val rect = flatRect(x = 30f, y = 30f, width = 15f, height = 15f)
            rect[POINT_COUNT_SCALAR] = count
            assertStopsAfterTheFirstRecord(rect)

            val polyline = floatArrayOf(
                1f, 0f, 1f, 0f, 1f, 2f, 0.6f, count,
                30f, 40f, 45f, 55f, 60f, 40f,
            )
            assertStopsAfterTheFirstRecord(polyline)
        }
    }

    @Test
    fun aRecordWhosePointCountContradictsItsKindStopsTheScene() {
        val rect = flatRect(x = 30f, y = 30f, width = 15f, height = 15f)
        rect[POINT_COUNT_SCALAR] = 3f
        assertStopsAfterTheFirstRecord(rect.copyOf(HEADER_SCALARS + 3))

        val glow = floatArrayOf(
            2f, 0f, 0f, 1f, 0.8f, 0f, 0f, 4f,
            45f, 45f, 14f, 1f,
        )
        assertStopsAfterTheFirstRecord(glow)
    }

    @Test
    fun anUnknownKindStopsTheScene() {
        val unknown = flatRect(x = 30f, y = 30f, width = 15f, height = 15f)
        unknown[0] = 7f
        assertStopsAfterTheFirstRecord(unknown)
    }

    @Test
    fun everyRecordDrawsWithItsOwnHeader() {
        val bitmap = render(
            flatScene(
                rectOf(colour = floatArrayOf(1f, 0f, 0f), x = 5f),
                rectOf(colour = floatArrayOf(0f, 1f, 0f), x = 40f),
                polylineAt(y = 50f, width = 0f, glow = 0f),
                polylineAt(y = 70f, width = 4f, glow = 0f),
                polylineAt(y = 88f, width = 2f, glow = 1f),
                rectOf(colour = floatArrayOf(1f, 1f, 0f), x = 75f),
            ),
        )

        assertTrue(Color.red(bitmap.getPixel(10, 10)) > 250 && Color.green(bitmap.getPixel(10, 10)) < 10)
        assertTrue(Color.green(bitmap.getPixel(45, 10)) > 250 && Color.red(bitmap.getPixel(45, 10)) < 10)
        assertTrue(Color.red(bitmap.getPixel(80, 10)) > 250 && Color.green(bitmap.getPixel(80, 10)) > 250)
        // A zero-width stroke is skipped, a plain stroke has no halo, a glowing one does.
        assertEquals(0, Color.blue(bitmap.getPixel(50, 50)))
        assertTrue(Color.blue(bitmap.getPixel(50, 70)) > 250)
        assertEquals(0, Color.blue(bitmap.getPixel(50, 73)))
        assertTrue(Color.blue(bitmap.getPixel(50, 90)) > 30)
    }

    @Test
    fun opacityScalesEveryRecordAlpha() {
        val scene = flatScene(
            rectOf(colour = floatArrayOf(1f, 0f, 0f), x = 5f),
            rectOf(colour = floatArrayOf(1f, 0f, 0f), x = 40f),
        )

        val faded = render(scene, opacity = 0.5f)

        for (x in intArrayOf(10, 45)) {
            assertTrue(Color.red(faded.getPixel(x, 10)) in 100..160)
        }
    }

    @Test
    fun aPolylineWithFewerThanTwoPointsStopsTheScene() {
        for (count in 0..1) {
            val polyline = floatArrayOf(1f, 0f, 1f, 0f, 1f, 2f, 0.6f, count.toFloat()) +
                FloatArray(count * 2) { 30f }
            assertStopsAfterTheFirstRecord(polyline)
        }
    }

    private fun rectOf(colour: FloatArray, x: Float): FloatArray = floatArrayOf(
        0f, colour[0], colour[1], colour[2], 1f, 0f, 0f, 4f,
        x, 5f, 15f, 15f,
    )

    private fun polylineAt(y: Float, width: Float, glow: Float): FloatArray = floatArrayOf(
        1f, 0f, 0f, 1f, 1f, width, glow, 2f,
        10f, y, 90f, y,
    )

    /**
     * Renders a good record, the [bad] record and a second good record. Only the first good
     * record may reach the bitmap: the bad one fails closed and so does everything after it.
     */
    private fun assertStopsAfterTheFirstRecord(bad: FloatArray) {
        val first = flatRect(x = 5f, y = 5f, width = 15f, height = 15f)
        val last = flatRect(x = 70f, y = 70f, width = 15f, height = 15f)

        val bitmap = render(flatScene(first, bad, last))

        val expected = render(flatScene(first)).litPixels()
        assertTrue(expected > 150)
        assertEquals(bad.joinToString(), expected, bitmap.litPixels())
    }

    private fun render(scene: ByteArray, opacity: Float = 1f): Bitmap {
        val bitmap = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888)
        CanvasDrawScope().draw(
            density = Density(1f),
            layoutDirection = LayoutDirection.Ltr,
            canvas = Canvas(bitmap.asImageBitmap()),
            size = Size(SIDE.toFloat(), SIDE.toFloat()),
        ) {
            drawRect(androidx.compose.ui.graphics.Color.Black)
            drawVisualizerScene(
                buffer = scene,
                bounds = Rect(Offset.Zero, size),
                opacity = opacity,
            )
        }
        return bitmap
    }

    private fun Bitmap.litPixels(): Int {
        val pixels = IntArray(width * height)
        getPixels(pixels, 0, width, 0, 0, width, height)
        return pixels.count { Color.red(it) + Color.green(it) + Color.blue(it) > 30 }
    }

    private fun flatRect(x: Float, y: Float, width: Float, height: Float): FloatArray = floatArrayOf(
        0f, 1f, 0.2f, 0.8f, 1f, 0f, 0f, 4f,
        x, y, width, height,
    )

    private fun flatScene(vararg records: FloatArray): ByteArray {
        val values = records.sumOf(FloatArray::size)
        return ByteBuffer.allocate(values * Float.SIZE_BYTES)
            .order(ByteOrder.LITTLE_ENDIAN)
            .apply {
                records.forEach { record -> record.forEach(::putFloat) }
            }
            .array()
    }

    private companion object {
        const val SIDE = 100
        const val HEADER_SCALARS = 8
        const val POINT_COUNT_SCALAR = 7
        val NON_FINITE = floatArrayOf(Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY)
    }
}
