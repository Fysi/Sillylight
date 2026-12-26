package app.sillylight.ui.shell

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import app.sillylight.AppContainer
import app.sillylight.MainActivity
import app.sillylight.app
import app.sillylight.container
import app.sillylight.ui.PHONE
import app.sillylight.ui.TABLET
import app.sillylight.ui.photograph
import app.sillylight.ui.theme.severeColorScheme
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The whole app on a day when the official page goes first. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [37], qualifiers = PHONE)
class SevereShellTest {
    @get:Rule(order = 0) val severeDay = object : ExternalResource() {
        override fun before() {
            runBlocking { app.container.whereabouts.update { it.copy(place = AppContainer.GREENWICH, welcomed = true) } }
            val ordinary = app.fixtures.reply("forecast")
            val severe = ordinary.replace(Regex("\"official_first\": *false"), "\"official_first\": true").replace(Regex("\"mood\": *\"witty\""), "\"mood\": \"hazard\"")
            assertNotEquals(ordinary, severe)
            app.fixtures.instead["GET /v1/forecast"] = severe
        }
    }
    @get:Rule(order = 1) val compose = createAndroidComposeRule<MainActivity>()

    /** In the corner of the bar or the rail, where nothing is written. */
    private fun bar(): Int {
        val look = compose.onNode(isRoot()).captureToImage().asAndroidBitmap()
        return look.getPixel(4, look.height - 4)
    }

    @Test fun `the bar under severe weather goes with it, and the other tabs keep the wallpaper`() =
        goesWithIt("shell-severe") { surfaceContainer }

    @Test @Config(qualifiers = TABLET) fun `so does the rail beside it`() = goesWithIt("shell-severe-tablet") { surface }

    private fun goesWithIt(picture: String, colour: ColorScheme.() -> Color) {
        compose.waitUntil(60_000) { compose.onAllNodesWithText("Read the official warnings").fetchSemanticsNodes().isNotEmpty() }
        compose.photograph(picture)
        val fixed = severeColorScheme(dark = false, contrast = 0.0).colour().toArgb()
        assertEquals(fixed, bar())
        compose.onNode(hasText("Receipts") and isSelectable()).performClick()
        compose.waitUntil(60_000) { compose.onAllNodesWithText("The last fortnight here").fetchSemanticsNodes().isNotEmpty() }
        assertNotEquals(fixed, bar())
    }
}
