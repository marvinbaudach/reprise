package io.github.marvinbaudach.reprise

import android.content.Context
import android.content.SharedPreferences
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class NotificationPromptMemoryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val carriedOver: SharedPreferences =
        context.getSharedPreferences("memory-test-carried", Context.MODE_PRIVATE)
    private val deviceState: SharedPreferences =
        context.getSharedPreferences("memory-test-device", Context.MODE_PRIVATE)

    private fun memory() = NotificationPromptMemory(deviceState, carriedOver)

    @Test
    fun anOldInstallationKeepsItsAnswerAndMovesItToTheDeviceFile() {
        carriedOver.edit().putBoolean(NOTIFICATION_PERMISSION_ASKED, true).commit()

        assertTrue(memory().alreadyAsked())

        assertTrue(deviceState.getBoolean(NOTIFICATION_PERMISSION_ASKED, false))
        assertFalse(carriedOver.contains(NOTIFICATION_PERMISSION_ASKED))
        // The move happened once: a second look no longer needs the old key.
        assertTrue(memory().alreadyAsked())
    }

    @Test
    fun aFreshDeviceWithRestoredPreferencesThatLackTheFlagIsAsked() {
        carriedOver.edit().putString(TREE_URI_PREFERENCE, "content://provider/tree/Music").commit()

        assertFalse(memory().alreadyAsked())
    }

    @Test
    fun theAnswerIsRememberedOnlyInTheDeviceFile() {
        memory().markAsked()

        assertTrue(memory().alreadyAsked())
        assertTrue(deviceState.getBoolean(NOTIFICATION_PERMISSION_ASKED, false))
        assertFalse(carriedOver.contains(NOTIFICATION_PERMISSION_ASKED))
    }
}
