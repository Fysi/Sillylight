package app.sillylight.ui.now

import android.graphics.Color
import android.os.Bundle
import android.os.Parcel
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextInput
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.platform.app.InstrumentationRegistry.getInstrumentation
import app.sillylight.MainActivity
import app.sillylight.app
import app.sillylight.container
import app.sillylight.ui.PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.photograph
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The first minute with the real app, and only the network invented. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class FirstRunTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private fun sees(text: String) {
        compose.waitUntil(10_000) { compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(hasText(text, substring = true))[0].performScrollTo().assertIsDisplayed()
    }

    @Test fun `from the sky over Greenwich to a garden of one's own`() {
        compose.onNodeWithText("The sky over Greenwich, right now. Where is yours?").assertIsDisplayed()
        assertNull("no permission is asked for", shadowOf(compose.activity).nextStartedActivityForResult)
        assertFalse("GET /v1/receipts" in app.fixtures.asked)
        compose.onNodeWithText("Postcode, town or village").performClick()
        compose.onNode(hasSetTextAction()).performTextInput("SE10 8XJ")
        compose.waitUntil(10_000) { compose.onAllNodes(hasText("Town or village")).fetchSemanticsNodes().isNotEmpty() }
        compose.photograph("first-run-search")
        compose.onNodeWithText("Greenwich, London").performClick()
        sees("Dry for the new bike, wet for the washing up.")
        sees("The last fortnight here")
        // On the first screen, or somebody who has just arrived does not know that there is more.
        compose.onNode(hasScrollAction()).performScrollToIndex(0)
        compose.onNodeWithText("Find your garden").assertIsDisplayed().performClick()
        compose.onNode(hasText("Patch") and isSelectable()).assertIsSelected()
        compose.onNode(hasText("Now") and isSelectable()).performClick()
        sees("A second opinion")
        compose.onNodeWithText("The last fortnight here").assertDoesNotExist()
        assertEquals("Greenwich, London", app.container.whereabouts.value.value.place?.name)
    }

    /** It is often a home. */
    @Test fun `a postcode is not in what Android saves for the screen`() {
        compose.onNodeWithText("Postcode, town or village").performClick()
        compose.onNode(hasSetTextAction()).performTextInput("SE10 8XJ")
        compose.waitForIdle()
        val saved = Bundle()
        compose.runOnUiThread { getInstrumentation().callActivityOnSaveInstanceState(compose.activity, saved) }
        val parcel = Parcel.obtain()
        parcel.writeBundle(saved)
        val all = parcel.marshall()
        parcel.recycle()
        for (text in listOf(Charsets.ISO_8859_1, Charsets.UTF_16LE, Charsets.UTF_16BE).map(all::toString)) assertFalse("SE10" in text)
    }

    /** The clock lies on the shell's rail there, and Now makes it white. */
    @Test @Config(qualifiers = TABLET) fun `the clock can be read on a wide screen`() {
        compose.waitUntil(10_000) { compose.onAllNodes(isRibbon).fetchSemanticsNodes().isNotEmpty() }
        val bars = WindowInsetsCompat.Type.statusBars()
        val insets = WindowInsetsCompat.Builder().setInsets(bars, Insets.of(0, 32, 0, 0)).setVisible(bars, true).build()
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(compose.activity.window.decorView, insets) }
        compose.waitForIdle()
        compose.photograph("first-run-wide")
        val picture = compose.onRoot().captureToImage().asAndroidBitmap()
        for (x in listOf(10, 60, 400, 700, 990)) {
            val colour = picture.getPixel(x, 16)
            assertTrue("$x: ${Integer.toHexString(colour)}", ColorUtils.calculateContrast(Color.WHITE, colour or (0xFF shl 24)) >= 3)
        }
    }
}
