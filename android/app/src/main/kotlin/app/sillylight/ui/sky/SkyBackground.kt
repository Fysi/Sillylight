package app.sillylight.ui.sky

import android.content.Context
import android.graphics.RuntimeShader
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.annotation.VisibleForTesting
import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalContext
import app.sillylight.R
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SkyGeometry
import app.sillylight.core.sky.SkyPalette
import app.sillylight.core.sky.SUN_RADIUS
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyGeometry
import app.sillylight.core.sky.skyPalette
import kotlinx.coroutines.currentCoroutineContext

/**
 * Paints [state] edge to edge. [textBottom] is the fraction of the height that bare white text covers. It is read while
 * drawing, so measuring the text never recomposes anything.
 *
 * Android 13 and up get the shader. Android 12, and any phone whose driver rejects the shader, get a gradient made from
 * the same colours.
 */
@Composable
fun SkyBackground(state: SkyState, textBottom: () -> Float, modifier: Modifier = Modifier) {
    val palette = remember(state) { skyPalette(state) }
    val context = LocalContext.current
    val shader = remember(context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) loadSkyShader(context) else null
    }
    val geometry = { skyGeometry(state, textBottom().toDouble()) }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && shader != null) {
        ShaderSky(shader, palette, geometry, modifier)
    } else {
        GradientSky(palette, geometry, modifier)
    }
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
@Composable
private fun ShaderSky(
    shader: RuntimeShader,
    palette: SkyPalette,
    geometry: () -> SkyGeometry,
    modifier: Modifier,
) {
    val seconds = remember { mutableFloatStateOf(FIRST_FRAME_SECONDS) }
    LaunchedEffect(Unit) {
        // "Remove animations" in the accessibility settings arrives here as a scale of zero.
        if (currentCoroutineContext()[MotionDurationScale]?.scaleFactor == 0f) return@LaunchedEffect
        var started = -1L
        while (true) withInfiniteAnimationFrameMillis { now ->
            if (started < 0) started = now
            val elapsed = FIRST_FRAME_SECONDS + (now - started) / 1000f
            // Clouds do not need 120 frames a second. 30 saves battery.
            if (elapsed - seconds.floatValue >= FRAME_SECONDS) seconds.floatValue = elapsed
        }
    }
    val brush = remember(shader) { ShaderBrush(shader) }
    Spacer(
        modifier.fillMaxSize().drawBehind {
            shader.setSky(palette, geometry(), size.width, size.height, seconds.floatValue % WRAP_SECONDS)
            drawRect(brush)
        },
    )
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
internal fun RuntimeShader.setSky(
    palette: SkyPalette,
    geometry: SkyGeometry,
    width: Float,
    height: Float,
    seconds: Float,
) {
    setFloatUniform("resolution", width, height)
    setFloatUniform("time", seconds)
    setFloatUniform("horizonY", geometry.horizonY.toFloat())
    setFloatUniform("sun", geometry.sunX.toFloat(), geometry.sunY.toFloat())
    setFloatUniform("sunlight", geometry.sunlight.toFloat())
    setFloatUniform("cloud", geometry.cloud.toFloat())
    setFloatUniform("rain", geometry.rain.toFloat())
    setFloatUniform("snow", geometry.snow.toFloat())
    setFloatUniform("night", geometry.night.toFloat())
    setFloatUniform("drift", geometry.drift.toFloat())
    setColour("zenith", palette.zenith.toColor())
    setColour("horizon", palette.horizon.toColor())
    setColour("glow", palette.glow.toColor())
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
private fun RuntimeShader.setColour(name: String, colour: Color) =
    setFloatUniform(name, colour.red, colour.green, colour.blue)

/** Null if this phone's graphics driver will not compile the shader. */
@RequiresApi(Build.VERSION_CODES.TIRAMISU)
internal fun loadSkyShader(context: Context): RuntimeShader? =
    try {
        RuntimeShader(context.resources.openRawResource(R.raw.sky).use { it.readBytes().decodeToString() })
    } catch (_: IllegalArgumentException) {
        null
    }

@VisibleForTesting
@Composable
internal fun GradientSky(palette: SkyPalette, geometry: () -> SkyGeometry, modifier: Modifier = Modifier) {
    val stops = remember(palette) {
        Array(GRADIENT_STOPS + 1) { i -> (i.toFloat() / GRADIENT_STOPS) to palette.at(i.toDouble() / GRADIENT_STOPS).toColor() }
    }
    Spacer(
        modifier.fillMaxSize().drawBehind {
            val g = geometry()
            drawRect(Brush.verticalGradient(*stops, startY = 0f, endY = size.height * g.horizonY.toFloat()))
            drawSun(palette, g)
        },
    )
}

private fun DrawScope.drawSun(palette: SkyPalette, g: SkyGeometry) {
    val visible = (g.sunlight * (1.0 - g.cloud * g.cloud)).toFloat()
    if (visible <= 0f) return
    val centre = Offset(size.width * g.sunX.toFloat(), size.height * g.sunY.toFloat())
    // The glow stops where the text does.
    val reach = size.height * (g.sunY - g.textBottom).toFloat()
    val glow = palette.glow.toColor()
    drawCircle(
        Brush.radialGradient(listOf(glow.copy(alpha = 0.75f * visible), glow.copy(alpha = 0f)), centre, reach),
        reach,
        centre,
    )
    if (g.sunY < g.horizonY + 0.03) drawCircle(SUN, size.height * SUN_RADIUS.toFloat(), centre, alpha = visible)
}

fun Rgb.toColor(): Color = Color(toArgb())

private val SUN = Color(0xFFFFFBF0)
private const val GRADIENT_STOPS = 16
private const val FIRST_FRAME_SECONDS = 12.5f
private const val FRAME_SECONDS = 0.033f

/** Floats lose precision as they grow, so start again every hour. */
private const val WRAP_SECONDS = 3600f
