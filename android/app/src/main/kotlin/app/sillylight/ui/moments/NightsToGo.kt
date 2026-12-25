package app.sillylight.ui.moments

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.moments.NightPalette
import app.sillylight.ui.sky.toColor
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos

/**
 * The wait until the first real look, as one small moon for each night of it, in weeks. [moons] are their phases, 0 to 1.
 * In the southern hemisphere the moon hangs the other way up.
 */
@Composable
fun NightsToGo(moons: List<Double>, south: Boolean) {
    val night = Brush.verticalGradient(listOf(NightPalette.high.toColor(), NightPalette.low.toColor()))
    Column(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLargeIncreased).background(night).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        val moonlight = NightPalette.moon.toColor()
        Text(
            pluralStringResource(R.plurals.moments_nights, moons.size, moons.size),
            style = MaterialTheme.typography.displaySmallEmphasized, color = moonlight,
        )
        val columns = when {
            moons.size <= 35 -> 7
            moons.size <= 140 -> 14
            else -> 21
        }
        val rows = ceil(moons.size / columns.toFloat()).toInt()
        // The words above and below say all of it.
        Canvas(Modifier.fillMaxWidth().aspectRatio(columns / rows.toFloat())) {
            val cell = size.width / columns
            moons.forEachIndexed { night, phase ->
                val centre = Offset((night % columns + 0.5f) * cell, (night / columns + 0.5f) * cell)
                drawMoon(phase.toFloat(), centre, cell * 0.35f, moonlight, NightPalette.earthshine.toColor(), south)
                if (night == 0) drawCircle(moonlight, cell * 0.46f, centre, style = Stroke(1.5.dp.toPx()))
            }
        }
        Text(stringResource(R.string.moments_nights_about), style = MaterialTheme.typography.bodyMedium, color = moonlight)
    }
}

/** The lit part lies between the edge of the disc and half an ellipse, which is a circle seen from the side. */
private fun DrawScope.drawMoon(phase: Float, centre: Offset, radius: Float, lit: Color, unlit: Color, south: Boolean) {
    drawCircle(unlit, radius, centre)
    val waxing = phase < 0.5f
    // From the lit edge: 1 is a new moon, 0 a half and -1 a full one.
    val shadow = cos(2 * PI * phase).toFloat()
    val disc = Rect(centre, radius)
    val ellipse = Rect(centre.x - abs(shadow) * radius, disc.top, centre.x + abs(shadow) * radius, disc.bottom)
    val right = waxing != south
    val path = Path().apply {
        // Down the lit edge, and back up along the shadow.
        arcTo(disc, -90f, if (right) 180f else -180f, forceMoveTo = true)
        arcTo(ellipse, 90f, if (right == shadow > 0) -180f else 180f, forceMoveTo = false)
        close()
    }
    drawPath(path, lit)
}
