package io.github.marvinbaudach.reprise

import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.reprise_android_ffi.AndroidArtworkSize

private const val TAG = "RepriseArtworkReval"

/** How often a waiting re-check looks again whether the requests it yields to are answered. */
internal const val REVALIDATION_POLL_MS = 40L

/**
 * The longest a re-check yields to unanswered requests. A list that is flung
 * for longer than this must not starve it for good.
 */
internal const val REVALIDATION_MAX_WAIT_MS = 3_000L

/**
 * How long a check that found a mismatch waits before it reads once more. A
 * failed open or a file that a sync is rewriting clears within a second or so; a
 * cover that really changed stays changed.
 */
internal const val REVALIDATION_CONFIRM_DELAY_MS = 1_000L

/**
 * Serve first, check afterwards.
 *
 * A remembered thumbnail path answers at once, so the cover is on screen as
 * soon as the row is; whether the cover *behind* it is still the same is asked
 * afterwards, in the background, once per key and epoch (see
 * [ArtworkPathMemo.claimRevalidation]). The check is the ordinary read through
 * the document provider, so it finds exactly what a cold lookup would have:
 *
 * - the same path: nothing else happens;
 * - another path, or none: the check waits a moment and reads once more, and
 *   only if the second read gives the same answer is the cover known to have
 *   changed. Then the track's covers are dropped from every shelf of the
 *   [cache] and [coverChanged] tells the surfaces to read again, which is how a
 *   surface that shows the old real cover ends on the new one — or on the
 *   placeholder when the cover is gone. A mismatch the second read does not
 *   repeat was a hiccup of the provider, and changes nothing.
 *
 * It runs on [lane], a lane of its own (see [artworkCheckLane]) that no row
 * request ever queues behind, and it yields to the list: while any list request
 * that has no answer yet is queued or running ([requestsPending]), the check
 * waits, so it never delays a row that is still blank. The wait is bounded and
 * is looked at again right before a read. Shutting the lane down cancels what
 * is waiting.
 */
internal class ArtworkRevalidator(
    private val memo: () -> ArtworkPathMemo?,
    private val resolve: (String, AndroidArtworkSize) -> String?,
    private val cache: ArtworkCache,
    private val lane: CoroutineScope,
    private val requestsPending: () -> Boolean,
    private val coverChanged: (String) -> Unit,
    private val pollMs: Long = REVALIDATION_POLL_MS,
    private val confirmDelayMs: Long = REVALIDATION_CONFIRM_DELAY_MS,
) {
    /**
     * Called whenever the cover of [request] was just served from the memo or
     * from a shelf: schedules the check if, and only if, this is the first
     * reader since the entry became unverified. Cheap and safe on any thread.
     * A claim whose check cannot run, or is cancelled, is handed back to the
     * memo.
     */
    fun served(request: ArtworkRequest) {
        if (request.kind != ArtworkKind.TRACK) return
        val key = ArtworkPathKey(request.trackUri, request.size)
        val memo = memo() ?: return
        val servedPath = memo.claimRevalidation(key) ?: return
        if (!lane.isActive) {
            memo.releaseRevalidation(key, servedPath)
            return
        }
        lane.launch {
            try {
                revalidate(key, servedPath)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Throwable) {
                // Failing to confirm a cover is not a reason to lose the one on
                // screen, and an exception that escapes a lane ends the process.
                Log.w(TAG, "Could not re-check the cover of ${request.trackUri}", error)
            }
        }.invokeOnCompletion { cause ->
            // Only a cancellation reaches here: the check never answered, and the
            // memo outlives this loader, so the next one has to check it. Any
            // other end (confirmed, changed, failed) leaves the claim: it is made
            // for this epoch.
            if (cause != null) memo.releaseRevalidation(key, servedPath)
        }
    }

    private suspend fun yieldToUnansweredRequests() {
        var waited = 0L
        while (requestsPending() && waited < REVALIDATION_MAX_WAIT_MS) {
            delay(pollMs)
            waited += pollMs
        }
    }

    /**
     * One answer is not enough to take a cover off the screen: the provider can
     * fail in ways that read as ordinary answers. So a read that differs from
     * what was served ([servedPath]) is repeated after [confirmDelayMs], and
     * only the same answer twice is a change. Anything else — the old path
     * again, a third answer, a failing read — changes nothing, and the claim
     * stays: the entry is checked again at the next scan or in the next process
     * (the file still names what was served), never in a loop.
     *
     * Neither read goes through the memo ([ArtworkPathMemo.readingFresh]), so an
     * answer nobody has confirmed is never what a row is handed meanwhile.
     */
    private suspend fun revalidate(key: ArtworkPathKey, servedPath: String) {
        val memo = memo() ?: return
        val first = readFresh(memo, key, servedPath) ?: return
        if (first.path == servedPath) return
        delay(confirmDelayMs)
        val second = readFresh(memo, key, servedPath) ?: return
        if (second.path != first.path) return
        currentCoroutineContext().ensureActive()
        // Another size of this track may have found the change meanwhile and
        // dropped this entry with the rest: nothing is left here to evict.
        if (!memo.forgetPath(key, servedPath)) return
        memo.forgetOtherSizes(key)
        cache.dropTrackArtwork(key.trackUri)
        coverChanged(key.trackUri)
    }

    /** A provider answer ([path] is null for "no cover"), or null when the entry no longer holds [servedPath]. */
    private class Fresh(val path: String?)

    private suspend fun readFresh(memo: ArtworkPathMemo, key: ArtworkPathKey, servedPath: String): Fresh? {
        // Another size of this track may have found the change meanwhile and
        // dropped this entry with the rest: its answer is the news, and there is
        // nothing left here to compare.
        if (!memo.remembers(key, servedPath)) return null
        yieldToUnansweredRequests()
        return Fresh(memo.readingFresh { resolve(key.trackUri, key.size) })
    }
}

/**
 * Re-checks read the same tags through the same document provider as the rows,
 * so they get one thread of their own: a burst of checks (every shown cover
 * owes one after a scan) runs one after the other and never competes with the
 * two list readers, and a check that is slow delays no row.
 */
@OptIn(ExperimentalCoroutinesApi::class)
internal fun artworkCheckLane(): CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)
