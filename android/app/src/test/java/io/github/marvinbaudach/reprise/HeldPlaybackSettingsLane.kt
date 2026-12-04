package io.github.marvinbaudach.reprise

/** A lane that runs nothing until the test says so, then in submission order. */
internal class HeldLane : PlaybackSettingsLane {
    private class Held(
        val work: () -> PlaybackSettingsUiState,
        val report: (Result<PlaybackSettingsUiState>) -> Unit,
    ) {
        var outcome: Result<PlaybackSettingsUiState>? = null
    }

    private val held = ArrayDeque<Held>()
    val afterWriteFlags = mutableListOf<Boolean>()
    val waiting: Int get() = held.size

    override fun run(
        afterWrite: Boolean,
        work: () -> PlaybackSettingsUiState,
        report: (Result<PlaybackSettingsUiState>) -> Unit,
    ) {
        afterWriteFlags += afterWrite
        held.addLast(Held(work, report))
    }

    fun finishNext() = finishAt(0)

    /** The work begins, and takes what it takes, but its answer is not delivered yet. */
    fun startAt(index: Int) {
        val running = held[index]
        running.outcome = runCatching(running.work)
    }

    /** Reads can answer out of order relative to writes, which is what this is for. */
    fun finishAt(index: Int) {
        val next = held.removeAt(index)
        next.report(next.outcome ?: runCatching(next.work))
    }
}
