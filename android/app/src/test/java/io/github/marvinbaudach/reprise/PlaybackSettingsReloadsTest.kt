package io.github.marvinbaudach.reprise

import android.os.Looper
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import uniffi.reprise_android_ffi.AndroidPlaybackSession

/**
 * A playback setting reaches the playing service whether or not any activity is
 * bound when its write lands: the write announces itself on a signal that
 * belongs to the process, and the service listens on it for as long as it
 * lives.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class PlaybackSettingsReloadsTest {
    private val application = RuntimeEnvironment.getApplication()
    private val changes = application.playbackSettingsChanges()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
    private val services = mutableListOf<ServiceController<CountingPlaybackService>>()

    @After
    fun tearDown() {
        scope.cancel()
        services.forEach(ServiceController<CountingPlaybackService>::destroy)
    }

    @Test
    fun everyAnnouncedWriteIsReloadedOnce() {
        var reloads = 0
        PlaybackSettingsReloads(changes) { reloads++ }.start(scope)

        changes.announce()
        changes.announce()

        assertEquals(2, reloads)
    }

    @Test
    fun aWriteAnnouncedBeforeTheObserverWasMadeIsNotReloaded() {
        changes.announce()
        var reloads = 0

        PlaybackSettingsReloads(changes) { reloads++ }.start(scope)

        assertEquals(0, reloads)
    }

    @Test
    fun aWriteThatLandsBetweenMakingAndStartingIsStillReloaded() {
        var reloads = 0
        val reloading = PlaybackSettingsReloads(changes) { reloads++ }

        changes.announce()
        reloading.start(scope)

        assertEquals(1, reloads)
    }

    @Test
    fun aFailingReloadDoesNotEndTheObserver() {
        var attempts = 0
        PlaybackSettingsReloads(changes) {
            attempts++
            error("no session")
        }.start(scope)

        changes.announce()
        changes.announce()

        assertEquals(2, attempts)
    }

    @Test
    fun aStoppedObserverReloadsNothing() {
        var reloads = 0
        val reloading = PlaybackSettingsReloads(changes) { reloads++ }
        reloading.start(scope)

        reloading.stop()
        changes.announce()

        assertEquals(0, reloads)
    }

    @Test
    fun aWriteAnnouncedWithNoActivityBoundReloadsTheLiveServiceOnce() {
        val service = buildService().get()
        val readsAtCreation = service.settingReads

        changes.announce()
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(readsAtCreation + 1, service.settingReads)
    }

    @Test
    fun theReloadTellsTheScreenToReadTheSettingsAgain() {
        val service = buildService().get()
        shadowOf(Looper.getMainLooper()).idle()
        val before = service.settingsRevisions.value

        changes.announce()
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(before + 1, service.settingsRevisions.value)
    }

    @Test
    fun aWriteAnnouncedBeforeTheServiceExistedIsNotReloadedAtStartup() {
        changes.announce()

        val service = buildService().get()
        shadowOf(Looper.getMainLooper()).idle()
        val revisionAtCreation = service.settingsRevisions.value
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals("only the read at creation", 1, service.settingReads)
        assertEquals(revisionAtCreation, service.settingsRevisions.value)
    }

    @Test
    fun aDestroyedServiceIsNotReloaded() {
        val controller = buildService()
        val service = controller.get()
        services.remove(controller)
        controller.destroy()
        val readsAtDestroy = service.settingReads

        changes.announce()
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(readsAtDestroy, service.settingReads)
    }

    private fun buildService(): ServiceController<CountingPlaybackService> =
        Robolectric.buildService(CountingPlaybackService::class.java)
            .create()
            .also(services::add)
}

/** The real service minus the native session, counting how often it reads the settings. */
private class CountingPlaybackService : ReprisePlaybackService() {
    var settingReads = 0

    override fun openCoreSession(port: Media3PlaybackPort): AndroidPlaybackSession? = null

    override fun readVolumeKeySkipGestureEnabled(): Boolean {
        settingReads++
        return true
    }
}
