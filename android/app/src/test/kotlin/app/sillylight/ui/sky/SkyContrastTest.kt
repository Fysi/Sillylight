package app.sillylight.ui.sky

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Sky
import app.sillylight.core.now.DayLine
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.moon
import app.sillylight.core.sky.skyGeometry
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.sunPosition
import app.sillylight.ui.fixture
import app.sillylight.wallpaper.HOME_SCREEN_TEXT
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * White text against the painted pixels, so clouds, glow, rain and snow count, and not only the colours behind them.
 *
 * The sun and the moon are where they really are over Greenwich, all day, on the longest day, an equinox and Christmas
 * Eve, when the days are at their shortest and the moon is full. The text may
 * use the full width of the screen down to [SkyState]'s text line, at several text sizes.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyContrastTest {
    @get:Rule val compose = createComposeRule()

    private class Weather(val name: String, val cloud: Double?, val rain: Double?, val snow: Double = 0.0, val visibility: Double? = 20_000.0)

    private val weathers = listOf(
        Weather("clear", 0.0, 0.0),
        Weather("patchy", 0.4, 0.0),
        Weather("overcast", 1.0, 0.0),
        Weather("downpour", 1.0, 4.0),
        Weather("sunny shower", 0.5, 2.0),
        Weather("snow", 0.9, 2.0, snow = 1.0),
        Weather("fog", 0.3, 0.0, visibility = 150.0),
        Weather("mist", 0.0, 0.0, visibility = 1500.0),
        Weather("unknown", null, null, visibility = null),
    )

    private fun skies(everyHours: Int, weathers: List<Weather>) = listOf("2026-03-20", "2026-06-21", "2026-12-24").flatMap { day ->
        (0 until 24 step everyHours).flatMap { hour ->
            val at = Instant.parse("${day}T00:00:00Z") + hour.hours
            weathers.map { w ->
                "$day $hour:00 ${w.name}" to
                    SkyState(sunPosition(51.48, 0.0, at), w.cloud, w.rain, 6.0, w.snow, w.visibility, moon(51.48, 0.0, at))
            }
        }
    }

    private fun assertReads(width: Int, height: Int, everyHours: Int, textBottoms: List<Double>) {
        val shader = checkNotNull(loadSkyShader(app))
        val failures = skies(everyHours, weathers).flatMap { (name, state) ->
            textBottoms.mapNotNull { textBottom ->
                shader.setSky(skyPalette(state), skyGeometry(state, textBottom), width.toFloat(), height.toFloat(), 12.5f)
                fault("$name, text to $textBottom", ShaderTest.render(shader, width, height), textBottom)
            }
        }
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }

    @Test fun `white text reads over the shader`() = assertReads(WIDTH, HEIGHT, everyHours = 1, listOf(0.33, 0.7))

    /** The sky between two hours is a mixture of both, which none of the others are. */
    @Test fun `white text reads over every half hour that the day can be dragged to`() {
        val shader = checkNotNull(loadSkyShader(app))
        val line = DayLine.of(fixture(Forecast.serializer(), "forecast"), Fixtures.NOW, fixture(Sky.serializer(), "sky").live)!!
        val failures = generateSequence(line.from) { it + 30.minutes }.takeWhile { it <= line.to }.toList().mapNotNull { at ->
            val state = line.sky(at)
            shader.setSky(skyPalette(state), skyGeometry(state, 0.4), WIDTH.toFloat(), HEIGHT.toFloat(), 12.5f)
            fault("$at", ShaderTest.render(shader, WIDTH, HEIGHT), 0.4)
        }
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }

    /** On its side a phone has room for less, so the text may fill the screen and go on below it. */
    @Test fun `white text reads over the shader on a wide screen`() = assertReads(HEIGHT, WIDTH, everyHours = 2, listOf(0.33, HOME_SCREEN_TEXT, 0.9, 1.5))

    @Test @Config(sdk = [31], qualifiers = "mdpi")
    fun `white text reads over the Android 12 gradient`() {
        check(Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU)
        var state by mutableStateOf(SkyState(sunPosition(51.48, 0.0, Instant.parse("2026-06-21T00:00:00Z"))))
        var textBottom by mutableStateOf(0.33)
        compose.setContent { SkyBackground({ state }, { textBottom.toFloat() }, Modifier.size(WIDTH.dp, HEIGHT.dp)) }
        // Rain and snow are only drawn by the shader.
        val failures = skies(everyHours = 1, weathers.filter { it.name in setOf("clear", "patchy", "overcast", "fog", "mist") }).flatMap { (name, next) ->
            listOf(0.33, 0.7).mapNotNull {
                state = next
                textBottom = it
                compose.waitForIdle()
                fault("$name, text to $it", compose.onRoot().captureToImage().asAndroidBitmap(), it)
            }
        }
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }

    /** The two pictures in which the proof's sun sat on top of the forecast. */
    @Test fun `the measure notices a sun behind the text`() {
        val shader = checkNotNull(loadSkyShader(app))
        val state = SkyState(sunPosition(51.48, 0.0, Instant.parse("2026-06-21T07:00:00Z")), 0.0, 0.0, 3.0)
        val wrong = skyGeometry(state, 0.33).copy(sunX = 0.55, sunY = 0.25)
        shader.setSky(skyPalette(state), wrong, WIDTH.toFloat(), HEIGHT.toFloat(), 12.5f)
        assertTrue(fault("wrong", ShaderTest.render(shader, WIDTH, HEIGHT), 0.33) != null)
    }

    /**
     * What is wrong with the sky behind the text, if anything. An eye reads a letter against the patch around it, so
     * each patch about the size of a letter has to pass at its middle pixel. Single drops, flakes and stars may be
     * brighter, but not more than one pixel in twenty.
     */
    private fun fault(name: String, image: Bitmap, textBottom: Double): String? {
        val width = image.width
        val bottom = (image.height * textBottom.coerceAtMost(1.0)).toInt()
        val contrast = Array(bottom) { y ->
            DoubleArray(width) { x -> Rgb.White.contrastWith(Rgb.srgb(image.getPixel(x, y) and 0xFFFFFF)) }
        }
        val overall = contrast.flatMap { it.asIterable() }.sorted().let { it[it.size / 20] }
        val (worst, where) = (0 until bottom - LETTER step 2).flatMap { top ->
            (0 until width - LETTER step 2).map { left ->
                val patch = (top until top + LETTER).flatMap { y -> (left until left + LETTER).map { x -> contrast[y][x] } }.sorted()
                patch[patch.size / 2] to (left to top)
            }
        }.minBy { it.first }
        return if (overall >= READABLE && worst >= READABLE) null else "$name: %.2f overall, %.2f at %s".format(overall, worst, where)
    }

    private companion object {
        const val WIDTH = 90
        const val HEIGHT = 200
        const val LETTER = 6

        /** WCAG AA for normal text. */
        const val READABLE = 4.5
    }
}
