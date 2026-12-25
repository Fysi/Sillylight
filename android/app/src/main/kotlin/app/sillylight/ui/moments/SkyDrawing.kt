package app.sillylight.ui.moments

import android.graphics.Bitmap
import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.produceState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Versions
import app.sillylight.core.api.Window
import app.sillylight.core.moments.SmallSky
import app.sillylight.core.moments.SmallSkyPainter
import app.sillylight.core.moments.StepLook
import app.sillylight.core.moments.worst
import app.sillylight.ui.sky.toColor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.withContext

/** "Remove animations" in the accessibility settings arrives here as a scale of zero. */
internal suspend fun animationSpeed(): Float = currentCoroutineContext()[MotionDurationScale]?.scaleFactor ?: 1f

/** Tells [draw] how many seconds it has been raining, until it is cancelled. Not at all when animations are off. */
internal suspend fun whileItRains(draw: (seconds: Float) -> Unit) {
    if (animationSpeed() == 0f) return
    var started = -1L
    var last = 0f
    while (true) withInfiniteAnimationFrameMillis { now ->
        if (started < 0) started = now
        val seconds = (now - started) / 1000f
        // 30 frames a second is plenty for rain, and saves battery.
        if (seconds - last >= 0.033f) {
            last = seconds
            draw(seconds)
        }
    }
}

internal fun SmallSkyPainter.picture(sky: SmallSky, seed: Int): ImageBitmap =
    Bitmap.createBitmap(paint(sky, seed), width, height, Bitmap.Config.ARGB_8888).asImageBitmap()

/** One small sky without its rain. */
internal fun DrawScope.drawSky(picture: ImageBitmap, area: Rect, alpha: Float = 1f) = withTransform({
    translate(area.left, area.top)
    scale(area.width / picture.width, area.height / picture.height, Offset.Zero)
}) { drawImage(picture, alpha = alpha) }

/** The rain of one small sky, over its picture. */
internal fun DrawScope.drawRain(painter: SmallSkyPainter, sky: SmallSky, area: Rect, seed: Int, seconds: Float, alpha: Float = 1f) {
    var from = 0
    while (from < sky.size) {
        var to = from + 1
        while (to < sky.size && sky[to] == sky[from]) to++
        rainOf(sky[from])?.let { rain ->
            val width = area.width / sky.size
            val look = painter.look(sky, (from + to) / 2)
            val top = area.top + area.height * look.cloudDepth.toFloat()
            drawRain(rain, look, Rect(area.left + width * from, top, area.left + width * to, area.bottom), seed + from, seconds, alpha)
        }
        from = to
    }
}

/** What falls. Damp, wet and a washout look different in black and white too: a few drops, rain, and stair rods. */
private class Rain(val apart: Dp, val length: Dp, val thick: Dp, val aSecond: Dp, val standing: Float)

private fun rainOf(step: SkyStep): Rain? = when (step) {
    SkyStep.Dry, SkyStep.Unknown -> null
    SkyStep.Damp -> Rain(apart = 9.dp, length = 1.5.dp, thick = 1.4.dp, aSecond = 14.dp, standing = 0f)
    SkyStep.Wet -> Rain(apart = 6.dp, length = 6.dp, thick = 1.2.dp, aSecond = 48.dp, standing = 0f)
    SkyStep.Washout -> Rain(apart = 4.5.dp, length = 13.dp, thick = 1.6.dp, aSecond = 90.dp, standing = 0.1f)
}

private fun DrawScope.drawRain(rain: Rain, look: StepLook, area: Rect, seed: Int, seconds: Float, alpha: Float) {
    val apart = rain.apart.toPx()
    val length = rain.length.toPx()
    val drops = (area.width * area.height / (apart * apart)).toInt().coerceIn(1, MOST_DROPS)
    val lines = FloatArray(drops * 4)
    val fallen = seconds * rain.aSecond.toPx() / area.height
    for (drop in 0 until drops) {
        // These two fractions spread any number of points evenly without a pattern: Martin Roberts, "The Unreasonable
        // Effectiveness of Quasirandom Sequences", 2018.
        val x = area.left + area.width * (seed * 0.37f + drop * 0.7548777f).mod(1f)
        // Each comes out of the cloud at its own height, or the rain would hang from a straight line.
        val top = area.top - apart * (drop * 0.3819660f).mod(1f) * 1.5f
        val y = top + (area.bottom - top + length) * (seed * 0.61f + drop * 0.5698403f + fallen).mod(1f) - length
        val hidden = (top - y).coerceAtLeast(0f) // Still in the cloud.
        lines[drop * 4] = x + (length - hidden) * SLANT
        lines[drop * 4 + 1] = y + hidden
        lines[drop * 4 + 2] = x
        lines[drop * 4 + 3] = y + length
    }
    val colour = look.rain.toColor()
    if (rain.standing > 0f) {
        val depth = area.height * rain.standing
        drawRect(colour, Offset(area.left, area.bottom - depth), Size(area.width, depth), alpha = 0.4f * alpha)
    }
    drawIntoCanvas { canvas ->
        PAINT.color = colour.copy(alpha = 0.8f * alpha).toArgb()
        PAINT.strokeWidth = rain.thick.toPx()
        canvas.nativeCanvas.drawLines(lines, PAINT)
    }
}

/** Drawing happens on one thread, so one brush will do. */
private val PAINT = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
    strokeCap = android.graphics.Paint.Cap.ROUND
}

/** All versions as one landscape, from the grimmest on the left to the most glorious. For a list, so it keeps still. */
@Composable
fun Panorama(versions: Versions, cell: CellPoint, shape: Shape, modifier: Modifier = Modifier) {
    val sky = versions.skies.map { it.worst }
    // One hour's light for all, because left to right is not time here.
    val middle = versions.covers.from + (versions.covers.to - versions.covers.from) / 2
    StillSky(sky, Window(middle, middle), cell, shape, modifier)
}

/** One small sky that does not move. The words beside it say what it shows. */
@Composable
fun StillSky(sky: SmallSky, covers: Window, cell: CellPoint, shape: Shape, modifier: Modifier = Modifier) {
    val dark = isSystemInDarkTheme()
    val painted by produceState<Pair<SmallSkyPainter, ImageBitmap>?>(null, sky, covers, cell, dark) {
        value = withContext(Dispatchers.Default) {
            SmallSkyPainter(covers, cell, sky.size, dark).let { it to it.picture(sky, seed = 0) }
        }
    }
    Canvas(modifier.clip(shape)) {
        val (painter, picture) = painted ?: return@Canvas
        val area = Rect(Offset.Zero, size)
        drawSky(picture, area)
        drawRain(painter, sky, area, seed = 0, seconds = 0f)
    }
}

private const val SLANT = 0.2f

/** For the widest landscape on a tablet. */
private const val MOST_DROPS = 900
