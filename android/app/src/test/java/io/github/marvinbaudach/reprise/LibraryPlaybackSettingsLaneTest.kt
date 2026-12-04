package io.github.marvinbaudach.reprise

import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private const val WAIT_SECONDS = 5L

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class LibraryPlaybackSettingsLaneTest {
    private val hops = LinkedBlockingQueue<() -> Unit>()
    private val libraryWrites = LibraryWrites(onMainThread = hops::put)
    private val readScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val presented = LinkedBlockingQueue<PlaybackSettingsUiState>()
    private val lane = LibraryPlaybackSettingsLane(libraryWrites, readScope) { state ->
        presented.put(state)
        state
    }
    private val answers = LinkedBlockingQueue<Result<PlaybackSettingsUiState>>()

    // Released in @After as well, so a failed assertion never leaves a parked lane thread.
    private val release = CountDownLatch(1)
    private val settings = PlaybackSettingsUiState(
        equalizerEnabled = false,
        gaplessEnabled = true,
        equalizerBands = emptyList(),
    )

    @After
    fun stop() {
        release.countDown()
        libraryWrites.shutdown()
        readScope.cancel()
    }

    @Test(timeout = 15_000)
    fun aReadAnswersWhileTheWriteLaneIsParkedBehindAScan() {
        val parked = CountDownLatch(1)
        libraryWrites.submitUnanswered(
            work = {
                parked.countDown()
                release.await()
            },
            onFailure = {},
        )
        assertEquals(true, parked.await(WAIT_SECONDS, TimeUnit.SECONDS))
        val readThread = AtomicReference<Thread>()

        lane.run(afterWrite = false, work = {
            readThread.set(Thread.currentThread())
            settings
        }, report = answers::put)

        val answer = answers.poll(WAIT_SECONDS, TimeUnit.SECONDS)
        release.countDown()
        assertNotNull("a read must not queue behind a parked write", answer)
        assertEquals(settings, answer?.getOrNull())
        assertNotSame(Thread.currentThread(), readThread.get())
        assertEquals(settings, presented.poll(WAIT_SECONDS, TimeUnit.SECONDS))
    }

    @Test(timeout = 15_000)
    fun aWriteTakesTheOrderedLaneAndAnswersThroughTheMainThreadHop() {
        val writeThread = AtomicReference<Thread>()

        lane.run(afterWrite = true, work = {
            writeThread.set(Thread.currentThread())
            settings
        }, report = answers::put)

        val hop = hops.poll(WAIT_SECONDS, TimeUnit.SECONDS)
        assertNotNull("the answer must wait for the main-thread hop", hop)
        assertNull(answers.peek())
        hop?.invoke()
        assertEquals(settings, answers.poll(WAIT_SECONDS, TimeUnit.SECONDS)?.getOrNull())
        assertNotSame(Thread.currentThread(), writeThread.get())
        assertEquals(settings, presented.poll(WAIT_SECONDS, TimeUnit.SECONDS))
    }

    @Test(timeout = 15_000)
    fun aFailureInThePresentingStepIsTheOutcomesFailure() {
        val failing = LibraryPlaybackSettingsLane(libraryWrites, readScope) {
            error("no player")
        }

        failing.run(afterWrite = false, work = { settings }, report = answers::put)

        val answer = answers.poll(WAIT_SECONDS, TimeUnit.SECONDS)
        assertEquals("no player", answer?.exceptionOrNull()?.message)
    }
}
