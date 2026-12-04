package io.github.marvinbaudach.reprise

import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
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
 * Serve first, check afterwards.
 *
 * A remembered thumbnail path answers at once, so the cover is on screen as
 * soon as the row is; whether the cover *behind* it is still the same is asked
 * afterwards, in the background, once per key and epoch (see
 * [ArtworkPathMemo.claimRevalidation]). The check is the ordinary read through
 * the document provider, so it finds exactly what a cold lookup would have:
 *
 * - the same path: the memo is confirmed and nothing else happens;
 * - another path, or none: the track's covers are dropped from every shelf of
 *   the [cache] and [coverChanged] tells the surfaces to read again, which is
 *   how a surface that shows the old real cover ends on the new one — or on the
 *   placeholder when the cover is gone.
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
                yieldToUnansweredRequests()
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

    private fun revalidate(key: ArtworkPathKey, servedPath: String) {
        val memo = memo() ?: return
        // Another size of this track may have found the change first and dropped
        // this entry with the rest: its answer is the news, there is nothing left
        // here to compare, read or evict.
        if (!memo.forgetPath(key, servedPath)) return
        val fresh = resolve(key.trackUri, key.size)
        if (fresh == servedPath) return
        memo.forgetOtherSizes(key)
        cache.dropTrackArtwork(key.trackUri)
        coverChanged(key.trackUri)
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
