package io.github.marvinbaudach.reprise

import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.reprise_android_ffi.AndroidArtworkSize

/**
 * Where the re-checks run, and what they wait for. They have a lane of their
 * own, so a check that is slow, or that waits, never sits in front of a row that
 * is still blank; and they wait only for the list lane's own unanswered
 * requests, not for full-size or artist work that has nothing to do with rows.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrackArtworkRevalidationLaneTest {
    @get:Rule
    val folder = TemporaryFolder()

    private lateinit var world: CoverRevalidationWorld

    @Before
    fun setUp() {
        world = CoverRevalidationWorld(folder.root.resolve("cache/reprise/artwork-paths.bin"))
        world.providerPath[COVER_URI_A] = COVER_PATH_OLD
        world.providerPath[COVER_URI_B] = COVER_PATH_B
    }

    /** A process that remembers A from an earlier run, so its first load of A is a served one. */
    private fun restartedAfterRemembering(
        checkDispatcher: CoroutineDispatcher? = null,
        vararg uris: String = arrayOf(COVER_URI_A),
    ): CoverRevalidationWorld.Process {
        val first = world.process()
        uris.forEach(first::resolveOnce)
        first.memo.flush()
        world.events.clear()
        return world.process(checkDispatcher)
    }

    @Test
    fun a_check_never_delays_a_list_request() {
        val second = restartedAfterRemembering()
        second.load(COVER_URI_A)
        second.lane.runAll()

        // The check is queued on its lane and that lane is stuck, however slow.
        val delivered = second.load(COVER_URI_B)
        second.lane.runAll()

        assertEquals(listOf(world.coverOfB), delivered.bitmaps())
        assertEquals(1, second.checkLane.pending)
        assertEquals(
            listOf("deliver $COVER_URI_A", "read $COVER_URI_B", "deliver $COVER_URI_B"),
            world.events,
        )
    }

    @Test
    fun a_check_waits_while_a_list_request_has_no_answer_and_reads_once_it_has() {
        val second = restartedAfterRemembering()
        second.load(COVER_URI_A)
        second.lane.runAll()
        second.load(COVER_URI_B)

        second.checkLane.runAll()

        assertEquals("B has no answer yet: the check yields", listOf("deliver $COVER_URI_A"), world.events)
        assertEquals(listOf(REVALIDATION_POLL_MS), second.checkLane.requestedDelays)

        second.lane.runAll()
        second.checkLane.advanceTimeBy(REVALIDATION_POLL_MS)

        assertEquals(
            listOf("deliver $COVER_URI_A", "read $COVER_URI_B", "deliver $COVER_URI_B", "read $COVER_URI_A"),
            world.events,
        )
    }

    @Test
    fun a_check_that_wakes_up_to_a_new_unanswered_request_waits_again() {
        world.providerPath[COVER_URI_C] = COVER_PATH_C
        val second = restartedAfterRemembering()
        second.load(COVER_URI_A)
        second.lane.runAll()
        second.load(COVER_URI_B)
        second.checkLane.runAll()
        second.lane.runAll()
        // A new row asks while the check was asleep.
        second.load(COVER_URI_C)

        second.checkLane.advanceTimeBy(REVALIDATION_POLL_MS)
        assertTrue("no read of A yet: ${world.events}", "read $COVER_URI_A" !in world.events)

        second.lane.runAll()
        second.checkLane.advanceTimeBy(REVALIDATION_POLL_MS)
        assertEquals("read $COVER_URI_A", world.events.last())
    }

    @Test
    fun only_requests_of_the_list_lane_make_a_check_wait() {
        val second = restartedAfterRemembering()
        second.load(COVER_URI_A)
        second.lane.runAll()
        // A now-playing request is queued and unanswered, but it is not a row.
        second.load(COVER_URI_B, AndroidArtworkSize.NOW_PLAYING)

        second.checkLane.runAll()

        assertEquals("read $COVER_URI_A", world.events.last())
        assertEquals(emptyList<Long>(), second.checkLane.requestedDelays)
    }

    @Test
    fun a_flung_list_cannot_starve_a_check_for_ever() {
        val second = restartedAfterRemembering()
        second.load(COVER_URI_A)
        second.lane.runAll()
        second.load(COVER_URI_B)
        second.checkLane.runAll()

        second.checkLane.advanceTimeBy(REVALIDATION_MAX_WAIT_MS)

        assertEquals("the wait is bounded", "read $COVER_URI_A", world.events.last())
    }

    @Test
    fun checks_run_one_at_a_time_on_the_real_lane() {
        val uris = (1..4).map { "content://tracks/many-$it" }
        uris.forEach { uri -> world.providerPath[uri] = COVER_PATH_OLD }
        val second = restartedAfterRemembering(artworkCheckLane(), *uris.toTypedArray())
        val inFlight = AtomicInteger()
        val mostInFlight = AtomicInteger()
        val readsBefore = world.reads.get()
        world.whileReading = {
            mostInFlight.accumulateAndGet(inFlight.incrementAndGet(), ::maxOf)
            Thread.sleep(SLOW_READ_MS)
            inFlight.decrementAndGet()
        }

        uris.forEach { uri -> second.load(uri) }
        second.lane.runAll()
        val deadline = System.nanoTime() + WAIT_NS
        while (world.reads.get() < readsBefore + uris.size && System.nanoTime() < deadline) {
            Thread.sleep(POLL_MS)
        }

        assertEquals("every cover was checked", readsBefore + uris.size, world.reads.get())
        assertEquals("one provider read at a time", 1, mostInFlight.get())
    }

    private companion object {
        const val COVER_URI_C = "content://tracks/c"
        const val COVER_PATH_C = "/cache/reprise/covers/c-168.png"
        const val SLOW_READ_MS = 40L
        const val POLL_MS = 10L
        const val WAIT_NS = 10_000_000_000L
    }
}
