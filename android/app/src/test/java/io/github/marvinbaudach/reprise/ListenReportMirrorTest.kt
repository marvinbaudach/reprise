package io.github.marvinbaudach.reprise

import android.Manifest
import android.content.Context
import android.content.pm.ProviderInfo
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsProvider
import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowContentResolver

/** MTP-71: the phone reports its listens into the mirror and reads the acknowledgement there. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class ListenReportMirrorTest {
    private val resolver get() = RuntimeEnvironment.getApplication().contentResolver

    @Test
    fun mtp_71_the_report_is_written_into_the_mirror_root_and_not_the_tree_root() {
        val provider = MirrorTreeProvider.install()
        val files = listenReportFiles(resolver, provider.treeUri, provider.mirrorUri.toString())

        files.writeReport(byteArrayOf(1, 2, 3))

        assertArrayEquals(
            byteArrayOf(1, 2, 3),
            provider.bytes(MirrorTreeProvider.MIRROR_ID, LISTEN_REPORT_FILE_NAME),
        )
        assertFalse(provider.has(MirrorTreeProvider.TREE_ID, LISTEN_REPORT_FILE_NAME))
    }

    @Test
    fun mtp_71_the_acknowledgement_is_read_from_the_mirror_root() {
        val provider = MirrorTreeProvider.install()
        provider.add(MirrorTreeProvider.TREE_ID, LISTEN_REPORT_ACKNOWLEDGEMENT_FILE_NAME, byteArrayOf(9))
        provider.add(MirrorTreeProvider.MIRROR_ID, LISTEN_REPORT_ACKNOWLEDGEMENT_FILE_NAME, byteArrayOf(7, 8))
        val files = listenReportFiles(resolver, provider.treeUri, provider.mirrorUri.toString())

        assertArrayEquals(byteArrayOf(7, 8), files.readAcknowledgement())
    }

    @Test
    fun mtp_71_without_a_followed_mirror_the_report_stays_in_the_tree_root() {
        val provider = MirrorTreeProvider.install()
        val files = listenReportFiles(resolver, provider.treeUri, null)

        files.writeReport(byteArrayOf(4))

        assertArrayEquals(
            byteArrayOf(4),
            provider.bytes(MirrorTreeProvider.TREE_ID, LISTEN_REPORT_FILE_NAME),
        )
        assertFalse(provider.has(MirrorTreeProvider.MIRROR_ID, LISTEN_REPORT_FILE_NAME))
    }

    @Test
    fun mtp_71_a_remembered_mirror_of_another_tree_is_ignored() {
        val provider = MirrorTreeProvider.install()
        val elsewhere = "content://other.authority/tree/primary%3AMusic/document/primary%3AMusic%2FReprise"
        val files = listenReportFiles(resolver, provider.treeUri, elsewhere)

        files.writeReport(byteArrayOf(5))

        assertArrayEquals(
            byteArrayOf(5),
            provider.bytes(MirrorTreeProvider.TREE_ID, LISTEN_REPORT_FILE_NAME),
        )
        assertEquals(1, provider.count(LISTEN_REPORT_FILE_NAME))
    }
}

/** A tree whose root holds a `Reprise` folder, the way the desktop's mirror sits in `Music`. */
private class MirrorTreeProvider : DocumentsProvider() {
    private data class Document(
        val id: String,
        val parentId: String?,
        val displayName: String,
        val isDirectory: Boolean,
        val file: File?,
    )

    val treeUri: Uri = Uri.parse("content://$AUTHORITY/tree/$TREE_ID")
    val mirrorUri: Uri = Uri.parse("content://$AUTHORITY/tree/$TREE_ID/document/$MIRROR_ID")

    private val documents = linkedMapOf<String, Document>()
    private lateinit var storage: File
    private var nextId = 1

    override fun onCreate(): Boolean {
        storage = checkNotNull(context).cacheDir.resolve("mirror-tree-provider").also {
            it.deleteRecursively()
            it.mkdirs()
        }
        documents[TREE_ID] = Document(TREE_ID, null, "Music", true, null)
        documents[MIRROR_ID] = Document(MIRROR_ID, TREE_ID, "Reprise", true, null)
        return true
    }

    override fun queryRoots(projection: Array<out String>?): Cursor =
        MatrixCursor(projection ?: emptyArray())

    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor =
        cursor(projection, listOfNotNull(documents[documentId]))

    override fun queryChildDocuments(
        parentDocumentId: String,
        projection: Array<out String>?,
        sortOrder: String?,
    ): Cursor = cursor(
        projection,
        synchronized(this) { documents.values.filter { it.parentId == parentDocumentId } },
    )

    /** A document belongs to a tree through any ancestor, not only through its direct parent. */
    @Synchronized
    override fun isChildDocument(parentDocumentId: String, documentId: String): Boolean {
        var ancestor = documents[documentId]?.parentId
        while (ancestor != null) {
            if (ancestor == parentDocumentId) return true
            ancestor = documents[ancestor]?.parentId
        }
        return false
    }

    override fun createDocument(
        parentDocumentId: String,
        mimeType: String,
        displayName: String,
    ): String = add(parentDocumentId, displayName, byteArrayOf())

    override fun openDocument(
        documentId: String,
        mode: String,
        signal: CancellationSignal?,
    ): ParcelFileDescriptor {
        val document = synchronized(this) { checkNotNull(documents[documentId]) }
        return ParcelFileDescriptor.open(
            checkNotNull(document.file),
            ParcelFileDescriptor.parseMode(mode),
        )
    }

    @Synchronized
    fun add(parentId: String, displayName: String, bytes: ByteArray): String {
        val id = "document-${nextId++}"
        val file = storage.resolve(id).also { it.writeBytes(bytes) }
        documents[id] = Document(id, parentId, displayName, false, file)
        return id
    }

    @Synchronized
    fun has(parentId: String, displayName: String): Boolean = find(parentId, displayName) != null

    @Synchronized
    fun bytes(parentId: String, displayName: String): ByteArray =
        checkNotNull(find(parentId, displayName)?.file).readBytes()

    private fun find(parentId: String, displayName: String): Document? =
        documents.values.firstOrNull { it.parentId == parentId && it.displayName == displayName }

    @Synchronized
    fun count(displayName: String): Int = documents.values.count { it.displayName == displayName }

    private fun cursor(projection: Array<out String>?, rows: List<Document>): Cursor {
        val columns = projection ?: DOCUMENT_PROJECTION
        return MatrixCursor(columns).also { cursor ->
            for (document in rows) {
                cursor.newRow().also { row ->
                    for (column in columns) {
                        row.add(
                            when (column) {
                                DocumentsContract.Document.COLUMN_DOCUMENT_ID -> document.id
                                DocumentsContract.Document.COLUMN_DISPLAY_NAME -> document.displayName
                                DocumentsContract.Document.COLUMN_MIME_TYPE ->
                                    if (document.isDirectory) {
                                        DocumentsContract.Document.MIME_TYPE_DIR
                                    } else {
                                        "application/octet-stream"
                                    }
                                else -> null
                            },
                        )
                    }
                }
            }
        }
    }

    companion object {
        private const val AUTHORITY = "io.github.marvinbaudach.reprise.mirror-tree-test"
        const val TREE_ID = "tree-root"
        const val MIRROR_ID = "mirror-root"
        private val DOCUMENT_PROJECTION = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )

        fun install(): MirrorTreeProvider {
            val context = RuntimeEnvironment.getApplication() as Context
            return MirrorTreeProvider().also { provider ->
                provider.attachInfo(
                    context,
                    ProviderInfo().apply {
                        authority = AUTHORITY
                        exported = true
                        grantUriPermissions = true
                        readPermission = Manifest.permission.MANAGE_DOCUMENTS
                        writePermission = Manifest.permission.MANAGE_DOCUMENTS
                    },
                )
                ShadowContentResolver.registerProviderInternal(AUTHORITY, provider)
            }
        }
    }
}
