package io.github.marvinbaudach.reprise

import android.content.ContentResolver
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import androidx.core.net.toUri
import java.io.FileNotFoundException
import java.io.IOException

// Enforced across Rust and Kotlin by scripts/check-listen-report-parity.sh.
internal const val LISTEN_REPORT_FILE_NAME = "reprise-listens-back.rpl"
internal const val LISTEN_REPORT_ACKNOWLEDGEMENT_FILE_NAME = "reprise-listens-back-ack.rpl"

/** The desktop mirror the last scan followed, as a document URI inside the granted tree. */
internal const val MIRROR_ROOT_URI_PREFERENCE = "library_mirror_root_uri"

/**
 * Moves Core-produced report bytes across the Android storage boundary.
 *
 * Reading the acknowledgement is deliberately fail-open: absence, truncation,
 * revoked access and provider I/O all become `null`, which tells Rust to prune
 * nothing. Report production or writing remains an explicit failure.
 */
internal class ListenReportWriter(
    private val readAcknowledgement: () -> ByteArray?,
    private val produceReport: (ByteArray?) -> ByteArray,
    private val writeReport: (ByteArray) -> Unit,
) {
    fun publish(): Result<Unit> {
        val acknowledgement = runCatching(readAcknowledgement).getOrNull()
        return runCatching { writeReport(produceReport(acknowledgement)) }
    }
}

/**
 * The files of the listen report, in the folder the desktop reads them from:
 * the mirror root when the last scan followed a mirror inside [treeUri]
 * (MTP-71), else the root of the tree. A remembered mirror that does not lie in
 * this tree is a leftover of an earlier folder choice and is ignored.
 */
internal fun listenReportFiles(
    resolver: ContentResolver,
    treeUri: Uri,
    mirrorRootUri: String?,
): AndroidListenReportFiles = AndroidListenReportFiles(
    resolver,
    treeUri,
    mirrorRootUri
        ?.takeIf { it.startsWith("$treeUri/document/") }
        ?.let { runCatching { DocumentsContract.getDocumentId(it.toUri()) }.getOrNull() },
)

/**
 * Kotlin's read/write ownership of one folder of the selected DocumentsProvider
 * tree: the document [directoryDocumentId], the tree's root when it is null.
 * The root's id is read when a file is touched, so a malformed tree address fails
 * inside the report's guarded publish and not while the files are being built.
 */
internal class AndroidListenReportFiles(
    private val resolver: ContentResolver,
    private val treeUri: Uri,
    private val directoryDocumentId: String? = null,
) {
    private fun directoryId(): String =
        directoryDocumentId ?: DocumentsContract.getTreeDocumentId(treeUri)

    fun readAcknowledgement(): ByteArray? {
        val document = child(LISTEN_REPORT_ACKNOWLEDGEMENT_FILE_NAME) ?: return null
        return resolver.openInputStream(document)?.use { input -> input.readBytes() }
            ?: throw IOException("The provider returned no acknowledgement stream")
    }

    fun writeReport(bytes: ByteArray) {
        synchronized(REPORT_WRITE_LOCK) {
            // Library configuration and the playback service can publish at
            // the same time. Keep lookup, optional creation and truncation one
            // transaction so both cannot observe the canonical name missing.
            val document = child(LISTEN_REPORT_FILE_NAME) ?: createReport()
            resolver.openOutputStream(document, "wt")?.use { output ->
                output.write(bytes)
                output.flush()
            } ?: throw IOException("The provider returned no report stream")
        }
    }

    private fun child(displayName: String): Uri? {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(
            treeUri,
            directoryId(),
        )
        return resolver.query(children, CHILD_PROJECTION, Bundle.EMPTY, null)?.use { cursor ->
            val idColumn = cursor.getColumnIndexOrThrow(
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            )
            val nameColumn = cursor.getColumnIndexOrThrow(
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            )
            while (cursor.moveToNext()) {
                if (cursor.getString(nameColumn) == displayName) {
                    return@use DocumentsContract.buildDocumentUriUsingTree(
                        treeUri,
                        cursor.getString(idColumn),
                    )
                }
            }
            null
        }
    }

    private fun createReport(): Uri {
        val directory = DocumentsContract.buildDocumentUriUsingTree(treeUri, directoryId())
        return DocumentsContract.createDocument(
            resolver,
            directory,
            "application/octet-stream",
            LISTEN_REPORT_FILE_NAME,
        ) ?: throw FileNotFoundException("The provider did not create the listen report")
    }

    private companion object {
        val REPORT_WRITE_LOCK = Any()
        val CHILD_PROJECTION = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
        )
    }
}
