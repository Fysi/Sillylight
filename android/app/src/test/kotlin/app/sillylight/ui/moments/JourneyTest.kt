package app.sillylight.ui.moments

import android.os.Bundle
import android.os.Parcel
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry.getInstrumentation
import app.sillylight.MainActivity
import app.sillylight.app
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Window
import app.sillylight.ui.PHONE
import app.sillylight.ui.fixture
import kotlin.time.Instant
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** From the list to a moment of their own and back, in the real app. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [31, 37], qualifiers = PHONE)
class JourneyTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private fun sees(text: String) =
        compose.waitUntil(60_000) { compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty() }

    private fun back() {
        compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    /** What Android writes to disk for the app, which is nobody's place for what somebody calls their moment. */
    private fun turnThePhone(screen: String) {
        val saved = Bundle()
        compose.runOnUiThread { getInstrumentation().callActivityOnSaveInstanceState(compose.activity, saved) }
        val parcel = Parcel.obtain()
        parcel.writeBundle(saved)
        val written = parcel.marshall().toString(Charsets.ISO_8859_1).also { parcel.recycle() }
        assertTrue(screen in written)
        assertFalse("80th" in written || "Royal Observatory" in written)
        compose.activityRule.scenario.recreate()
        sees("Gran's 80th")
    }

    @Test fun `from a new patch to the next notable day, with its date and name filled in`() {
        compose.onNode(hasText("Patch") and isSelectable()).performClick()
        sees("Try it on the Royal Observatory")
        compose.onNodeWithText("Try it on the Royal Observatory").performScrollTo().performClick()
        sees("This is the spot")
        compose.onNodeWithText("This is the spot").performScrollTo().performClick()
        sees("Watch the forecast for New Year's Day")
        compose.onNodeWithText("Watch the forecast for New Year's Day").performScrollTo().performClick()
        sees("Fri 1 Jan")
        compose.onNode(hasSetTextAction()).assertTextContains("New Year's Day")
        compose.onNode(hasText("Moments") and isSelectable()).assertIsSelected()
        back()
        sees("Another day")
    }

    @Test fun `a day of their own, watched, looked at and dropped again`() {
        // The server answers a new moment with the hours that were asked for.
        val own = fixture(Moments.serializer(), "moments").moments[0]
            .copy(window = Window(Instant.parse("2026-12-26T10:00:00Z"), Instant.parse("2026-12-26T18:00:00Z")))
        app.fixtures.instead["GET /v1/moments"] = ApiJson.encodeToString(Moments.serializer(), Moments(listOf(own)))

        compose.onNode(hasText("Moments") and isSelectable()).performClick()
        sees("Another day")
        compose.onNodeWithText("Another day").performScrollTo().performClick()
        sees("Sat 26 Dec")
        compose.onNode(hasSetTextAction()).performTextInput("Gran's 80th")
        turnThePhone("NewMomentKey")

        compose.onNodeWithText("Watch it").performScrollTo().performClick()
        sees("13 of 18")
        turnThePhone("MomentKey")

        back()
        sees("Another day")
        compose.onNodeWithText("Gran's 80th").performScrollTo().performClick()
        sees("Stop watching")
        app.fixtures.instead["GET /v1/moments"] = """{"moments": []}"""
        compose.onNodeWithText("Stop watching").performScrollTo().performClick()
        compose.onAllNodes(hasText("Stop watching"))[1].performClick()
        sees("Pick a day that matters.")
        compose.onNodeWithText("Gran's 80th").assertDoesNotExist()
        compose.onNodeWithContentDescription("Settings").assertExists()
    }
}
