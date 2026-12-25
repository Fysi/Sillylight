package app.sillylight.ui.shell

import android.os.Bundle
import android.os.Parcel
import android.view.View
import androidx.activity.BackEventCompat
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.platform.app.InstrumentationRegistry.getInstrumentation
import app.sillylight.AppContainer
import app.sillylight.MainActivity
import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.Pin
import app.sillylight.core.store.Garden
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.SMALL_PHONE_ON_ITS_SIDE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.photograph
import java.nio.ByteBuffer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Starts the real app with the real activity, and only the network invented. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [31, 36], qualifiers = PHONE)
class ShellTest {
    /** `FirstRunTest` is about somebody who has not. */
    @get:Rule(order = 0) val hasChosenAPlace = object : ExternalResource() {
        override fun before() {
            runBlocking { app.container.whereabouts.update { it.copy(place = AppContainer.GREENWICH, welcomed = true) } }
        }
    }
    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    private val dispatcher get() = compose.activity.onBackPressedDispatcher
    private val headline = "Dry for the new bike, wet for the washing up."
    private val plainHeadline = "Dry until about 5pm, then rain."

    private fun sees(text: String) {
        compose.waitUntil(10_000) { compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(hasText(text, substring = true))[0].assertIsDisplayed()
    }

    private fun tab(name: String) = compose.onNode(hasText(name) and isSelectable())
    private fun openSettings() {
        compose.onNodeWithContentDescription("Settings").performClick()
        sees("Plain wording")
    }

    private fun back() {
        compose.runOnUiThread { dispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    /** Android 17 only here: Robolectric paints every animated frame there, over a second each. */
    @Test @Config(sdk = [31, 36, 37])
    fun `the app starts, loads and draws behind the system bars`() {
        sees(headline)
        val content = compose.activity.findViewById<View>(android.R.id.content)
        val window = compose.activity.window.decorView
        assertTrue(content.height == window.height && content.width == window.width)
        assertEquals("one question each", app.fixtures.asked.size, app.fixtures.asked.toSet().size)
    }

    @Test @Config(sdk = [36]) fun `four tabs, each with its own screen`() {
        sees(headline)
        compose.photograph("shell-phone")
        for ((name, text) in listOf("Patch" to "Find your garden", "Moments" to "Suggestions", "Receipts" to "The last fortnight here", "Now" to headline)) {
            tab(name).performClick()
            tab(name).assertIsSelected()
            sees(text)
            compose.assertUsable()
            val window = compose.activity.window
            val darkIcons = WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars
            assertEquals("the clock and the battery can be read on $name", name != "Now", darkIcons)
        }
    }

    @Test @Config(sdk = [36], qualifiers = TABLET) fun `a wide screen has a rail`() {
        sees(headline)
        compose.photograph("shell-wide")
        compose.assertUsable()
        tab("Receipts").performClick()
        sees("The last fortnight here")
        compose.photograph("shell-wide-receipts")
    }

    @Test @Config(sdk = [36], qualifiers = SMALL_PHONE, fontScale = 2f)
    fun `the names of the tabs stay whole at double text`() {
        sees(headline)
        compose.photograph("shell-small-text-2x")
        compose.assertUsable()
        openSettings()
        compose.onNodeWithText("Sources and licences").performScrollTo().performClick()
        sees("Where the numbers now")
        compose.assertUsable()
    }

    @Test @Config(sdk = [36], qualifiers = SMALL_PHONE_ON_ITS_SIDE, fontScale = 2f)
    fun `every tab is in reach at double text on its side`() {
        sees(headline)
        compose.photograph("shell-side-text-2x")
        compose.assertUsable()
        for (name in listOf("Patch", "Moments", "Receipts", "Now")) tab(name).performClick().assertIsSelected()
    }

    /** What Android says when the keyboard or a bar covers part of the window. */
    private fun cover(what: Int, by: Insets) {
        val insets = WindowInsetsCompat.Builder().setInsets(what, by).setVisible(what, true).build()
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(compose.activity.window.decorView, insets) }
        compose.waitForIdle()
    }

    private fun list() = compose.onNode(hasScrollAction()).fetchSemanticsNode().boundsInRoot

    /** The box for a postcode needs this. */
    @Test fun `a list ends where the keyboard begins`() {
        sees(headline)
        tab("Receipts").performClick()
        sees("The last fortnight here")
        cover(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, 900))
        assertEquals(compose.activity.window.decorView.height - 900f, list().bottom, 1f)
    }

    /** The clock and the battery are white there, and the sheet can be as well. */
    @Test fun `the sheet on Now stops below the clock`() {
        sees(headline)
        cover(WindowInsetsCompat.Type.statusBars(), Insets.of(0, 90, 0, 0))
        val place = compose.onNodeWithText("Royal Observatory, Greenwich").fetchSemanticsNode().boundsInRoot
        assertTrue("$place", place.top >= 90f)
        assertEquals(90f, list().top, 1f)
    }

    @Test fun `a tab keeps its place while you look at another`() {
        sees(headline)
        tab("Receipts").performClick()
        val top = "The last fortnight here"
        val low = "Everywhere we forecast"
        sees(top)
        compose.onNodeWithText(low).performScrollTo()
        fun places() = listOf(top, low).map { compose.onNodeWithText(it).fetchSemanticsNode().positionInRoot }
        val before = places()
        assertTrue("$before is not scrolled", before[0].y < 0)
        tab("Now").performClick()
        sees(headline)
        compose.onNodeWithText(low).assertDoesNotExist()
        tab("Receipts").performClick()
        sees(low)
        assertEquals(before, places())
    }

    @Test fun `back leads from a tab to Now, and from there out`() {
        sees(headline)
        tab("Receipts").performClick()
        sees("The last fortnight here")
        back()
        tab("Now").assertIsSelected()
        sees(headline)
        assertFalse(compose.activity.isFinishing)
        back()
        assertTrue(compose.activity.isFinishing)
    }

    @Test fun `a cancelled back gesture previews the screen below and stays put`() {
        sees(headline)
        openSettings()
        compose.runOnUiThread {
            dispatcher.dispatchOnBackStarted(BackEventCompat(0f, 900f, 0f, BackEventCompat.EDGE_LEFT))
            dispatcher.dispatchOnBackProgressed(BackEventCompat(300f, 900f, 0.6f, BackEventCompat.EDGE_LEFT))
        }
        compose.waitForIdle()
        compose.onNodeWithText(headline).assertExists()
        compose.onNodeWithText("Plain wording").assertExists()
        compose.photograph("predictive-back")
        compose.runOnUiThread { dispatcher.dispatchOnBackCancelled() }
        compose.waitForIdle()
        compose.onNodeWithText("Plain wording").assertIsDisplayed()
        back()
        sees(headline)
        compose.onNodeWithText("Plain wording").assertDoesNotExist()
    }

    @Test fun `plain wording takes effect behind the settings`() {
        sees(headline)
        openSettings()
        compose.onNodeWithText("Plain wording").performClick()
        back()
        sees(plainHeadline)
        compose.onNodeWithText(headline).assertDoesNotExist()
    }

    @Test fun `the app comes back where it was, and the pin is not in what Android saves for it`() {
        runBlocking { app.container.whereabouts.update { it.copy(garden = Garden(Pin(51.4779, -0.0015))) } }
        sees(headline)
        tab("Patch").performClick()
        sees("Scan: ")
        openSettings()
        val saved = Bundle()
        compose.runOnUiThread { getInstrumentation().callActivityOnSaveInstanceState(compose.activity, saved) }
        assertTrue(saved.contains("SettingsKey"))
        assertTrue("numbers are found too", Bundle().apply { putDouble("lat", 51.4779) }.contains(51.4779))
        for (secret in listOf("51.477", "0.0015", 51.4779, -0.0015)) assertFalse("$secret", saved.contains(secret))
        compose.activityRule.scenario.recreate()
        sees("Plain wording")
        back()
        tab("Patch").assertIsSelected()
    }

    /** Whether a text or a double is anywhere in the bundle as Robolectric writes it, at any depth. */
    private fun Bundle.contains(wanted: Any): Boolean {
        val parcel = Parcel.obtain()
        parcel.writeBundle(this)
        val all = parcel.marshall().toString(Charsets.ISO_8859_1)
        parcel.recycle()
        val bytes = if (wanted is Double) ByteBuffer.allocate(Double.SIZE_BYTES).putDouble(wanted).array() else "$wanted".encodeToByteArray()
        return bytes.toString(Charsets.ISO_8859_1) in all
    }
}
