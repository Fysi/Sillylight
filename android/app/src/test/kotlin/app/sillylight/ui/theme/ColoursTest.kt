package app.sillylight.ui.theme

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Receipts
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.ReliefPaint
import app.sillylight.core.receipts.Paper
import app.sillylight.core.sky.Rgb
import app.sillylight.ui.Dressed
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import app.sillylight.ui.moments.MomentScreen
import app.sillylight.ui.moments.MomentState
import app.sillylight.ui.moments.letThemPaint
import app.sillylight.ui.now.Knocks
import app.sillylight.ui.now.NowScreen
import app.sillylight.ui.now.WarningsButton
import app.sillylight.ui.now.WarningsInForce
import app.sillylight.ui.now.everything
import app.sillylight.ui.now.forecast
import app.sillylight.ui.now.severe
import app.sillylight.ui.now.sky
import app.sillylight.ui.patch.modelBase
import app.sillylight.ui.receipts.ReceiptsScreen
import app.sillylight.ui.receipts.ReceiptsState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = SMALL_PHONE)
class ColoursTest {
    @get:Rule val compose = createComposeRule()

    /** How many different pictures there are of [content] with every wallpaper. */
    private fun looksOf(content: @Composable () -> Unit): Int {
        var wallpaper by mutableStateOf(EVERY_WALLPAPER.first())
        compose.setContent { Dressed(wallpaper.colours(isSystemInDarkTheme()), content = content) }
        val looks = mutableListOf<Bitmap>()
        for (next in EVERY_WALLPAPER) {
            wallpaper = next
            compose.waitForIdle()
            val look = compose.onRoot().captureToImage().asAndroidBitmap()
            if (looks.none(look::sameAs)) looks += look
        }
        return looks.size
    }

    @Composable
    private fun Now(forecast: Forecast) = NowScreen(everything.copy(forecast = fresh(forecast)), fresh(sky), FIXTURE_SKY, wallpaperColours = true, Knocks().doors)

    /** What says so on the sky screen, without the sky and without the page around it. */
    @Composable
    private fun SevereParts() = Column(Modifier.fillMaxSize().background(Color.White)) {
        WarningsButton(severe.warnings.url)
        WarningsInForce(fresh(severe) as Screen.Shown)
    }

    @Test fun `severe weather looks the same with every wallpaper`() = assertEquals(1, looksOf { Now(severe) })
    @Test @Config(qualifiers = "+night") fun `and in the dark`() = assertEquals(1, looksOf { Now(severe) })
    @Test fun `so do a warning and the official button on the sky screen`() = assertEquals(1, looksOf { SevereParts() })
    @Test @Config(qualifiers = "+night") fun `and those in the dark`() = assertEquals(1, looksOf { SevereParts() })

    @Test fun `an ordinary day does not, or this could not tell`() = assertEquals(EVERY_WALLPAPER.size, looksOf { Now(forecast) })

    private fun SemanticsNodeInteraction.pixels(): IntArray =
        captureToImage().asAndroidBitmap().copy(Bitmap.Config.ARGB_8888, false).run { IntArray(width * height).also { getPixels(it, 0, width, 0, 0, width, height) } }

    @Test fun `on a receipt only the name and the stripe wear the wallpaper`() {
        var wallpaper by mutableStateOf(FOUR_WALLPAPERS[0])
        compose.setContent { Dressed(wallpaper.colours(dark = false)) { ReceiptsScreen(ReceiptsState(fresh(fixture(Receipts.serializer(), "receipts"))), {}, { _, _ -> }, {}) } }
        val (width, height) = compose.onRoot().fetchSemanticsNode().size.let { it.width to it.height }
        val name = compose.onNodeWithText("SILLYLIGHT").fetchSemanticsNode().boundsInRoot
        val record = compose.onNodeWithText("The last fortnight here").fetchSemanticsNode().boundsInRoot
        val (one, other) = FOUR_WALLPAPERS.take(2).map { next ->
            wallpaper = next
            compose.waitForIdle()
            compose.onRoot().pixels().also { assertTrue(next.name, next.colours(dark = false).primary.toArgb() in it) }
        }
        val changed = (name.top.toInt() until height).filter { y -> (name.left.toInt() until name.right.toInt()).any { x -> one[y * width + x] != other[y * width + x] } }
        assertTrue("$changed", changed.isNotEmpty() && changed.last() < record.top)
    }

    @Test fun `the count of a moment and the frame of the chosen sky wear the wallpaper`() {
        val wallpaper = FOUR_WALLPAPERS[1]
        val moment = fixture(Moments.serializer(), "moments").moments[0]
        compose.setContent { Dressed(wallpaper.colours(dark = false)) { MomentScreen(MomentState(fresh(moment), MomentLabel("Barbecue", "Greenwich"), answeredAboutNews = true), {}, {}, {}, {}) } }
        compose.letThemPaint()
        val primary = wallpaper.colours(dark = false).primary.toArgb()
        assertTrue("the count", primary in compose.onNodeWithText("13 of 18 stay dry", substring = true).pixels())
        val wall = hasContentDescription("versions of the forecast", substring = true)
        compose.waitUntil(60_000) { compose.onAllNodes(wall).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(wall).performScrollTo()
        assertFalse("nothing is chosen yet", primary in compose.onNode(wall).pixels())
        compose.onNode(wall).performSemanticsAction(SemanticsActions.SetProgress) { choose -> check(choose(8f)) }
        compose.letThemPaint()
        assertTrue("the frame", primary in compose.onNode(wall).pixels())
    }

    /** Of [mark] on what is under it, for every wallpaper in both themes, also for somebody who wants more contrast. */
    private fun weakest(onIt: (dark: Boolean) -> Rgb?, mark: (ColorScheme, dark: Boolean) -> Rgb) = listOf(false, true).minOf { dark ->
        listOf(0.0, 0.5, 1.0).minOf { contrast ->
            EVERY_WALLPAPER.minOf { wallpaper ->
                val scheme = wallpaper.colours(dark, contrast)
                mark(scheme, dark).contrastWith(onIt(dark) ?: scheme.surface.toRgb())
            }
        }
    }

    private fun Color.toRgb() = Rgb.srgb(toArgb() and 0xFFFFFF)

    @Test fun `the count of a moment and the frame of the chosen sky stand out from the page`() {
        assertTrue(weakest({ null }) { scheme, _ -> scheme.primary.toRgb() } >= 4.5)
    }

    @Test fun `the name and the stripe on the receipt can be read on the paper`() {
        assertTrue(weakest({ dark -> (if (dark) Paper.Dark else Paper.Light).paper }) { scheme, _ -> scheme.primary.toRgb() } >= 4.5)
    }

    @Test fun `the board under the model is never the ground in the sun or in the shade, nor the page`() {
        for (dark in listOf(false, true)) {
            val paint = if (dark) ReliefPaint.Dark else ReliefPaint.Light
            val shade = Rgb(paint.ground.red * paint.sky.red, paint.ground.green * paint.sky.green, paint.ground.blue * paint.sky.blue)
            val sun = Rgb(shade.red + paint.ground.red * paint.lowSun.red, shade.green + paint.ground.green * paint.lowSun.green, shade.blue + paint.ground.blue * paint.lowSun.blue)
            for (scheme in EVERY_WALLPAPER.map { it.colours(dark) }) {
                val board = modelBase(scheme, dark)
                for (ground in listOf(shade, sun)) assertTrue("$dark $board on $ground", board.contrastWith(ground) >= 1.5)
                assertTrue(board.contrastWith(scheme.surface.toRgb()) >= 3)
                assertTrue("the sun in the chart", paint.sunlit.contrastWith(scheme.surface.toRgb()) >= 3)
            }
        }
    }

    /** On the blue behind the buttons in the pictures. */
    @Test fun `a button on the sky is pale with every wallpaper`() {
        assertTrue(weakest({ Rgb.srgb(0x2C5291) }) { scheme, _ -> scheme.primaryAt(90.0).toRgb() } >= 3)
        for (dark in listOf(false, true)) for (wallpaper in EVERY_WALLPAPER) wallpaper.colours(dark).let {
            assertTrue(it.primaryAt(90.0).toRgb().contrastWith(it.primaryAt(10.0).toRgb()) >= 4.5)
        }
    }
}
