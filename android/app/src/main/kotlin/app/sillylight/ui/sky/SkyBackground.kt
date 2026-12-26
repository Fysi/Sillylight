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
import androidx.compose.runtime.FloatState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.layout
import androidx.compose.ui.preferredFrameRate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Constraints
import app.sillylight.R
import app.sillylight.core.sky.Rgb
import app.sillylight.core.sky.SUN_RADIUS
import app.sillylight.core.sky.SkyGeometry
import app.sillylight.core.sky.SkyPalette
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.skyGeometry
import app.sillylight.core.sky.skyPalette
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.collectLatest

/**
 * Paints the sky edge to edge. [textBottom] is the fraction of the height that bare white text covers, and [visible]
 * the fraction that nothing lies on top of. The weather is [moving] while there is enough of it to see. All are read
 * while drawing, so dragging the day, measuring the text and scrolling never recompose anything.
 *
 * Android 13 and up get the shader. Android 12, and any phone whose driver rejects the shader, get a gradient made from
 * the same colours.
 */
@Composable
fun SkyBackground(
    state: () -> SkyState,
    textBottom: () -> Float,
    modifier: Modifier = Modifier,
    visible: () -> Float = { 1f },
    moving: () -> Boolean = { true },
) {
    val context = LocalContext.current
    val shader = remember(context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) loadSkyShader(context) else null
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && shader != null) {
        ShaderSky(shader, state, textBottom, visible, moving, modifier)
    } else {
        GradientSky(state, textBottom, modifier)
    }
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
@Composable
private fun ShaderSky(
    shader: RuntimeShader,
    state: () -> SkyState,
    textBottom: () -> Float,
    visible: () -> Float,
    moving: () -> Boolean,
    modifier: Modifier,
) {
    val seconds = rememberSkySeconds(moving)
    val brush = remember(shader) { ShaderBrush(shader) }
    val currentState by rememberUpdatedState(state)
    val currentVisible by rememberUpdatedState(visible)
    // In steps, because painting a little too much is cheaper than painting again for every pixel that a sheet moves.
    val shown by remember { derivedStateOf { ceil(currentVisible().coerceIn(0f, 1f) * VISIBLE_STEPS) / VISIBLE_STEPS } }
    // The smallest stars are a pixel or two wide, and would fade.
    val shrink by remember { derivedStateOf { if (skyGeometry(currentState(), 0.0).run { night > 0 && cloud < 0.8 }) 1 else 2 } }
    Spacer(
        modifier.fillMaxSize().paintedSmaller { shrink }.preferredFrameRate(SKY_FRAMES).drawBehind {
            if (shown == 0f) return@drawBehind
            val now = state()
            shader.setSky(skyPalette(now), skyGeometry(now, textBottom().toDouble()), size.width, size.height, seconds.floatValue % WRAP_SECONDS)
            // Every pixel costs battery, so none are painted under the sheet.
            drawRect(brush, size = size.copy(height = size.height * shown))
        },
    )
}

/** A quarter of the pixels cost a quarter of the time, and everything but the stars is soft enough to be stretched again. */
private fun Modifier.paintedSmaller(times: () -> Int) = layout { measurable, constraints ->
    val by = times()
    val small = measurable.measure(Constraints.fixed((constraints.maxWidth + by - 1) / by, (constraints.maxHeight + by - 1) / by))
    layout(constraints.maxWidth, constraints.maxHeight) {
        small.placeWithLayer(0, 0) {
            scaleX = by.toFloat()
            scaleY = by.toFloat()
            transformOrigin = TransformOrigin(0f, 0f)
            compositingStrategy = CompositingStrategy.Offscreen
        }
    }
}

/**
 * The time for the clouds, the rain and the stars. It moves 30 times a second at most, because they do not need 120 and
 * it saves battery. It stands still when nobody can see it, and when the phone asks for no animations.
 */
@VisibleForTesting
@Composable
internal fun rememberSkySeconds(running: () -> Boolean): FloatState {
    val seconds = remember { mutableFloatStateOf(FIRST_FRAME_SECONDS) }
    val currentRunning by rememberUpdatedState(running)
    LaunchedEffect(Unit) {
        // "Remove animations" in the accessibility settings arrives here as a scale of zero.
        val motion = currentCoroutineContext()[MotionDurationScale]
        snapshotFlow { currentRunning() && motion?.scaleFactor != 0f }.collectLatest { run ->
            var last = -1L
            while (run) withInfiniteAnimationFrameMillis { now ->
                if (last < 0) last = now
                if (now - last >= FRAME_MILLIS) {
                    seconds.floatValue += (now - last) / 1000f
                    last = now
                }
            }
        }
    }
    return seconds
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
    val moon = geometry.moon
    setFloatUniform("moon", moon?.x?.toFloat() ?: 0f, moon?.y?.toFloat() ?: 0f)
    setFloatUniform("moonlight", moon?.strength?.toFloat() ?: 0f)
    setFloatUniform("moonLit", moon?.lit?.toFloat() ?: 0f)
    val sunward = Math.toRadians(moon?.sunward ?: 0.0)
    setFloatUniform("moonSunward", sin(sunward).toFloat(), -cos(sunward).toFloat()) // Down is positive on a screen.
    setFloatUniform("cloud", geometry.cloud.toFloat())
    setFloatUniform("rain", geometry.rain.toFloat())
    setFloatUniform("snow", geometry.snow.toFloat())
    setFloatUniform("fog", geometry.fog.toFloat())
    setFloatUniform("night", geometry.night.toFloat())
    setFloatUniform("drift", geometry.drift.toFloat())
    setColour("zenith", palette.zenith.toColor())
    setColour("horizon", palette.horizon.toColor())
    setColour("glow", palette.glow.toColor())
    setColour("sunColour", palette.sun.toColor())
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

@Composable
private fun GradientSky(state: () -> SkyState, textBottom: () -> Float, modifier: Modifier) {
    Spacer(modifier.fillMaxSize().drawBehind { drawGradientSky(state(), textBottom().toDouble()) })
}

/** Still, and without rain, snow or a moon. The numbers and the sentences say those. */
internal fun DrawScope.drawGradientSky(state: SkyState, textBottom: Double) {
    val palette = skyPalette(state)
    val g = skyGeometry(state, textBottom)
    val stops = Array(GRADIENT_STOPS + 1) { i -> (i.toFloat() / GRADIENT_STOPS) to palette.at(i.toDouble() / GRADIENT_STOPS).toColor() }
    drawRect(Brush.verticalGradient(*stops, startY = 0f, endY = size.height * g.horizonY.toFloat()))
    drawSun(palette, g)
}

private fun DrawScope.drawSun(palette: SkyPalette, g: SkyGeometry) {
    val visible = (g.sunlight * (1.0 - g.cloud * g.cloud) * (1.0 - 0.6 * g.fog)).toFloat()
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
    if (g.sunY < g.horizonY + 0.03) drawCircle(palette.sun.toColor(), size.height * SUN_RADIUS.toFloat(), centre, alpha = visible)
}

fun Rgb.toColor(): Color = Color(toArgb())

private const val GRADIENT_STOPS = 16
private const val VISIBLE_STEPS = 8
private const val FIRST_FRAME_SECONDS = 12.5f

/** A second. From Android 15 a screen that can slow down does, while nothing else asks for more. */
private const val SKY_FRAMES = 30f

/** Two frames of a 60 Hz screen, and four of a 120 Hz one. */
internal const val FRAME_MILLIS = 33L

/** Floats lose precision as they grow, so start again every hour. */
internal const val WRAP_SECONDS = 3600f
