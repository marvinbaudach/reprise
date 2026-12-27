package io.github.marvinbaudach.reprise.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Button
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.marvinbaudach.reprise.CountNoun
import io.github.marvinbaudach.reprise.MaterialSymbol
import io.github.marvinbaudach.reprise.R
import io.github.marvinbaudach.reprise.countLabel

@Composable
internal fun LibrarySettingsPage(
    titleCount: Long,
    albumCount: Long,
    artistCount: Long,
    folderName: String?,
    artworkDownloadsEnabled: Boolean,
    setArtworkDownloadsEnabled: (Boolean) -> Unit,
    back: () -> Unit,
    chooseFolder: () -> Unit,
    rescan: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        SettingsTopAppBar(
            title = stringResource(R.string.settings_library_title),
            backContentDescription = stringResource(R.string.settings_back_to_settings),
            back = back,
        )
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item { SettingsSectionTitle(stringResource(R.string.settings_library_scan_folder)) }
            item {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        stringResource(R.string.settings_library_selected_folder),
                        style = MaterialTheme.typography.bodyLarge,
                    )
                    // The name, or the count when the provider's document id is
                    // not a path — see `folderLabel`. Printing an opaque token
                    // would be worse than saying nothing.
                    Text(
                        folderName ?: stringResource(R.string.settings_library_one_folder),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Button(onClick = chooseFolder) {
                        Text(stringResource(R.string.settings_library_choose_folder))
                    }
                }
            }
            item { SettingsSectionTitle(stringResource(R.string.settings_library_section)) }
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val resources = LocalResources.current
                    Text(
                        listOf(
                            resources.countLabel(CountNoun.TITLES, titleCount),
                            resources.countLabel(CountNoun.ALBUMS, albumCount),
                            resources.countLabel(CountNoun.ARTISTS, artistCount),
                        ).joinToString(" · "),
                        modifier = Modifier.weight(1f),
                        style = MaterialTheme.typography.bodyLarge,
                    )
                    IconButton(onClick = rescan) {
                        MaterialSymbol("refresh", stringResource(R.string.settings_library_rescan))
                    }
                }
            }
            item { SettingsSectionTitle(stringResource(R.string.settings_artwork_section)) }
            item {
                SettingsSwitchRow(
                    title = stringResource(R.string.settings_artwork_download),
                    supporting = stringResource(R.string.settings_artwork_download_supporting),
                    checked = artworkDownloadsEnabled,
                    onCheckedChange = setArtworkDownloadsEnabled,
                )
            }
        }
    }
}
