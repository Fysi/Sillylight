package app.sillylight.wallpaper

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import app.sillylight.app
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.moon
import app.sillylight.core.sky.sunPosition
import app.sillylight.ui.sky.ShaderTest
import java.io.File
import kotlin.time.Instant
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * A home screen on the sky, for people to judge. Dawn, noon, dusk and night from left to right, and clear, rain and fog
 * from top to bottom. The names have no shadow, which most launchers give them. Nothing is compared.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SkyWallpaperPicturesTest {
    private val times = listOf("2026-12-25T08:20:00Z", "2026-06-21T12:00:00Z", "2026-12-25T15:45:00Z", "2026-12-25T21:00:00Z").map(Instant::parse)

    private fun skies() = listOf(
        { at: Instant -> SkyState(sunPosition(51.48, 0.0, at), 0.2, 0.0, 5.0, moon = moon(51.48, 0.0, at)) },
        { at: Instant -> SkyState(sunPosition(51.48, 0.0, at), 1.0, 3.0, 8.0, visibilityM = 8_000.0) },
        { at: Instant -> SkyState(sunPosition(51.48, 0.0, at), 0.6, 0.0, 1.0, visibilityM = 200.0) },
    ).flatMap { weather -> times.map(weather) }

    private fun sheet(name: String, width: Int, height: Int, columns: Int, rows: Int, shown: Float) {
        val painter = SkyPainter(app)
        val sheet = Bitmap.createBitmap((times.size * width * shown).toInt(), (3 * height * shown).toInt(), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(sheet).apply { scale(shown, shown) }
        for ((n, sky) in skies().withIndex()) {
            val picture = ShaderTest.render(width, height) {
                painter.paint(it, sky, seconds = 12.5f)
                it.drawHomeScreen(width, height, columns, rows)
            }
            canvas.drawBitmap(picture, n % times.size * width.toFloat(), n / times.size * height.toFloat(), Paint(Paint.FILTER_BITMAP_FLAG))
        }
        val file = File("build/outputs/roborazzi/$name.png").also { it.parentFile?.mkdirs() }
        file.outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** A clock, icons with names, and a row without names at the bottom. */
    private fun Canvas.drawHomeScreen(width: Int, height: Int, columns: Int, rows: Int) {
        val white = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
        val icon = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(0xE2, 0xE4, 0xEA) }
        drawText("9:12", 24f, 88f, white.apply { textSize = 48f })
        val name = white.apply { textSize = 13f; textAlign = Paint.Align.CENTER }
        for (row in 0..rows) for (column in 0 until columns) {
            val x = width * (column + 0.5f) / columns
            val y = if (row == rows) height * 0.88f else height * (0.18f + 0.60f * (row + 0.4f) / rows)
            drawCircle(x, y, 28f, icon)
            if (row < rows) drawText("Calendar", x, y + 46f, name)
        }
    }

    @Test fun phone() = sheet("sky-wallpaper-phone", 411, 914, columns = 4, rows = 5, shown = 1f)

    @Test fun `tablet on its side`() = sheet("sky-wallpaper-tablet", 1280, 800, columns = 6, rows = 4, shown = 0.5f)

    @Test @Config(sdk = [31]) fun `Android 12`() = sheet("sky-wallpaper-android-12", 411, 914, columns = 4, rows = 5, shown = 0.5f)
}
