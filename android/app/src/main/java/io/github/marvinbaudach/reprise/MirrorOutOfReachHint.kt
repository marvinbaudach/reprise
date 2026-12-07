package io.github.marvinbaudach.reprise

import android.provider.DocumentsContract
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** MTP-73: marks the hint, for tests and for accessibility services that look for it. */
internal const val MIRROR_OUT_OF_REACH_HINT_TAG = "mirror-out-of-reach-hint"

/**
 * Whether the desktop's mirror, `Music/Reprise`, exists on this device but lies
 * outside the folder the user granted, so no scan can ever see it (MTP-73). It
 * is false when there is no granted folder yet, when the mirror is not there
 * (or storage will not say, which is the same here), and when the granted folder
 * is the mirror, holds it, or is the whole storage volume.
 */
internal fun mirrorOutOfReach(
    grantedTreeUri: String?,
    repriseFolderExists: () -> Boolean = ::repriseMusicFolderExists,
): Boolean {
    val treeDocumentId = grantedTreeUri
        ?.let { runCatching { DocumentsContract.getTreeDocumentId(it.toUri()) }.getOrNull() }
        ?: return false
    if (!runCatching(repriseFolderExists).getOrDefault(false)) return false
    return !treeContains(treeDocumentId, REPRISE_MUSIC_DOCUMENT)
}

/**
 * Whether the document [documentId] lies in, or is, the tree rooted at
 * [treeDocumentId]. A volume root (`primary:`) already ends in its separator.
 */
internal fun treeContains(treeDocumentId: String, documentId: String): Boolean {
    val prefix = if (treeDocumentId.endsWith(":")) treeDocumentId else "$treeDocumentId/"
    return documentId == treeDocumentId || documentId.startsWith(prefix)
}

/**
 * A persistent line above the library that points out a mirror it cannot reach,
 * with the action that opens the folder picker at `Music/Reprise`
 * ([folderPickerInitialUri] points the picker there while the folder exists).
 * It draws nothing until the check has found the mirror out of reach, and it is
 * decided again whenever [folderUri] changes, so choosing a folder that holds
 * the mirror removes it.
 */
@Composable
internal fun MirrorOutOfReachHint(
    folderUri: String?,
    chooseFolder: () -> Unit,
    repriseFolderExists: () -> Boolean = ::repriseMusicFolderExists,
) {
    val outOfReach by produceState(false, folderUri) {
        value = withContext(Dispatchers.IO) { mirrorOutOfReach(folderUri, repriseFolderExists) }
    }
    if (!outOfReach) return
    Surface(
        modifier = Modifier.fillMaxWidth().testTag(MIRROR_OUT_OF_REACH_HINT_TAG),
        color = MaterialTheme.colorScheme.secondaryContainer,
        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.mirror_hint_message),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = chooseFolder) {
                Text(stringResource(R.string.mirror_hint_action))
            }
        }
    }
}
