package io.github.marvinbaudach.reprise.settings

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import io.github.marvinbaudach.reprise.BuildConfig
import io.github.marvinbaudach.reprise.EqualizerCurvePoint
import io.github.marvinbaudach.reprise.MobileTheme
import io.github.marvinbaudach.reprise.MobileThemeSelection
import io.github.marvinbaudach.reprise.PlaybackSettingsScreen
import io.github.marvinbaudach.reprise.PlaybackSettingsUiState
import io.github.marvinbaudach.reprise.R
import uniffi.reprise_android_ffi.AndroidReplayGainMode

/** How long a settings page takes to slide in or out, in milliseconds. */
internal const val SETTINGS_PAGE_SLIDE_MS = 300

/**
 * The page behind moves a quarter as far as the page in front, so the two
 * read as one stack rather than two slides passing each other.
 */
private const val PAGE_BEHIND_PARALLAX = 4

/** A settings-only graph whose lifetime is exactly the overlay's lifetime. */
@Composable
internal fun SettingsNavigation(
    state: PlaybackSettingsUiState,
    titleCount: Long,
    albumCount: Long,
    artistCount: Long,
    folderName: String?,
    themeSelection: MobileThemeSelection,
    active: Boolean = true,
    close: () -> Unit,
    chooseFolder: () -> Unit,
    rescan: () -> Unit,
    setEqualizerEnabled: (Boolean) -> Unit,
    replaceEqualizerCurve: (List<EqualizerCurvePoint>) -> Unit,
    setGaplessEnabled: (Boolean) -> Unit,
    selectTheme: (MobileTheme) -> Unit,
    setVolumeKeySkipGestureEnabled: (Boolean) -> Unit = {},
    setArtworkDownloadsEnabled: (Boolean) -> Unit = {},
    setReplayGainMode: (AndroidReplayGainMode) -> Unit = {},
    draftResetKey: Int = 0,
) {
    val navController = rememberNavController()
    val entry by navController.currentBackStackEntryAsState()
    val route = entry?.destination?.route

    // The graph keeps both pages on screen while one slides over the other, and
    // `entry` is already the overview from the first frame of a page leaving.
    // Back on the overview closes the settings, so it may do that only once the
    // overview is all that is left to see: a second press while the page is
    // still sliding out is the user leaving the page twice, not leaving the
    // settings. That press is taken and does nothing, rather than reaching
    // whatever is underneath the settings.
    val visibleEntries by navController.visibleEntries.collectAsState()
    val onOverview = route == null || route == SettingsRoute.OVERVIEW.route
    val settled = visibleEntries.size <= 1
    BackHandler(enabled = active && onOverview && settled) { close() }
    BackHandler(enabled = active && onOverview && !settled) {}

    // Pages slide, they never fade. The graph's default is a crossfade, and
    // no page here paints a background of its own, so for most of a second
    // both pages showed through each other. Sliding keeps the front page
    // whole, and the opaque surface around each page keeps what is behind it
    // hidden until it has left. The graph itself draws the front page on top,
    // arriving and leaving alike, so the parallax needs no z-order of its own.
    // The system back gesture has a pair of transitions of its own, and the
    // graph's default for them fades and shrinks the page, so they are set
    // to the same slide: the finger only decides how far along it is.
    NavHost(
        navController = navController,
        startDestination = SettingsRoute.OVERVIEW.route,
        enterTransition = {
            slideInHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width -> width }
        },
        exitTransition = {
            slideOutHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width ->
                -width / PAGE_BEHIND_PARALLAX
            }
        },
        popEnterTransition = {
            slideInHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width ->
                -width / PAGE_BEHIND_PARALLAX
            }
        },
        popExitTransition = {
            slideOutHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width -> width }
        },
        predictivePopEnterTransition = {
            slideInHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width ->
                -width / PAGE_BEHIND_PARALLAX
            }
        },
        predictivePopExitTransition = {
            slideOutHorizontally(tween(SETTINGS_PAGE_SLIDE_MS)) { width -> width }
        },
    ) {
        page(SettingsRoute.OVERVIEW) { overview ->
            SettingsOverview(
                titleCount = titleCount,
                themeSelection = themeSelection,
                versionName = BuildConfig.VERSION_NAME,
                error = state.error,
                close = close,
                // The overview stays on screen, and tappable, while a page
                // slides in over it. Only a tap that arrives while the overview
                // is still the page in front opens anything: a second tap on
                // the same row, or on another one, would otherwise stack a
                // second page, and back would land on a page, not the overview.
                open = { destination ->
                    if (navController.currentBackStackEntry == overview) {
                        navController.navigate(destination.route)
                    }
                },
            )
        }
        page(SettingsRoute.LIBRARY) {
            LibrarySettingsPage(
                titleCount = titleCount,
                albumCount = albumCount,
                artistCount = artistCount,
                folderName = folderName,
                artworkDownloadsEnabled = state.artworkDownloadsEnabled,
                setArtworkDownloadsEnabled = setArtworkDownloadsEnabled,
                back = { navController.navigateUp() },
                // Both of these hand the library a new catalogue, and the
                // screen that reports on it replaces the one this overlay is
                // drawn inside — so the overlay would come down anyway, in the
                // middle of a scan, without anyone having decided it. Leaving
                // deliberately is the same movement with an author: the scan is
                // watched where scans are watched, and the count that raised
                // the suspicion is the first thing standing there afterwards.
                chooseFolder = {
                    close()
                    chooseFolder()
                },
                rescan = {
                    close()
                    rescan()
                },
            )
        }
        page(SettingsRoute.AUDIO) {
            PlaybackSettingsScreen(
                state = state,
                themeSelection = themeSelection,
                close = { navController.navigateUp() },
                setEqualizerEnabled = setEqualizerEnabled,
                replaceEqualizerCurve = replaceEqualizerCurve,
                setGaplessEnabled = setGaplessEnabled,
                selectTheme = selectTheme,
                setVolumeKeySkipGestureEnabled = setVolumeKeySkipGestureEnabled,
                setReplayGainMode = setReplayGainMode,
                draftResetKey = draftResetKey,
                pageTitle = stringResource(R.string.settings_audio_title),
                backContentDescription = stringResource(R.string.settings_back_to_settings),
            )
        }
        page(SettingsRoute.APPEARANCE) {
            AppearanceSettingsPage(
                themeSelection = themeSelection,
                selectTheme = selectTheme,
                back = { navController.navigateUp() },
            )
        }
        page(SettingsRoute.ABOUT) {
            AboutSettingsPage(back = { navController.navigateUp() })
        }
    }
}

/** A destination that covers whatever the graph draws it over. */
private fun NavGraphBuilder.page(
    route: SettingsRoute,
    content: @Composable (NavBackStackEntry) -> Unit,
) {
    composable(route.route) { entry ->
        Surface(
            modifier = Modifier.fillMaxSize(),
            color = MaterialTheme.colorScheme.background,
        ) {
            content(entry)
        }
    }
}
