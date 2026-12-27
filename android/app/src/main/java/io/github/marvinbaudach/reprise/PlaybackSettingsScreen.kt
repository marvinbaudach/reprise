package io.github.marvinbaudach.reprise

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.marvinbaudach.reprise.settings.SettingsSwitchRow
import java.util.Locale
import kotlin.math.roundToInt
import uniffi.reprise_android_ffi.AndroidReplayGainMode

internal data class EqualizerBandUi(
    val frequencyHz: Double,
    val gainDb: Double,
    val minimumGainDb: Double,
    val maximumGainDb: Double,
)

internal data class EqualizerPresetUi(
    val name: String,
    val curve: List<EqualizerCurvePoint>,
)

/**
 * Why there are no bands to show. Read only when the list is empty — the screen
 * must not name a cause it does not know, and "start playback" is false while a
 * track is already playing on a device that gave us no equalizer at all.
 */
internal enum class EqualizerBandsAbsence {
    /** No audio session yet, so there is nothing to ask about the bands. */
    NO_PLAYBACK_YET,

    /** There is a session, and this device provided no equalizer for it. */
    NO_EQUALIZER_ON_THIS_DEVICE,
}

internal data class PlaybackSettingsUiState(
    val equalizerEnabled: Boolean,
    val gaplessEnabled: Boolean,
    val equalizerBands: List<EqualizerBandUi>,
    val equalizerBandsAbsence: EqualizerBandsAbsence = EqualizerBandsAbsence.NO_PLAYBACK_YET,
    val error: String? = null,
    val equalizerCurve: List<EqualizerCurvePoint> = emptyList(),
    val equalizerPresets: List<EqualizerPresetUi> = emptyList(),
    val volumeKeySkipGestureEnabled: Boolean = true,
    val replayGainMode: AndroidReplayGainMode = AndroidReplayGainMode.TRACK,
    val artworkDownloadsEnabled: Boolean = true,
)

/**
 * The settings screen before its state has arrived. It exists so that a
 * rotation, which recreates the activity and throws the loaded settings away
 * while restoring the fact that this screen was open, cannot leave a blank
 * full-screen surface with no header and no visible way back.
 */
@Composable
internal fun PlaybackSettingsLoading(close: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
    ) {
        SettingsHeader(
            stringResource(R.string.settings_title),
            stringResource(R.string.settings_back_to_library),
            close,
        )
        Text(
            stringResource(R.string.settings_audio_loading),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
internal fun PlaybackSettingsScreen(
    state: PlaybackSettingsUiState,
    themeSelection: MobileThemeSelection,
    close: () -> Unit,
    setEqualizerEnabled: (Boolean) -> Unit,
    replaceEqualizerCurve: (List<EqualizerCurvePoint>) -> Unit,
    setGaplessEnabled: (Boolean) -> Unit,
    selectTheme: (MobileTheme) -> Unit,
    setVolumeKeySkipGestureEnabled: (Boolean) -> Unit = {},
    pageTitle: String = stringResource(R.string.settings_audio_title),
    backContentDescription: String = stringResource(R.string.settings_back_to_library),
    setReplayGainMode: (AndroidReplayGainMode) -> Unit = {},
    draftResetKey: Int = 0,
) {
    var confirmEdit by rememberSaveable { mutableStateOf(false) }
    var editing by rememberSaveable { mutableStateOf(false) }
    var bandsExpanded by rememberSaveable { mutableStateOf(false) }
    // Keyed on the bands and on [draftResetKey], which moves only once every write
    // has settled: an error published while a band is dragged must not throw the
    // draft away, because a newer write is pending for it, but after a failed
    // last write nothing is pending and the thumb has to return to what is stored.
    var bands by remember(state.equalizerBands, draftResetKey) {
        mutableStateOf(state.equalizerBands)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .testTag("settings-page-audio")
            .padding(horizontal = 16.dp),
    ) {
        SettingsHeader(pageTitle, backContentDescription, close)
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item { SettingsSectionTitle(stringResource(R.string.settings_audio_playback)) }
            item {
                SettingsSwitchRow(
                    title = stringResource(R.string.settings_audio_gapless),
                    supporting = stringResource(R.string.settings_audio_gapless_supporting),
                    checked = state.gaplessEnabled,
                    onCheckedChange = setGaplessEnabled,
                )
            }
            item {
                ReplayGainModePicker(state.replayGainMode, setReplayGainMode)
            }
            item {
                SettingsSwitchRow(
                    title = stringResource(R.string.settings_audio_volume_keys),
                    supporting = stringResource(R.string.settings_audio_volume_keys_supporting),
                    checked = state.volumeKeySkipGestureEnabled,
                    onCheckedChange = setVolumeKeySkipGestureEnabled,
                )
            }
            item { HorizontalDivider() }
            item { SettingsSectionTitle(stringResource(R.string.settings_equalizer)) }
            item {
                SettingsSwitchRow(
                    title = stringResource(R.string.settings_equalizer),
                    supporting = stringResource(R.string.settings_equalizer_supporting),
                    checked = state.equalizerEnabled,
                    onCheckedChange = setEqualizerEnabled,
                )
            }
            if (state.equalizerPresets.isNotEmpty()) {
                item {
                    EqualizerPresetPicker(
                        presets = state.equalizerPresets,
                        selected = state.equalizerPresets.firstOrNull { preset ->
                            preset.curve == state.equalizerCurve
                        },
                        select = { preset -> replaceEqualizerCurve(preset.curve) },
                    )
                }
            }
            item {
                val bandsToggleLabel = stringResource(
                    if (bandsExpanded) {
                        R.string.settings_equalizer_collapse_bands
                    } else {
                        R.string.settings_equalizer_expand_bands
                    },
                )
                TextButton(
                    onClick = { bandsExpanded = !bandsExpanded },
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { contentDescription = bandsToggleLabel },
                ) {
                    Text(
                        stringResource(R.string.settings_equalizer_adjust_bands),
                        modifier = Modifier.weight(1f),
                    )
                    MaterialSymbol(if (bandsExpanded) "expand_less" else "expand_more", "")
                }
            }
            if (bandsExpanded && bands.isEmpty()) {
                item {
                    Text(
                        stringResource(
                            when (state.equalizerBandsAbsence) {
                                EqualizerBandsAbsence.NO_PLAYBACK_YET ->
                                    R.string.settings_equalizer_no_playback
                                EqualizerBandsAbsence.NO_EQUALIZER_ON_THIS_DEVICE ->
                                    R.string.settings_equalizer_none_on_device
                            },
                        ),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            } else if (bandsExpanded) {
                itemsIndexed(bands) { index, band ->
                    EqualizerBandRow(
                        band = band,
                        editing = editing,
                        change = { gainDb ->
                            bands = bands.toMutableList().also { mutable ->
                                mutable[index] = band.copy(gainDb = gainDb)
                            }
                            replaceEqualizerCurve(
                                bands.map { current ->
                                    EqualizerCurvePoint(current.frequencyHz, current.gainDb)
                                },
                            )
                        },
                    )
                }
                item {
                    Button(
                        onClick = { confirmEdit = true },
                        enabled = !editing,
                    ) {
                        Text(
                            stringResource(
                                if (editing) {
                                    R.string.settings_equalizer_editing
                                } else {
                                    R.string.settings_equalizer_edit
                                },
                            ),
                        )
                    }
                }
            }
            state.error?.let { error ->
                item {
                    Text(
                        error,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
            item { androidx.compose.foundation.layout.Spacer(Modifier.height(24.dp)) }
        }
    }

    if (confirmEdit) {
        AlertDialog(
            onDismissRequest = { confirmEdit = false },
            title = { Text(stringResource(R.string.settings_equalizer_replace_title)) },
            text = {
                Text(stringResource(R.string.settings_equalizer_replace_message))
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmEdit = false
                        editing = true
                    },
                ) {
                    Text(stringResource(R.string.common_continue))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmEdit = false }) {
                    Text(stringResource(R.string.common_cancel))
                }
            },
        )
    }
}

@Composable
private fun ReplayGainModePicker(
    selected: AndroidReplayGainMode,
    select: (AndroidReplayGainMode) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                stringResource(R.string.settings_audio_normalization),
                style = MaterialTheme.typography.bodyLarge,
            )
            Text(
                stringResource(R.string.settings_audio_normalization_supporting),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        TextButton(onClick = { expanded = true }) {
            Text(stringResource(replayGainModeLabelRes(selected)))
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            AndroidReplayGainMode.entries.forEach { mode ->
                DropdownMenuItem(
                    text = { Text(stringResource(replayGainModeLabelRes(mode))) },
                    onClick = {
                        expanded = false
                        select(mode)
                    },
                )
            }
        }
    }
}

@StringRes
private fun replayGainModeLabelRes(mode: AndroidReplayGainMode): Int = when (mode) {
    AndroidReplayGainMode.OFF -> R.string.settings_replaygain_off
    AndroidReplayGainMode.TRACK -> R.string.settings_replaygain_track
    AndroidReplayGainMode.ALBUM -> R.string.settings_replaygain_album
}

@Composable
private fun EqualizerPresetPicker(
    presets: List<EqualizerPresetUi>,
    selected: EqualizerPresetUi?,
    select: (EqualizerPresetUi) -> Unit,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    Column {
        Text(
            stringResource(R.string.settings_equalizer_preset),
            style = MaterialTheme.typography.bodyLarge,
        )
        val chooseLabel = stringResource(R.string.settings_equalizer_choose_preset)
        androidx.compose.foundation.layout.Box {
            Button(
                onClick = { expanded = true },
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { contentDescription = chooseLabel },
            ) {
                Text(selected?.name ?: stringResource(R.string.settings_equalizer_custom))
            }
            DropdownMenu(
                expanded = expanded,
                onDismissRequest = { expanded = false },
            ) {
                presets.forEach { preset ->
                    DropdownMenuItem(
                        text = { Text(preset.name) },
                        onClick = {
                            expanded = false
                            select(preset)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun SettingsHeader(
    title: String,
    backContentDescription: String,
    close: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(64.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = close) {
            MaterialSymbol("arrow_back", backContentDescription)
        }
        Text(title, style = MaterialTheme.typography.titleLarge)
    }
}

@Composable
private fun SettingsSectionTitle(title: String) {
    Text(
        title,
        color = MaterialTheme.colorScheme.primary,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(top = 8.dp),
    )
}

@Composable
private fun EqualizerBandRow(
    band: EqualizerBandUi,
    editing: Boolean,
    change: (Double) -> Unit,
) {
    val frequency = frequencyLabel(band.frequencyHz)
    val bandDescription = stringResource(R.string.settings_equalizer_band_description, frequency)
    val gainText = stringResource(R.string.settings_equalizer_gain_db, formatGain(band.gainDb))
    Column {
        Row(modifier = Modifier.fillMaxWidth()) {
            Text(frequency, modifier = Modifier.weight(1f))
            Text(
                gainText,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Slider(
            value = band.gainDb.toFloat(),
            onValueChange = { change(it.toDouble()) },
            valueRange = band.minimumGainDb.toFloat()..band.maximumGainDb.toFloat(),
            enabled = editing,
            // The range info a slider carries says a percentage, which is not
            // what the visible label says. Say the gain instead.
            modifier = Modifier.semantics {
                contentDescription = bandDescription
                stateDescription = gainText
            },
        )
    }
}

@Composable
private fun frequencyLabel(frequencyHz: Double): String =
    if (frequencyHz < 1_000.0) {
        stringResource(R.string.settings_equalizer_frequency_hz, frequencyHz.roundToInt().toString())
    } else {
        val kilohertz = frequencyHz / 1_000.0
        val rendered = if (kilohertz == kilohertz.roundToInt().toDouble()) {
            kilohertz.roundToInt().toString()
        } else {
            "%.1f".format(Locale.ROOT, kilohertz)
        }
        stringResource(R.string.settings_equalizer_frequency_khz, rendered)
    }

private fun formatGain(gainDb: Double): String = if (gainDb >= 0.0) {
    "+%.1f".format(Locale.ROOT, gainDb)
} else {
    "%.1f".format(Locale.ROOT, gainDb)
}
