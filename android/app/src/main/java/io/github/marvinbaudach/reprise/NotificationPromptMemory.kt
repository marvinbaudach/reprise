package io.github.marvinbaudach.reprise

import android.content.SharedPreferences
import androidx.core.content.edit

/** Beside `reprise_android`, which travels in a backup; the backup rules leave this file out. */
internal const val DEVICE_STATE_PREFERENCES_NAME = "reprise_device_state"

/**
 * Whether the notification permission was already asked on THIS device.
 *
 * The answer is device-bound, so it lives in [deviceState], which no backup
 * carries. Installations from before the split hold it in [carriedOver]
 * (`reprise_android`): it is moved over on first look, so those users are not
 * asked again and a later backup no longer carries it.
 */
internal class NotificationPromptMemory(
    private val deviceState: SharedPreferences,
    private val carriedOver: SharedPreferences,
) {
    fun alreadyAsked(): Boolean {
        if (deviceState.getBoolean(NOTIFICATION_PERMISSION_ASKED, false)) {
            return true
        }
        if (!carriedOver.getBoolean(NOTIFICATION_PERMISSION_ASKED, false)) {
            return false
        }
        markAsked()
        carriedOver.edit { remove(NOTIFICATION_PERMISSION_ASKED) }
        return true
    }

    fun markAsked() {
        deviceState.edit { putBoolean(NOTIFICATION_PERMISSION_ASKED, true) }
    }
}
