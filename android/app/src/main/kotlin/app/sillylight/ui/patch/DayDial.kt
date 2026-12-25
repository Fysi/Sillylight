package app.sillylight.ui.patch

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.patch.LitDay
import app.sillylight.core.patch.SunDay
import app.sillylight.core.patch.Turn
import app.sillylight.core.sky.SunPosition
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.clock
import app.sillylight.ui.sky.toColor
import kotlin.math.max
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** The moment on show: somewhere between dawn and dusk of one day. The picture, the dial and the words all follow it. */
@Stable
class SunTime(val lit: LitDay, start: Instant) {
    val day: SunDay = lit.day
    private val length = (day.dusk - day.dawn).inWholeMinutes.toInt()

    /** Free under a finger, and in steps of a quarter of an hour for a keyboard, a switch or TalkBack. */
    val slider = SliderState(
        value = (start - day.dawn).inWholeMinutes.toFloat().coerceIn(0f, length.toFloat()),
        steps = max(length / STEP_MIN - 1, 0),
        trackRange = 0f..length.toFloat(),
    ).apply { shouldAutoSnap = false }

    val at: Instant get() = day.dawn + (slider.value.toDouble()).minutes
    val sun: SunPosition get() = day.sun(at)
    val litPct: Int get() = lit.litPct(at)

    /** To five minutes, because finer would be false. */
    val shownAt: Instant get() = day.midnight + ((at - day.midnight).inWholeMinutes / SunDay.STEP_MIN * SunDay.STEP_MIN).minutes

    private var player by mutableStateOf<Job?>(null)
    val playing: Boolean get() = player != null

    /** Takes the sun there. A finger on it always wins, so this also stops the day if that was playing. */
    fun move(minutes: Float, haptics: HapticFeedback) {
        player?.cancel()
        pass(minutes, haptics)
    }

    /** Moves the sun, with a tick for everything that it passes. */
    private fun pass(minutes: Float, haptics: HapticFeedback) {
        val before = at
        slider.value = minutes.coerceIn(slider.trackRange)
        val passed = lit.passed(before, at)
        when {
            passed.any { it.kind == Turn.Kind.SunReaches || it.kind == Turn.Kind.SunLeaves } ->
                haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            passed.isNotEmpty() -> haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
        }
    }

    /** For a finger that went [share] of the way across the picture. */
    fun drag(share: Float, haptics: HapticFeedback) = move(slider.value + share * length, haptics)

    /** The whole day once, and then back to where it was. Again to stop it there and then. */
    fun play(scope: CoroutineScope, haptics: HapticFeedback) {
        player?.let { return it.cancel() }
        val before = slider.value
        player = scope.launch {
            slider.value = 0f
            Animatable(0f).animateTo(length.toFloat(), tween(PLAY_MS, easing = LinearEasing)) { pass(value, haptics) }
            slider.value = before
        }.apply { invokeOnCompletion { player = null } }
    }

    private companion object {
        const val STEP_MIN = 15
        const val PLAY_MS = 6_000
    }
}

/**
 * The path of the sun over the roofs and trees around, and a sun to drag along it. Where the path runs above them the
 * patch is lit, and the line is thick.
 *
 * @param state the moment in words, for TalkBack
 */
@Composable
fun DayDial(time: SunTime, times: LocalTimes, haptics: HapticFeedback, name: String, state: String, modifier: Modifier = Modifier) {
    val sunlit = reliefPaint().sunlit.toColor()
    val quiet = MaterialTheme.colorScheme.outline
    val roofs = MaterialTheme.colorScheme.surfaceContainerHighest
    val skylineEdge = MaterialTheme.colorScheme.outlineVariant
    val page = MaterialTheme.colorScheme.surface
    val shape = remember(time) { DialShape(time) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Slider(
            state = time.slider,
            onValueChange = { time.move(it, haptics) },
            modifier = Modifier.fillMaxWidth().semantics {
                contentDescription = name
                stateDescription = state
            },
            interactionSource = remember { MutableInteractionSource() },
            thumb = {
                Canvas(Modifier.size(THUMB, HEIGHT)) {
                    val middle = Offset(size.width / 2, shape.y(time.sun.altitude, size.height))
                    drawLine(quiet, Offset(middle.x, 0f), Offset(middle.x, size.height), 1.5.dp.toPx())
                    drawCircle(page, 13.dp.toPx(), middle)
                    val up = time.sun.altitude > 0
                    val isLit = LitDay.isMost(time.litPct)
                    if (isLit) drawCircle(sunlit, 10.dp.toPx(), middle)
                    else drawCircle(if (up) sunlit else quiet, 8.5.dp.toPx(), middle, style = Stroke(3.dp.toPx()))
                }
            },
            track = {
                Canvas(Modifier.fillMaxWidth().height(HEIGHT)) { dial(shape, sunlit, quiet, roofs, skylineEdge) }
            },
        )
        val quietly = MaterialTheme.colorScheme.onSurfaceVariant
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            Text(time.day.rises?.let { times.clock(it) }.orEmpty(), style = MaterialTheme.typography.labelLarge, color = quietly)
            Text(
                stringResource(R.string.patch_dial_about), Modifier.weight(1f), textAlign = TextAlign.Center,
                style = MaterialTheme.typography.labelMedium, color = quietly,
            )
            Text(time.day.sets?.let { times.clock(it) }.orEmpty(), style = MaterialTheme.typography.labelLarge, color = quietly)
        }
    }
}

/** The day in points that can be drawn at any width. */
private class DialShape(time: SunTime) {
    private class Point(val x: Float, val sun: Double, val skyline: Double, val lit: Boolean)

    private val points = (0..STEPS).map { step ->
        val at = time.day.dawn + (time.day.dusk - time.day.dawn) * (step / STEPS.toDouble())
        val sun = time.day.sun(at)
        Point(step / STEPS.toFloat(), sun.altitude, time.lit.skyline(at), LitDay.isMost(time.lit.litPct(at)))
    }

    /** A low winter sun should look low, so the scale does not shrink to fit it. */
    private val top = max(points.maxOf { it.sun } * 1.2, 40.0)

    fun y(altitude: Double, height: Float) = (height * (1 - altitude / top * 0.92 - 0.06)).toFloat()

    fun line(width: Float, height: Float, altitude: (Int) -> Double, from: Int = 0, to: Int = STEPS) = Path().apply {
        for (i in from..to) {
            val y = y(altitude(i), height).coerceIn(0f, height)
            if (i == from) moveTo(points[i].x * width, y) else lineTo(points[i].x * width, y)
        }
    }

    fun sun(step: Int) = points[step].sun
    fun skyline(step: Int) = max(points[step].skyline, 0.0)

    /** From the first to the last point of every stretch in sun. */
    val litStretches: List<IntRange> = buildList {
        var from = -1
        for (i in 0..STEPS) {
            if (points[i].lit && from < 0) from = i
            if (from >= 0 && (!points[i].lit || i == STEPS)) {
                add(from..if (points[i].lit) i else i - 1)
                from = -1
            }
        }
    }

    companion object {
        const val STEPS = 240
    }
}

private fun DrawScope.dial(shape: DialShape, sunlit: Color, quiet: Color, roofs: Color, edge: Color) {
    val (width, height) = size
    val floor = shape.y(0.0, height)
    val skyline = shape.line(width, height, shape::skyline)
    drawPath(
        Path().apply {
            addPath(skyline)
            lineTo(width, height)
            lineTo(0f, height)
            close()
        },
        roofs,
    )
    drawPath(skyline, edge, style = Stroke(1.5.dp.toPx(), join = StrokeJoin.Round))
    drawLine(quiet.copy(alpha = 0.5f), Offset(0f, floor), Offset(width, floor), 1.dp.toPx())
    drawPath(shape.line(width, height, shape::sun), quiet, style = Stroke(2.dp.toPx(), join = StrokeJoin.Round))
    for (stretch in shape.litStretches) {
        val sun = shape.line(width, height, shape::sun, stretch.first, stretch.last)
        drawPath(
            Path().apply {
                addPath(sun)
                for (i in stretch.reversed()) lineTo(width * i / DialShape.STEPS, shape.y(shape.skyline(i), height).coerceIn(0f, height))
                close()
            },
            sunlit.copy(alpha = 0.22f),
        )
        drawPath(sun, sunlit, style = Stroke(5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

private val THUMB = 28.dp
private val HEIGHT = 104.dp
