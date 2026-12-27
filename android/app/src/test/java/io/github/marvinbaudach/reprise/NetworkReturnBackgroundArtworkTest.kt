package io.github.marvinbaudach.reprise

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.NetworkInfo
import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowNetwork
import org.robolectric.shadows.ShadowNetworkCapabilities
import org.robolectric.shadows.ShadowNetworkInfo
import uniffi.reprise_android_ffi.ScanSummary

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class NetworkReturnBackgroundArtworkTest {
    @Test
    fun net_7e_one_real_network_return_starts_one_background_pass_not_followups() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        shadow.clearAllNetworks()
        shadow.setActiveNetworkInfo(null)
        val scheduler = RealReturnScheduler()
        val surface = MobileSurfaceViewModel()
        var starts = 0
        var visibleRetries = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = {},
        )
        val monitor = NetworkReturnMonitor(
            connectivity = manager,
            detector = NetworkReturnDetector(),
            onNetworkReturned = { visibleRetries += 1 },
            onRealNetworkReturned = surface::networkReturnedRestartArtwork,
            postToMain = { work -> work() },
            scheduler = scheduler,
        )

        monitor.start()
        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(80),
            validatedWifiCapabilities(),
        )
        scheduler.runAll()

        assertEquals(1, starts)
        assertEquals(4, visibleRetries)
        monitor.stop()
    }

    @Test
    fun net_7e_stopped_artwork_waits_for_a_scan_before_network_returns_can_restart_it() {
        val surface = MobileSurfaceViewModel()
        var starts = 0
        var cancels = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = { cancels += 1 },
        )

        surface.cancelArtistPhotoBackfill()
        surface.networkReturnedRestartArtwork()

        assertEquals(1, cancels)
        assertEquals(0, starts)

        surface.scanCompletedRestartArtwork(ScanSummary(added = 1u, updated = 0u, errors = 0u))
        surface.networkReturnedRestartArtwork()

        assertEquals(1, starts)
    }

    @Test
    fun net_7e_a_scan_with_no_changes_keeps_a_user_stop() {
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, {})
        surface.cancelArtistPhotoBackfill()

        surface.scanCompletedRestartArtwork(ScanSummary(added = 0u, updated = 0u, errors = 0u))
        surface.networkReturnedRestartArtwork()

        assertEquals(0, starts)
    }

    @Test
    fun net_7e_scans_that_add_or_update_tracks_restart_a_stopped_pass() {
        listOf(
            ScanSummary(added = 1u, updated = 0u, errors = 0u),
            ScanSummary(added = 0u, updated = 1u, errors = 0u),
        ).forEach { summary ->
            val surface = MobileSurfaceViewModel()
            var starts = 0
            surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, {})
            surface.cancelArtistPhotoBackfill()

            surface.scanCompletedRestartArtwork(summary)
            surface.networkReturnedRestartArtwork()

            assertEquals(1, starts)
        }
    }

    @Test
    fun net_4f_the_artwork_switch_stops_the_pass_and_starts_it_again_at_once() {
        val context = onlineNetworkContext()
        val surface = MobileSurfaceViewModel()
        var starts = 0
        var cancels = 0
        var visibleSurfacesAsked = 0
        surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, { cancels += 1 })
        surface.startNetworkReturnMonitor(context) { visibleSurfacesAsked += 1 }

        surface.artworkDownloadsChanged(false)
        surface.startArtistPhotoBackfillUnlessStopped()
        assertEquals(1, cancels)
        assertEquals(0, starts)
        assertEquals(0, visibleSurfacesAsked)

        surface.artworkDownloadsChanged(true)

        assertEquals(1, starts)
        assertEquals(1, visibleSurfacesAsked)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_a_cold_start_while_offline_waits_for_one_real_network_return() {
        val context = offlineNetworkContext()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, {})

        surface.startArtistPhotoBackfillUnlessStopped()
        surface.startNetworkReturnMonitor(context) {}
        assertEquals(0, starts)

        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(180),
            validatedWifiCapabilities(),
        )
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(1, starts)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_a_scan_that_added_tracks_starts_artwork_at_once_while_online() {
        val context = onlineNetworkContext()
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, {})
        surface.startNetworkReturnMonitor(context) {}
        assertEquals(0, starts)

        surface.scanCompletedRestartArtwork(ScanSummary(added = 0u, updated = 0u, errors = 0u))
        assertEquals(0, starts)

        surface.scanCompletedRestartArtwork(ScanSummary(added = 1u, updated = 0u, errors = 0u))

        assertEquals(1, starts)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_a_scan_that_added_tracks_waits_for_the_network_while_offline() {
        val context = offlineNetworkContext()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(::idleArtworkProgress, { starts += 1 }, {})
        surface.startNetworkReturnMonitor(context) {}

        surface.scanCompletedRestartArtwork(ScanSummary(added = 1u, updated = 0u, errors = 0u))
        assertEquals(0, starts)

        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(181),
            validatedWifiCapabilities(),
        )
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(1, starts)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_activity_recreation_does_not_restart_a_stopped_artwork_pass() {
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = {},
        )

        surface.cancelArtistPhotoBackfill()
        surface.startArtistPhotoBackfillUnlessStopped()
        surface.startArtistPhotoBackfillUnlessStopped()

        assertEquals(0, starts)
    }

    @Test
    fun net_7e_a_pending_real_return_replays_one_artwork_start_after_monitor_restart() {
        val context = offlineNetworkContext()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = {},
        )

        surface.startNetworkReturnMonitor(context) {}
        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(81),
            validatedWifiCapabilities(),
        )
        surface.stopNetworkReturnMonitor()
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals(0, starts)

        surface.startNetworkReturnMonitor(context) {}
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(1, starts)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_configuration_change_monitor_restart_does_not_duplicate_artwork_start() {
        val context = offlineNetworkContext()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = {},
        )

        surface.startNetworkReturnMonitor(context) {}
        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(82),
            validatedWifiCapabilities(),
        )
        surface.stopNetworkReturnMonitor(configurationChange = true)
        surface.startNetworkReturnMonitor(context) {}
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(1, starts)
        surface.stopNetworkReturnMonitor()
    }

    @Test
    fun net_7e_a_stopped_download_ignores_the_view_model_network_return_path() {
        val context = offlineNetworkContext()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val shadow = shadowOf(manager)
        val surface = MobileSurfaceViewModel()
        var starts = 0
        surface.bindArtistPhotoBackfill(
            snapshot = ::idleArtworkProgress,
            start = { starts += 1 },
            cancel = {},
        )

        surface.cancelArtistPhotoBackfill()
        surface.startNetworkReturnMonitor(context) {}
        shadow.networkCallbacks.single().onCapabilitiesChanged(
            ShadowNetwork.newInstance(83),
            validatedWifiCapabilities(),
        )
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(0, starts)
        surface.stopNetworkReturnMonitor()
    }
}

private fun offlineNetworkContext(): Context =
    ApplicationProvider.getApplicationContext<Context>().also { context ->
        shadowOf(context.getSystemService(ConnectivityManager::class.java)).apply {
            clearAllNetworks()
            setActiveNetworkInfo(null)
        }
    }

private fun onlineNetworkContext(): Context =
    offlineNetworkContext().also { context ->
        val network = ShadowNetwork.newInstance(190)
        shadowOf(context.getSystemService(ConnectivityManager::class.java)).apply {
            addNetwork(
                network,
                ShadowNetworkInfo.newInstance(
                    NetworkInfo.DetailedState.CONNECTED,
                    ConnectivityManager.TYPE_WIFI,
                    0,
                    true,
                    NetworkInfo.State.CONNECTED,
                ),
            )
            setNetworkCapabilities(network, validatedWifiCapabilities())
        }
    }

private fun idleArtworkProgress() = ArtistPhotoProgress(
    runId = 0,
    phase = ArtistPhotoProgressPhase.COMPLETE,
    done = 0,
    failed = 0,
    total = 0,
)

private fun validatedWifiCapabilities(): NetworkCapabilities =
    ShadowNetworkCapabilities.newInstance().also { capabilities ->
        shadowOf(capabilities).apply {
            addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            addCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        }
    }

private class RealReturnScheduler : NetworkReturnScheduler {
    private val pending = ArrayDeque<Runnable>()

    override fun postDelayed(work: Runnable, delayMs: Long) {
        pending += work
    }

    override fun cancel(work: Runnable) {
        pending.remove(work)
    }

    fun runAll() {
        while (pending.isNotEmpty()) pending.removeFirst().run()
    }
}
