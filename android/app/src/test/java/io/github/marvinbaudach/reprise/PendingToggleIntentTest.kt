package io.github.marvinbaudach.reprise

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PendingToggleIntentTest {
    @Test
    fun anOlderAnswerDoesNotMoveTheDisplayWhileANewerIntentionWaits() {
        val intent = PendingToggleIntent()
        val first = intent.next(displayed = false)
        val second = intent.next(displayed = false)

        assertEquals(true, first)
        assertEquals(false, second)
        assertNull(intent.answered(first, succeeded = true))
        assertEquals(false, intent.answered(second, succeeded = true))
    }

    @Test
    fun aFailedNewestAnswerShowsTheLastSavedTarget() {
        val intent = PendingToggleIntent()
        val first = intent.next(displayed = false)
        val second = intent.next(displayed = false)
        val third = intent.next(displayed = false)

        assertNull(intent.answered(first, succeeded = true))
        assertNull(intent.answered(second, succeeded = true))
        assertEquals(false, intent.answered(third, succeeded = false))
    }

    @Test
    fun aFailedOnlyAnswerKeepsTheDisplay() {
        val intent = PendingToggleIntent()
        val target = intent.next(displayed = false)

        assertNull(intent.answered(target, succeeded = false))
        assertEquals(true, intent.next(displayed = false))
    }
}
