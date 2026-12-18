package io.github.marvinbaudach.reprise

import android.app.backup.BackupAgent
import android.app.backup.BackupDataInput
import android.app.backup.BackupDataOutput
import android.app.backup.FullBackupDataOutput
import android.os.ParcelFileDescriptor
import android.util.Log
import java.io.IOException
import uniffi.reprise_android_ffi.acquireDatabaseBackupHold

/**
 * How long the agent waits for the database's write lock before it gives up.
 * A long scan transaction can hold it; the agent then throws before any file
 * of this run is written to the backup stream. What happens to the previously
 * stored set is up to the transport: the platform's local test transport
 * discards it, other transports were not measured.
 */
private const val HOLD_WAIT_MILLIS = 30_000UL

private const val LOG_TAG = "Reprise"

/** The database while it is held still; [release] lets writers commit again. */
internal fun interface HeldDatabase {
    fun release()
}

/**
 * Runs [block] while the database is held still, and releases the hold
 * afterwards, whatever [block] does.
 *
 * [acquire] yields `null` when there is no database to hold; the block then
 * runs without one. Fail closed: when [acquire] throws, [block] does not run
 * and the failure leaves as an [IOException] before any file of this run is
 * written to the backup stream, so no file is copied unheld. What happens to
 * the previously stored set is up to the transport: the platform's local test
 * transport discards it, other transports were not measured. A failing
 * release is reported to [onReleaseFailure] and never masks what the block
 * did.
 */
internal fun <T> withDatabaseHeld(
    acquire: () -> HeldDatabase?,
    onReleaseFailure: (Throwable) -> Unit = {},
    block: () -> T,
): T {
    val hold = try {
        acquire()
    } catch (error: Exception) {
        throw IOException("the database could not be held for the backup", error)
    } catch (error: LinkageError) {
        throw IOException("the native library is unavailable for the backup", error)
    }
    try {
        return block()
    } finally {
        if (hold != null) {
            try {
                hold.release()
            } catch (error: Exception) {
                onReleaseFailure(error)
            }
        }
    }
}

/**
 * Backs up the include lists in `backup_rules.xml` and
 * `data_extraction_rules.xml`, with the database held still.
 *
 * The platform runs this agent inside the app's own process, which may be in
 * the foreground and writing. The database is two files, `reprise.db` and its
 * WAL, copied one after the other; a checkpoint between the two reads would
 * store a pair that does not open. While the hold has the write lock the WAL
 * does not change; the main file can still receive a passive backfill from a
 * checkpoint another connection began just before the lock was taken, which
 * only copies frames that stay in the WAL, so the pair is at worst what a
 * crash mid-checkpoint leaves, and SQLite recovers that. The key-value
 * callbacks stay empty because the agent only ever does a full backup, and
 * restore is the platform's own.
 *
 * This must not reach for `sharedMusicLibrary()` or assume
 * [RepriseApplication]: when the app is not running, the platform starts the
 * process in restricted mode with the base `Application`.
 */
class RepriseBackupAgent : BackupAgent() {
    override fun onBackup(
        oldState: ParcelFileDescriptor?,
        data: BackupDataOutput?,
        newState: ParcelFileDescriptor?,
    ) = Unit

    override fun onRestore(
        data: BackupDataInput?,
        appVersionCode: Int,
        newState: ParcelFileDescriptor?,
    ) = Unit

    /**
     * Takes the hold in the measure pass and in the write pass on purpose: the two passes cannot
     * be told apart without reflection, and a refusal only in the write pass would report
     * success with a manifest-only set (#1470, see docs/plans/android-backup-hold.md).
     */
    override fun onFullBackup(data: FullBackupDataOutput?) {
        withDatabaseHeld(
            acquire = { holdDatabase() },
            onReleaseFailure = { Log.w(LOG_TAG, "Could not release the backup hold", it) },
        ) {
            super.onFullBackup(data)
        }
    }

    private fun holdDatabase(): HeldDatabase? {
        val hold = acquireDatabaseBackupHold(filesDir.path, HOLD_WAIT_MILLIS) ?: return null
        return HeldDatabase {
            try {
                hold.release()
            } finally {
                hold.close()
            }
        }
    }
}
