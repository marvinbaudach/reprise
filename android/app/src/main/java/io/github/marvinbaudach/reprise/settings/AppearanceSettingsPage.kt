package io.github.marvinbaudach.reprise.settings

import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import io.github.marvinbaudach.reprise.MobileTheme
import io.github.marvinbaudach.reprise.MobileThemeSelection
import io.github.marvinbaudach.reprise.R

@Composable
internal fun AppearanceSettingsPage(
    themeSelection: MobileThemeSelection,
    selectTheme: (MobileTheme) -> Unit,
    back: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        SettingsTopAppBar(
            title = stringResource(R.string.settings_appearance_title),
            backContentDescription = stringResource(R.string.settings_back_to_settings),
            back = back,
        )
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp),
        ) {
            item { SettingsSectionTitle(stringResource(R.string.settings_appearance_theme)) }
            items(themeSelection.availableThemes) { theme ->
                ThemeChoiceRow(
                    theme = theme,
                    selected = themeSelection.palette == theme,
                    select = { selectTheme(theme) },
                )
            }
        }
    }
}

@Composable
private fun ThemeChoiceRow(
    theme: MobileTheme,
    selected: Boolean,
    select: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .selectable(selected = selected, onClick = select, role = Role.RadioButton),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(stringResource(theme.displayNameRes()))
            Text(
                stringResource(
                    when (theme) {
                        MobileTheme.NOCTURNE -> R.string.settings_theme_nocturne_summary
                        MobileTheme.DYNAMIC -> R.string.settings_theme_dynamic_summary
                    },
                ),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        RadioButton(selected = selected, onClick = null)
    }
}
