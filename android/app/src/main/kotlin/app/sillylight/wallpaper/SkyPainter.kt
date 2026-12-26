package app.sillylight.wallpaper

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.os.Build
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.TEXT_BAND
import app.sillylight.core.sky.skyGeometry
import app.sillylight.core.sky.skyPalette
import app.sillylight.ui.sky.drawGradientSky
import app.sillylight.ui.sky.loadSkyShader
import app.sillylight.ui.sky.setSky

/** The sky of `SkyBackground` on a plain canvas, which has to be a hardware one: others refuse the shader. */
internal class SkyPainter(private val context: Context) {
    private val shader = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) loadSkyShader(context) else null
    private val paint = Paint()

    /** False for the gradient, which has nothing in it that could move. */
    val moves: Boolean get() = shader != null

    fun paint(canvas: Canvas, sky: SkyState, seconds: Float) {
        val size = Size(canvas.width.toFloat(), canvas.height.toFloat())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && shader != null) {
            shader.setSky(skyPalette(sky), skyGeometry(sky, HOME_SCREEN_TEXT), size.width, size.height, seconds)
            canvas.drawPaint(paint.also { it.shader = shader })
        } else {
            CanvasDrawScope().draw(Density(context), LayoutDirection.Ltr, androidx.compose.ui.graphics.Canvas(canvas), size) {
                drawGradientSky(sky, HOME_SCREEN_TEXT)
            }
        }
    }
}

/**
 * How far down a home screen has names under its icons, whichever way it is turned. It puts the horizon on the lower edge
 * and the sun below most names. Only a high summer sun reaches the lowest row of them.
 */
internal const val HOME_SCREEN_TEXT = TEXT_BAND
