package io.github.marvinbaudach.reprise

/**
 * Alternates rapid toggle intentions without changing the displayed answer.
 *
 * Only the answer to the newest intention moves the display: an older answer
 * that arrives while a newer intention still waits would show a state the
 * user has already tapped away from. Answers must arrive in submission order,
 * which LibraryWrites guarantees by preserving write order.
 */
internal class PendingToggleIntent {
    private var lastSubmitted: Boolean? = null
    private var pending = 0
    private var saved: Boolean? = null

    fun next(displayed: Boolean): Boolean {
        val target = !(lastSubmitted ?: displayed)
        lastSubmitted = target
        pending += 1
        return target
    }

    /**
     * Records one answer and returns what to display once no newer intention
     * waits: the last saved target, or null to keep the display as it is.
     */
    fun answered(target: Boolean, succeeded: Boolean): Boolean? {
        if (succeeded) saved = target
        pending = (pending - 1).coerceAtLeast(0)
        if (pending > 0) return null
        lastSubmitted = null
        return saved.also { saved = null }
    }
}
