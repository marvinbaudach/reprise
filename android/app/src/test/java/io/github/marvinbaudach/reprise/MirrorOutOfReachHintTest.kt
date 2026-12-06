package io.github.marvinbaudach.reprise

import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import io.github.marvinbaudach.reprise.ui.theme.RepriseTheme
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private const val STORAGE_TREE = "content://com.android.externalstorage.documents/tree"
private const val MUSIC_TREE = "$STORAGE_TREE/primary%3AMusic"
private const val OWN_FOLDER_TREE = "$STORAGE_TREE/primary%3AMusic%2FOwn"
private const val MIRROR_TREE = "$STORAGE_TREE/primary%3AMusic%2FReprise"
private const val VOLUME_TREE = "$STORAGE_TREE/primary%3A"
private const val SD_CARD_TREE = "$STORAGE_TREE/1234-ABCD%3AMusic"

/** MTP-73: a mirror the granted tree cannot reach is pointed out, and the picker opens there. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class MirrorOutOfReachHintTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun mtp_73_a_mirror_outside_the_granted_folder_is_out_of_reach() {
        assertTrue(mirrorOutOfReach(OWN_FOLDER_TREE) { true })
        assertTrue(mirrorOutOfReach(SD_CARD_TREE) { true })
    }

    @Test
    fun mtp_73_a_granted_folder_that_holds_or_is_the_mirror_reaches_it() {
        assertFalse(mirrorOutOfReach(MUSIC_TREE) { true })
        assertFalse(mirrorOutOfReach(MIRROR_TREE) { true })
        assertFalse(mirrorOutOfReach(VOLUME_TREE) { true })
    }

    @Test
    fun mtp_73_no_mirror_on_the_device_means_nothing_to_point_out() {
        assertFalse(mirrorOutOfReach(OWN_FOLDER_TREE) { false })
        assertFalse(mirrorOutOfReach(OWN_FOLDER_TREE) { error("storage is unavailable") })
        assertFalse(mirrorOutOfReach(null) { true })
    }

    @Test
    fun mtp_73_a_folder_that_only_starts_like_the_mirror_does_not_hold_it() {
        assertFalse(treeContains("primary:Music/Rep", REPRISE_MUSIC_DOCUMENT))
        assertTrue(treeContains("primary:Music", REPRISE_MUSIC_DOCUMENT))
        assertTrue(treeContains("primary:", REPRISE_MUSIC_DOCUMENT))
    }

    @Test
    fun mtp_73_the_hint_shows_while_the_mirror_is_out_of_reach_and_its_action_chooses_a_folder() {
        val chosen = AtomicInteger()
        compose.setContent {
            RepriseTheme {
                MirrorOutOfReachHint(
                    folderUri = OWN_FOLDER_TREE,
                    chooseFolder = { chosen.incrementAndGet() },
                    repriseFolderExists = { true },
                )
            }
        }
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTagCount(MIRROR_OUT_OF_REACH_HINT_TAG) > 0
        }

        compose.onNodeWithTag(MIRROR_OUT_OF_REACH_HINT_TAG).assertIsDisplayed()
        compose.onNodeWithText("Choose Music/Reprise").performClick()

        assertEquals(1, chosen.get())
    }

    @Test
    fun mtp_73_the_hint_goes_when_the_granted_folder_changes_to_one_that_holds_the_mirror() {
        val folder = mutableStateOf<String?>(OWN_FOLDER_TREE)
        compose.setContent {
            RepriseTheme {
                MirrorOutOfReachHint(
                    folderUri = folder.value,
                    chooseFolder = {},
                    repriseFolderExists = { true },
                )
            }
        }
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTagCount(MIRROR_OUT_OF_REACH_HINT_TAG) > 0
        }

        compose.runOnIdle { folder.value = MUSIC_TREE }
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTagCount(MIRROR_OUT_OF_REACH_HINT_TAG) == 0
        }

        compose.onNodeWithTag(MIRROR_OUT_OF_REACH_HINT_TAG).assertDoesNotExist()
    }

    @Test
    fun mtp_73_the_picker_opens_at_music_reprise_while_that_folder_exists() {
        assertEquals(
            "content://com.android.externalstorage.documents/tree/primary%3AMusic%2FReprise",
            folderPickerInitialUri { true }.toString(),
        )
    }
}

private fun SemanticsNodeInteractionsProvider.onAllNodesWithTagCount(tag: String): Int =
    onAllNodesWithTag(tag).fetchSemanticsNodes().size
