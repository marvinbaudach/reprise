package io.github.marvinbaudach.reprise

import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private const val WAIT_SECONDS = 5L
private const val SHORT_DRAIN_MS = 100L
private const val LAST_TICK = 5

/**
 * The slider's last value is persisted even when the screen that dragged it is
 * torn down while an earlier value's write is still parked behind a folder scan.
 * These tests use the real write lane: only it refuses work after teardown.
 */
class SliderWritesSurviveTeardownTest {
    private val hops = LinkedBlockingQueue<() -> Unit>()
    private val libraryWrites = LibraryWrites(
        onMainThread = hops::put,
        drainTimeoutMs = SHORT_DRAIN_MS,
    )
    private val readScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val host = PlaybackSettingsHost(
        LibraryPlaybackSettingsLane(libraryWrites, readScope) { state -> state },
    )
    private val persisted = Collections.synchronizedList(mutableListOf<Int>())

    // Released in @After as well, so a failed assertion never leaves a parked lane thread.
    private val release = CountDownLatch(1)

    @After
    fun stop() {
        release.countDown()
        libraryWrites.shutdown()
        readScope.cancel()
    }

    @Test(timeout = 15_000)
    fun theLastTickLandsWhenTheLaneIsShutDownWhileAnEarlierWriteIsParked() {
        val parked = CountDownLatch(1)
        host.saveLatest(CURVE) {
            parked.countDown()
            release.await()
            persisted += 1
            settings(1)
        }
        assertTrue(parked.await(WAIT_SECONDS, TimeUnit.SECONDS))
        for (tick in 2..LAST_TICK) {
            host.saveLatest(CURVE) {
                persisted += tick
                settings(tick)
            }
        }

        // The activity goes away: nothing new is accepted from here on.
        libraryWrites.shutdown()
        release.countDown()

        awaitLanded(LAST_TICK)
        assertEquals("far fewer setter calls than ticks", listOf(1, LAST_TICK), persisted.toList())
    }

    /** The test thread plays the main thread: it runs each hop the lane hands over. */
    private fun awaitLanded(value: Int) {
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(WAIT_SECONDS)
        while (value !in persisted && System.nanoTime() < deadline) {
            hops.poll(50, TimeUnit.MILLISECONDS)?.invoke()
        }
        assertTrue("tick $value was never persisted: ${persisted.toList()}", value in persisted)
    }

    private fun settings(tick: Int) = PlaybackSettingsUiState(
        equalizerEnabled = false,
        gaplessEnabled = true,
        equalizerBands = emptyList(),
        equalizerCurve = listOf(EqualizerCurvePoint(1_000.0, tick.toDouble())),
    )

    private companion object {
        val CURVE = Any()
    }
}
