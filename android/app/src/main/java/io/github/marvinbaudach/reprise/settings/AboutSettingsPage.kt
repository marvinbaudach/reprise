package io.github.marvinbaudach.reprise.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.marvinbaudach.reprise.BuildConfig
import io.github.marvinbaudach.reprise.R

@Composable
internal fun AboutSettingsPage(back: () -> Unit) {
    Column(modifier = Modifier.fillMaxSize()) {
        SettingsTopAppBar(
            title = stringResource(R.string.settings_about_title),
            backContentDescription = stringResource(R.string.settings_back_to_settings),
            back = back,
        )
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp),
        ) {
            item { SettingsSectionTitle(stringResource(R.string.settings_about_versions)) }
            item {
                AboutValue(
                    label = stringResource(R.string.settings_about_mobile),
                    value = "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})",
                )
            }
            item {
                AboutValue(
                    label = stringResource(R.string.settings_about_core),
                    value = BuildConfig.REPRISE_CORE_VERSION,
                )
            }
            item { SettingsSectionTitle(stringResource(R.string.settings_about_licence)) }
            item {
                AboutValue(
                    label = stringResource(R.string.settings_about_frontend),
                    value = BuildConfig.REPRISE_MOBILE_LICENSE,
                )
            }
            item {
                AboutValue(
                    label = stringResource(R.string.settings_about_core),
                    value = BuildConfig.REPRISE_CORE_LICENSE,
                )
            }
        }
    }
}

@Composable
private fun AboutValue(label: String, value: String) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 8.dp),
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge)
        Text(
            value,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}
