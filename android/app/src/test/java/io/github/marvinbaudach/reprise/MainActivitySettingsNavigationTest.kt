package io.github.marvinbaudach.reprise

import android.app.Application
import android.os.Looper
import androidx.activity.OnBackPressedCallback
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.click
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelProvider
import io.github.marvinbaudach.reprise.settings.SETTINGS_PAGE_SLIDE_MS
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import kotlin.math.roundToInt

/**
 * Settings navigation claims run through the same path as a device:
 * [MainActivity.onCreate], the production [BrowseScreen] overlay, and the
 * activity-owned [MobileSurfaceViewModel]. Directly mounting the settings
 * composable would not cover that lifecycle wiring.
 */
@RunWith(RobolectricTestRunner::class)
@Config(
    sdk = [36],
    qualifiers = "w412dp-h916dp-port",
    application = ConfigurationTestApplication::class,
)
class MainActivitySettingsNavigationTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val application: ConfigurationTestApplication
        get() = RuntimeEnvironment.getApplication() as ConfigurationTestApplication

    @After
    fun releaseTheService() {
        application.releaseService()
    }

    @Test
    fun overviewListsExactlyTheFourSectionsThatExist() {
        openSettings()

        val rows = compose.onAllNodesWithTag("settings-overview-row")
        rows.assertCountEquals(4)
        repeat(4) { index -> rows[index].assertHeightIsEqualTo(72.dp) }
        compose.onNodeWithText("Library & scan folder").assertIsDisplayed()
        compose.onNodeWithText("450 titles · 1 folder").assertIsDisplayed()
        compose.onNodeWithText("Audio").assertIsDisplayed()
        compose.onNodeWithText("Gapless, Equalizer").assertIsDisplayed()
        compose.onNodeWithText("Appearance").assertIsDisplayed()
        compose.onNodeWithText("Nocturne").assertIsDisplayed()
        compose.onNodeWithText("Online sources").assertDoesNotExist()
        compose.onNodeWithText("About Reprise").assertIsDisplayed()
        compose.onNodeWithText(BuildConfig.VERSION_NAME).assertIsDisplayed()
        compose.onNodeWithText("Sync & devices").assertDoesNotExist()
    }

    @Test
    fun pageBackReturnsToOverviewAndOnlyOverviewBackClosesTheOverlay() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(0)
        compose.onNodeWithText("Gapless playback").assertIsDisplayed()

        compose.activity.onBackPressedDispatcher.onBackPressed()
        compose.waitForIdle()

        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        assertTrue(surfaceState().settingsVisible)

        compose.activity.onBackPressedDispatcher.onBackPressed()
        compose.waitForIdle()

        assertFalse(surfaceState().settingsVisible)
        compose.onNodeWithContentDescription("Library actions").assertIsDisplayed()
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(0)
    }

    @Test
    fun aBackPressDuringTheClosingSlideReachesWhatIsUnderneath() {
        var forwardedBackPresses = 0
        compose.runOnUiThread {
            compose.activity.onBackPressedDispatcher.addCallback(
                object : OnBackPressedCallback(true) {
                    override fun handleOnBackPressed() {
                        forwardedBackPresses++
                    }
                },
            )
        }
        openSettings()
        compose.waitForIdle()

        compose.mainClock.autoAdvance = false
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
        compose.mainClock.advanceTimeByFrame()
        assertFalse(surfaceState().settingsVisible)
        compose.onAllNodesWithTag("settings-overlay").assertCountEquals(1)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }

        assertEquals(1, forwardedBackPresses)
    }

    @Test
    fun audioPageSurvivesActivityScenarioRecreate() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.activityRule.scenario.recreate()
        shadowOf(Looper.getMainLooper()).idle()
        application.service.republish()
        shadowOf(Looper.getMainLooper()).idle()
        compose.waitForIdle()

        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(0)
    }

    /**
     * The overview stays on screen, and tappable, in the strip the arriving
     * page has not covered yet. A second tap there used to push the same page
     * again, so that one press of back landed on a page instead of the overview.
     */
    @Test
    fun aSecondTapDuringTheSlideInDoesNotPushThePageAgain() {
        openSettings()
        compose.waitForIdle()

        compose.mainClock.autoAdvance = false
        tapOverviewRow(AUDIO_ROW)
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(TAP_DELAY_MS)
        compose.onNodeWithTag("settings-page-audio").assertExists()
        tapOverviewRow(AUDIO_ROW)
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        assertTrue(surfaceState().settingsVisible)
    }

    /**
     * Tapping a different row while the first page is still arriving is
     * ignored: one tap opens one page, so back always comes out at the overview.
     */
    @Test
    fun aTapOnAnotherRowDuringTheSlideInIsIgnored() {
        openSettings()
        compose.waitForIdle()

        compose.mainClock.autoAdvance = false
        tapOverviewRow(AUDIO_ROW)
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(TAP_DELAY_MS)
        tapOverviewRow(APPEARANCE_ROW)
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()
        compose.onAllNodesWithContentDescription("Back to Settings").assertCountEquals(1)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        compose.onAllNodesWithContentDescription("Back to Settings").assertCountEquals(0)
        assertTrue(surfaceState().settingsVisible)
    }

    /**
     * A second system back while the page is still sliding out is one press too
     * many for the page and not a request to leave the settings: the route is
     * already the overview, but the overview is not yet what the user sees. It
     * is swallowed, and the first press after the slide has ended closes.
     */
    @Test
    fun aSecondSystemBackDuringThePageSlideOutDoesNotCloseTheSettings() {
        var forwardedBackPresses = 0
        compose.runOnUiThread {
            compose.activity.onBackPressedDispatcher.addCallback(
                object : OnBackPressedCallback(true) {
                    override fun handleOnBackPressed() {
                        forwardedBackPresses++
                    }
                },
            )
        }
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.mainClock.autoAdvance = false
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(TAP_DELAY_MS)
        compose.onNodeWithTag("settings-page-audio").assertExists()
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        assertTrue("the second press must not close the settings", surfaceState().settingsVisible)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        assertEquals("and it is not passed on underneath either", 0, forwardedBackPresses)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        assertFalse("a press once the slide has ended closes", surfaceState().settingsVisible)
        assertEquals(0, forwardedBackPresses)
    }

    /** Back from a page, a full settle, then back again: the second press closes. */
    @Test
    fun backFromAPageThenBackOnTheSettledOverviewClosesTheSettings() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.mainClock.autoAdvance = false
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        assertTrue(surfaceState().settingsVisible)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        assertFalse(surfaceState().settingsVisible)
    }

    /**
     * Leaving a page, tapping another row while the first page is still sliding
     * out, backing out of that one and letting everything settle must leave the
     * overview closable by system back: an interrupted slide may not strand an
     * entry that keeps the overview from counting as settled.
     */
    @Test
    fun aTapDuringTheSlideOutThenBackStillLetsTheOverviewCloseTheSettings() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.mainClock.autoAdvance = false
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        // Far enough along that the leaving page has uncovered the tapped strip,
        // early enough that it is still on screen.
        compose.mainClock.advanceTimeBy(SLIDE_OUT_UNCOVERED_MS)
        compose.onNodeWithTag("settings-page-audio").assertExists()
        tapOverviewRow(APPEARANCE_ROW)
        compose.mainClock.advanceTimeByFrame()

        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(0)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        compose.onAllNodesWithContentDescription("Back to Settings").assertCountEquals(1)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithContentDescription("Back to Settings").assertCountEquals(0)
        assertTrue(surfaceState().settingsVisible)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        assertFalse("back on the settled overview must close", surfaceState().settingsVisible)
    }

    /** Two quick presses of the page's back arrow leave one level, not two. */
    @Test
    fun aSecondTapOnTheBackArrowDuringTheSlideOutDoesNotLeaveTheSettings() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()

        compose.mainClock.autoAdvance = false
        compose.onNodeWithContentDescription("Back to Settings").performClick()
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(TAP_DELAY_MS)
        compose.onNodeWithContentDescription("Back to Settings").performClick()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)

        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        assertTrue(surfaceState().settingsVisible)
    }

    /**
     * Going back from a page, frame by frame, inside the real overlay: the
     * overview is what is behind the leaving page, and the next time the
     * settings open they open on the overview, not on the page left behind.
     */
    @Test
    fun backFromAPageSlidesItOutOverTheOverviewAndReopeningStartsOnTheOverview() {
        openSettings()
        compose.onNodeWithContentDescription("Open Audio").performClick()
        compose.onNodeWithTag("settings-page-audio").assertIsDisplayed()
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(0)

        compose.mainClock.autoAdvance = false
        compose.onNodeWithContentDescription("Back to Settings").performClick()
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(SETTINGS_PAGE_SLIDE_MS / 2L)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onNodeWithTag("settings-page-audio").assertExists()
        assertTrue("the page is leaving to the right", audioPageLeftPx() > 0)

        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        assertTrue(surfaceState().settingsVisible)

        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        assertFalse(surfaceState().settingsVisible)
        compose.onAllNodesWithTag("settings-overlay").assertCountEquals(0)

        // The menu is not what is under test: open it at full speed, and
        // freeze the clock only for the first frames of the overlay itself.
        compose.mainClock.autoAdvance = true
        compose.onNodeWithContentDescription("Library actions").performClick()
        compose.waitForIdle()
        compose.mainClock.autoAdvance = false
        compose.onNodeWithText("Settings").performClick()
        repeat(REOPEN_FRAMES) {
            compose.mainClock.advanceTimeByFrame()
            compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
            compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        }
        compose.mainClock.advanceTimeBy(2L * SETTINGS_PAGE_SLIDE_MS)
        compose.onAllNodesWithTag("settings-overview-row").assertCountEquals(4)
        compose.onAllNodesWithTag("settings-page-audio").assertCountEquals(0)
    }

    private fun audioPageLeftPx(): Int = with(compose.density) {
        compose.onNodeWithTag("settings-page-audio").getUnclippedBoundsInRoot().left.toPx().roundToInt()
    }

    /**
     * Taps in the row's left part: while a page slides in from the right, that
     * is the strip of the overview it has not covered yet.
     */
    private fun tapOverviewRow(index: Int) {
        compose.onAllNodesWithTag("settings-overview-row")[index].performTouchInput {
            click(Offset(width * EXPOSED_STRIP_FRACTION, height / 2f))
        }
    }

    private fun openSettings() {
        compose.onNodeWithContentDescription("Library actions").performClick()
        compose.onNodeWithText("Settings").performClick()
    }

    private fun surfaceState(): MobileSurfaceViewModel =
        ViewModelProvider(compose.activity)[MobileSurfaceViewModel::class.java]

    private companion object {
        const val AUDIO_ROW = 1
        const val APPEARANCE_ROW = 2
        const val TAP_DELAY_MS = 50L
        const val SLIDE_OUT_UNCOVERED_MS = 200L
        const val EXPOSED_STRIP_FRACTION = 0.3f
        const val REOPEN_FRAMES = 12
    }
}
