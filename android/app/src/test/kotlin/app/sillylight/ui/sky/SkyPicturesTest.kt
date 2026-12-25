package app.sillylight.ui.sky

import android.graphics.Bitmap
import android.graphics.Canvas
import app.sillylight.app
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.moon
import app.sillylight.core.sky.skyGeometry
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.sunPosition
import java.io.File
import kotlin.time.Instant
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.GraphicsMode

/** One picture with every kind of sky beside the others, for people to judge. Nothing is compared. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyPicturesTest {
    private fun sky(at: String, cloud: Double, rain: Double = 0.0, snow: Double = 0.0, visibility: Double = 20_000.0): SkyState {
        val time = Instant.parse(at)
        return SkyState(sunPosition(51.48, 0.0, time), cloud, rain, 5.0, snow, visibility, moon(51.48, 0.0, time))
    }

    private val skies = listOf(
        // Times of day.
        sky("2026-12-25T08:20:00Z", 0.2), sky("2026-12-25T12:00:00Z", 0.2), sky("2026-06-21T12:00:00Z", 0.1), sky("2026-06-21T12:00:00Z", 0.45),
        sky("2026-12-25T15:45:00Z", 0.4), sky("2026-12-25T16:20:00Z", 0.2), sky("2026-12-25T20:00:00Z", 0.1), sky("2026-11-16T20:00:00Z", 0.0),
        // Weather.
        sky("2026-06-21T10:00:00Z", 0.9), sky("2026-06-21T10:00:00Z", 1.0, rain = 0.4), sky("2026-06-21T10:00:00Z", 1.0, rain = 4.0), sky("2026-06-21T17:00:00Z", 0.45, rain = 1.5),
        sky("2026-12-25T12:00:00Z", 0.9, rain = 1.0, snow = 1.0), sky("2026-12-25T19:00:00Z", 0.9, rain = 1.0, snow = 1.0),
        sky("2026-12-25T10:00:00Z", 0.3, visibility = 150.0), sky("2026-12-25T10:00:00Z", 0.1, visibility = 1500.0),
    )

    @Test fun `every kind of sky`() {
        val shader = checkNotNull(loadSkyShader(app))
        val sheet = Bitmap.createBitmap(COLUMNS * WIDTH, skies.size / COLUMNS * SHOWN, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(sheet)
        for ((n, state) in skies.withIndex()) {
            shader.setSky(skyPalette(state), skyGeometry(state, 0.3), WIDTH.toFloat(), HEIGHT.toFloat(), 12.5f)
            val picture = ShaderTest.render(shader, WIDTH, HEIGHT)
            val top = n / COLUMNS * SHOWN
            canvas.save()
            canvas.clipRect(n % COLUMNS * WIDTH, top, (n % COLUMNS + 1) * WIDTH, top + SHOWN)
            canvas.drawBitmap(picture, (n % COLUMNS * WIDTH).toFloat(), top.toFloat(), null)
            canvas.restore()
        }
        val file = File("build/outputs/roborazzi/skies.png").also { it.parentFile?.mkdirs() }
        file.outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private companion object {
        const val COLUMNS = 4
        const val WIDTH = 411
        const val HEIGHT = 914

        /** Down to the horizon. The sheet covers the rest. */
        const val SHOWN = 392
    }
}
