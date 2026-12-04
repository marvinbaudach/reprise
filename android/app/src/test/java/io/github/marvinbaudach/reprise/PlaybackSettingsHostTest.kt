package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The host decides what the settings overlay shows while writes are still on
 * their way. These tests hold the lane by hand so that "on their way" lasts as
 * long as the test needs it to.
 */
class PlaybackSettingsHostTest {
    private val lane = HeldLane()
    private val host = PlaybackSettingsHost(lane)
    private val written = mutableListOf<Int>()

    private fun settings(gapless: Boolean = true, curveGain: Double = 0.0) =
        PlaybackSettingsUiState(
            equalizerEnabled = false,
            gaplessEnabled = gapless,
            equalizerBands = emptyList(),
            equalizerCurve = listOf(EqualizerCurvePoint(1_000.0, curveGain)),
        )

    private fun curveWrite(value: Int): () -> PlaybackSettingsUiState = {
        written += value
        settings(curveGain = value.toDouble())
    }

    @Test
    fun aBurstBeforeAnyWriteStartedCostsOneWriteWithTheLastValue() {
        repeat(BURST) { index -> host.saveLatest(CURVE, curveWrite(index)) }

        assertEquals("one task on the lane for the whole burst", 1, lane.waiting)
        lane.finishNext()

        assertEquals(listOf(BURST - 1), written)
        assertEquals(0, lane.waiting)
        assertEquals(
            (BURST - 1).toDouble(),
            host.state?.equalizerCurve?.single()?.gainDb ?: error("nothing shown"),
            0.0,
        )
    }

    @Test
    fun aBurstWhileAWriteIsRunningCostsOneMoreWriteAndTheLastValueLands() {
        host.saveLatest(CURVE, curveWrite(0))
        lane.startAt(0)
        repeat(BURST - 1) { index -> host.saveLatest(CURVE, curveWrite(index + 1)) }

        assertEquals("the running write and one pending", 2, lane.waiting)
        lane.finishNext()
        lane.finishNext()

        assertEquals(listOf(0, BURST - 1), written)
        assertEquals(
            (BURST - 1).toDouble(),
            host.state?.equalizerCurve?.single()?.gainDb ?: error("nothing shown"),
            0.0,
        )
    }

    @Test
    fun aWriteThatIsAlreadySupersededIsNotShown() {
        host.saveLatest(CURVE, curveWrite(1))
        lane.startAt(0)
        host.saveLatest(CURVE, curveWrite(2))

        lane.finishNext()

        assertNull("the answer for value 1 must not put the thumb back", host.state)
        lane.finishNext()
        assertEquals(2.0, host.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)
    }

    @Test
    fun aReadSubmittedWhileSliderWritesAreOutstandingIsNotShownAndTheLastValueIs() {
        host.saveLatest(CURVE, curveWrite(1))
        lane.startAt(0)
        host.saveLatest(CURVE, curveWrite(2))
        host.replace("refresh") { settings(curveGain = 1.0) }
        host.saveLatest(CURVE, curveWrite(3))

        lane.finishAt(2)
        assertNull("the read raced writes and must not be shown", host.state)
        lane.finishAt(0)
        lane.finishAt(0)

        assertEquals(3.0, host.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)
    }

    @Test
    fun aValueAfterTheWriteFinishedStartsANewWrite() {
        host.saveLatest(CURVE, curveWrite(1))
        lane.finishNext()
        assertEquals(1.0, host.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)

        host.saveLatest(CURVE, curveWrite(2))
        assertEquals(1, lane.waiting)
        lane.finishNext()

        assertEquals(listOf(1, 2), written)
    }

    @Test
    fun separateSavesAreNeverMergedAndOnlyTheLastAnswerIsShown() {
        host.save { settings(gapless = false) }
        host.save { settings(gapless = true) }
        host.save { settings(gapless = false) }

        assertEquals(3, lane.waiting)
        lane.finishNext()
        lane.finishNext()
        assertNull(host.state)
        lane.finishNext()

        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aReadSubmittedWhileAWriteIsOnItsWayIsNeverShown() {
        host.save { settings(gapless = false) }
        host.replace("refresh") { settings(gapless = true) }

        lane.finishAt(1)
        assertNull("the read raced the write and must not be shown", host.state)
        lane.finishAt(0)

        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aReadStillOnItsWayWhenAWriteIsSubmittedIsNeverShown() {
        host.replace("refresh") { settings(gapless = true) }
        host.save { settings(gapless = false) }

        lane.finishAt(0)
        assertNull(host.state)
        lane.finishAt(0)

        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aReadThatNoWriteTouchedIsShown() {
        host.replace("load") { settings(gapless = false) }

        lane.finishNext()

        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aReadAfterTheWritesHaveAnsweredIsShown() {
        host.save { settings(gapless = false) }
        lane.finishNext()

        host.replace("refresh") { settings(gapless = false, curveGain = 5.0) }
        lane.finishNext()

        assertEquals(5.0, host.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)
    }

    @Test
    fun aFailureIsShownEvenWhileALaterWriteIsOnItsWay() {
        host.replace("load") { settings() }
        lane.finishNext()
        host.save { error("disk full") }
        host.save { settings(gapless = false) }

        lane.finishNext()

        assertTrue(host.state?.error?.startsWith("Could not save playback settings") == true)
        lane.finishNext()
        assertNull(host.state?.error)
        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aFailureBeforeAnyStateLeavesAStateBehind() {
        host.replace("load") { error("no database") }

        lane.finishNext()

        assertEquals(
            "Could not load playback settings: no database",
            host.state?.error,
        )
    }

    @Test
    fun aWriteIsFlaggedSoTheServiceCanApplyItAndAReadIsNot() {
        host.save { settings() }
        host.replace("load") { settings() }

        assertEquals(listOf(true, false), lane.afterWriteFlags)
    }

    @Test
    fun theFailedSettledCounterMovesOnlyForAFailureWithNoWriteOutstanding() {
        host.save { error("disk full") }
        host.save { settings(gapless = false) }

        lane.finishNext()
        assertEquals("a failure while a later write is outstanding", 0, host.failedSettled)
        lane.finishNext()
        assertEquals("a success settles nothing to reset", 0, host.failedSettled)

        host.save { error("disk full") }
        lane.finishNext()
        assertEquals("a failure of the last write", 1, host.failedSettled)
    }

    @Test
    fun aValueTheLaneRefusedDoesNotWedgeLaterValuesForItsKey() {
        val refusing = RefusingLane()
        val refused = PlaybackSettingsHost(refusing)

        refused.saveLatest(CURVE, curveWrite(1))
        assertEquals(emptyList<Int>(), written)
        assertTrue(refused.state?.error?.startsWith("Could not save playback settings") == true)

        refusing.refusing = false
        refused.saveLatest(CURVE, curveWrite(2))

        assertEquals(listOf(2), written)
        assertEquals(2.0, refused.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)
    }

    @Test
    fun aWriteThatRanAndFailedDoesNotDropTheValueWaitingBehindIt() {
        host.saveLatest(CURVE) { error("disk full") }
        lane.startAt(0)
        host.saveLatest(CURVE, curveWrite(2))

        lane.finishNext()
        lane.finishNext()

        assertEquals(listOf(2), written)
        assertEquals(2.0, host.state?.equalizerCurve?.single()?.gainDb ?: error("none"), 0.0)
    }

    @Test
    fun theInlineLaneAnswersAtOnce() {
        val inline = PlaybackSettingsHost()

        inline.replace("load") { settings(gapless = false) }

        assertEquals(false, inline.state?.gaplessEnabled)
    }

    @Test
    fun aReadAheadOfNeedThatFailsLeavesNothingBehind() {
        host.replace("refresh", ahead = true) { error("not ready") }

        lane.finishNext()

        assertNull(host.state)
    }

    @Test
    fun aReadAheadOfNeedThatFailsKeepsWhatWasShown() {
        host.replace("load") { settings(gapless = false) }
        lane.finishNext()
        host.replace("refresh", ahead = true) { error("not ready") }

        lane.finishNext()

        assertEquals(false, host.state?.gaplessEnabled)
        assertNull(host.state?.error)
    }

    @Test
    fun aReadAheadOfNeedThatSucceedsIsShown() {
        host.replace("refresh", ahead = true) { settings(gapless = false) }

        lane.finishNext()

        assertEquals(false, host.state?.gaplessEnabled)
    }

    @Test
    fun aHostStartsFromWhatTheLastOneKnewAndHandsOnEveryAnswerWithoutItsError() {
        val handedOn = mutableListOf<PlaybackSettingsUiState>()
        val next = PlaybackSettingsHost(lane, initial = settings(gapless = false)) { handedOn += it }

        assertEquals(false, next.state?.gaplessEnabled)
        next.replace("load") { settings(gapless = true) }
        lane.finishNext()
        next.save { error("disk full") }
        lane.finishNext()

        assertTrue(next.state?.error != null)
        assertEquals("a failure is not an answer to hand on", listOf(true), handedOn.map { it.gaplessEnabled })
        assertNull(handedOn.single().error)
    }

    @Test
    fun forgettingTheErrorKeepsTheSettingsAndTheFailedCount() {
        host.replace("load") { settings(gapless = false) }
        lane.finishNext()
        host.save { error("disk full") }
        lane.finishNext()
        val failures = host.failedSettled

        host.forgetError()

        assertNull(host.state?.error)
        assertEquals(false, host.state?.gaplessEnabled)
        assertEquals(failures, host.failedSettled)
    }

    @Test
    fun forgettingTheErrorBeforeAnythingAnsweredLeavesNoState() {
        host.forgetError()

        assertNull(host.state)
    }

    private companion object {
        const val BURST = 50
        val CURVE = Any()
    }
}

/** Answers at once like the inline lane, but a lane that has stopped never runs the work. */
private class RefusingLane : PlaybackSettingsLane {
    var refusing = true

    override fun run(
        afterWrite: Boolean,
        work: () -> PlaybackSettingsUiState,
        report: (Result<PlaybackSettingsUiState>) -> Unit,
    ) = report(
        if (refusing) Result.failure(IllegalStateException("lane stopped")) else runCatching(work),
    )
}
