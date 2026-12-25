@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.patch

import android.graphics.Paint
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.ApiError
import app.sillylight.core.patch.Scan
import app.sillylight.core.patch.Spot
import app.sillylight.core.patch.exampleGarden
import app.sillylight.ui.common.Failure
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.time.Duration
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The scan is on its way, or the patch is being made of it. The first time in an area this can take minutes. */
@Composable
fun WaitingScreen(state: PatchState.Waiting, doors: PatchDoors) =
    PicturePage(doors.settings, picture = { LaserScan(state.step) }) {
        val isScan = state.step == PatchState.Step.Scan
        Column(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(12.dp)) {
            Text(
                stringResource(if (isScan) R.string.patch_fetching else R.string.patch_making),
                Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMediumEmphasized,
            )
            Text(stringResource(if (isScan) R.string.patch_fetching_how else R.string.patch_making_how), style = MaterialTheme.typography.bodyLarge)
            state.wait?.let {
                Text(stringResource(if (state.busy) R.string.patch_busy else R.string.patch_preparing), style = MaterialTheme.typography.bodyLarge)
            }
        }
        Progress(state.wait)
        state.wait?.let {
            val resources = LocalResources.current
            val seconds = ((it.inWholeMilliseconds + 999) / 1000).toInt()
            Text(
                (if (seconds <= 90) resources.getQuantityString(R.plurals.patch_ask_seconds, seconds, seconds)
                else resources.getQuantityString(R.plurals.patch_ask_minutes, (seconds + 30) / 60, (seconds + 30) / 60)) +
                    " " + stringResource(R.string.patch_leave),
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        WayOut(state.replaces, doors)
    }

/** Fills up until we ask again. While we are asking there is nothing to measure, so then it only moves. */
@Composable
private fun Progress(wait: Duration?) {
    if (wait == null) return LinearWavyProgressIndicator(Modifier.fillMaxWidth().clearAndSetSemantics {})
    val done = remember(wait) { Animatable(0f) }
    LaunchedEffect(wait) { done.animateTo(1f, tween(wait.inWholeMilliseconds.toInt(), easing = LinearEasing)) }
    LinearWavyProgressIndicator({ done.value }, Modifier.fillMaxWidth().clearAndSetSemantics {})
}

/** No patch can be made here, or not now. */
@Composable
fun NotCoveredScreen(replaces: Boolean, doors: PatchDoors) =
    PicturePage(doors.settings, picture = { LaserScan(step = null) }) {
        Text(
            stringResource(R.string.patch_not_covered), Modifier.semantics { heading() },
            style = MaterialTheme.typography.headlineMediumEmphasized,
        )
        Text(stringResource(R.string.patch_not_covered_why), style = MaterialTheme.typography.bodyLarge)
        Text(stringResource(R.string.patch_not_covered_still), style = MaterialTheme.typography.bodyLarge)
        if (replaces) Button(doors.keepOld) { Text(stringResource(R.string.patch_keep_old)) }
        else Button(doors.forget) { Text(stringResource(R.string.patch_another_spot)) }
    }

@Composable
fun FailedScreen(error: ApiError, replaces: Boolean, doors: PatchDoors) =
    PicturePage(doors.settings, picture = { LaserScan(step = null) }) {
        Failure(error, doors.retry)
        WayOut(replaces, doors)
    }

/** Back to the old patch if there is one. Otherwise the pin goes, and the search begins again. */
@Composable
fun WayOut(replaces: Boolean, doors: PatchDoors) =
    if (replaces) OutlinedButton(doors.keepOld) { Text(stringResource(R.string.patch_keep_old)) }
    else OutlinedButton(doors.forget) { Text(stringResource(R.string.patch_start_again)) }

@Composable
private fun PicturePage(onSettings: () -> Unit, picture: @Composable () -> Unit, words: @Composable ColumnScope.() -> Unit) =
    PatchPage(onSettings) { room ->
        if (room.isWide) {
            Row(horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).fillMaxHeight().padding(16.dp), Arrangement.Center) { picture() }
                Column(
                    Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(end = 24.dp, bottom = 24.dp),
                    Arrangement.spacedBy(16.dp), content = words,
                )
            }
        } else {
            Column(
                Modifier.widthIn(max = 640.dp).verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
                Arrangement.spacedBy(16.dp),
            ) {
                Column(Modifier.fillMaxWidth().modelHeight(room.height * 0.5f)) { picture() }
                words()
            }
        }
    }

/**
 * How it is done, on the invented garden: a plane sends a fan of laser light down, and points come back. Then, for a
 * patch, somebody stands in the garden and looks all the way round. Complete and still without a [step], and when
 * animations are off.
 */
@Composable
private fun LaserScan(step: PatchState.Step?) {
    val cloud by produceState<Cloud?>(null) { value = withContext(Dispatchers.Default) { Cloud(exampleGarden()) } }
    val still = step == null || animationsAreOff()
    val progress = remember(step) { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(step, still) {
        if (!still) progress.animateTo(1f, infiniteRepeatable(tween(PASS_MS, easing = LinearEasing), RepeatMode.Restart))
    }
    val low = MaterialTheme.colorScheme.outline
    val high = MaterialTheme.colorScheme.primary
    val light = MaterialTheme.colorScheme.tertiary
    val plane = painterResource(R.drawable.ic_patch_plane)
    Column(Modifier.clearAndSetSemantics {}) {
        Canvas(Modifier.weight(1f).fillMaxWidth()) {
            val shown = cloud ?: return@Canvas
            val view = Cloud.View(size.width, size.height)
            val part = (progress.value * (1 + PAUSE)).coerceAtMost(1f)
            val row = if (step == PatchState.Step.Scan) (part * shown.rows).toInt() else shown.rows
            // What is still to come is there already, but faint, or half of the picture would be missing for most of a pass.
            if (row < shown.rows) low.copy(alpha = 0.3f).let { points(shown, view, shown.rows, it, it) }
            points(shown, view, row, low, high)
            if (still) return@Canvas
            if (step == PatchState.Step.Patch) return@Canvas looks(shown, view, part, light)
            if (row < shown.rows) {
                val line = shown.line(row, view)
                val above = Offset(size.width / 2, line.first().y - size.height * 0.24f)
                drawPath(
                    Path().apply {
                        moveTo(above.x, above.y)
                        for (at in line) lineTo(at.x, at.y)
                        close()
                    },
                    light.copy(alpha = 0.25f),
                )
                for ((one, other) in line.zipWithNext()) drawLine(light, one, other, 2.dp.toPx(), StrokeCap.Round)
                val side = 40.dp.toPx()
                translate(above.x - side / 2, above.y - side / 2) {
                    rotate(180f, Offset(side / 2, side / 2)) {
                        with(plane) { draw(Size(side, side), colorFilter = ColorFilter.tint(light)) }
                    }
                }
            }
        }
        Text(
            stringResource(R.string.patch_drawing), Modifier.align(Alignment.CenterHorizontally),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private fun DrawScope.points(cloud: Cloud, view: Cloud.View, rows: Int, low: Color, high: Color) {
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeWidth = view.perMetre * 0.5f
        strokeCap = Paint.Cap.ROUND
    }
    drawIntoCanvas {
        for (level in 0 until Cloud.LEVELS) {
            paint.color = lerp(low, high, level / (Cloud.LEVELS - 1f)).toArgb()
            it.nativeCanvas.drawPoints(cloud.placed(level, view), 0, cloud.count(level, rows) * 2, paint)
        }
    }
}

/** From the pin to the first thing in the way, all round. */
private fun DrawScope.looks(cloud: Cloud, view: Cloud.View, part: Float, light: Color) {
    val eye = view.at(cloud.pin, cloud.height(cloud.pin) + 1.5f)
    for (n in 0 until (part * LOOKS).toInt()) {
        val end = cloud.firstInTheWay(2 * PI * n / LOOKS)
        val at = view.at(end, cloud.height(end) * 0.6f)
        drawLine(light.copy(alpha = 0.55f), eye, at, 1.5.dp.toPx(), StrokeCap.Round)
        drawCircle(light, 2.5.dp.toPx(), at)
    }
    drawCircle(light, 6.dp.toPx(), eye)
}

/** The points that a laser would have measured, in the order it met them, sorted by how high they are. */
private class Cloud(private val scan: Scan) {
    val rows = scan.surface.height
    val pin = scan.pin
    private val spots: List<List<Spot>>
    private val untilRow: Array<IntArray>
    private var cached: Pair<View, List<FloatArray>>? = null

    init {
        val all = List(LEVELS) { mutableListOf<Spot>() }
        untilRow = Array(LEVELS) { IntArray(rows + 1) }
        for (row in 0 until rows) {
            // Every second cell, half a step along in every second row, as a swinging mirror leaves them.
            for (col in row % 2 until scan.surface.width step 2) {
                val spot = Spot((col + 0.5) * scan.surface.cellM, (row + 0.5) * scan.surface.cellM)
                all[(height(spot) / 9f * LEVELS).toInt().coerceIn(0, LEVELS - 1)] += spot
            }
            for (level in all.indices) untilRow[level][row + 1] = all[level].size
        }
        spots = all
    }

    fun height(spot: Spot): Float = scan.surface.at(spot).let { if (it.isNaN()) 0f else it }
    fun count(level: Int, rows: Int) = untilRow[level][rows]

    fun placed(level: Int, view: View): FloatArray {
        val ready = cached?.takeIf { it.first == view }?.second ?: spots.map { those ->
            FloatArray(those.size * 2).also { out ->
                for ((n, spot) in those.withIndex()) view.at(spot, height(spot)).let {
                    out[n * 2] = it.x
                    out[n * 2 + 1] = it.y
                }
            }
        }.also { cached = view to it }
        return ready[level]
    }

    fun line(row: Int, view: View): List<Offset> = (0 until scan.surface.width step 2).map { col ->
        Spot((col + 0.5) * scan.surface.cellM, (row + 0.5) * scan.surface.cellM).let { view.at(it, height(it)) }
    }

    fun firstInTheWay(bearing: Double): Spot {
        val eye = height(pin) + 1.5f
        return generateSequence(1.0) { it + 0.5 }.map { pin.moved(it * sin(bearing), it * cos(bearing)) }
            .first { height(it) > eye || scan.roomAround(it) < 1.0 }
    }

    /** The same tilt as the model has. */
    data class View(val width: Float, val height: Float) {
        val perMetre = minOf(width / SIDE_M, height / (SIDE_M + HEADROOM_M))
        fun at(spot: Spot, up: Float) = Offset(
            width / 2 + (spot.rightM.toFloat() - SIDE_M / 2) * perMetre,
            height - (SIDE_M - spot.downM.toFloat() + up * 0.55f) * perMetre,
        )
    }

    companion object {
        const val LEVELS = 7
        const val SIDE_M = 56f
        const val HEADROOM_M = 9f
    }
}

private const val PASS_MS = 9_000

/** Share of a pass for which the finished picture stays. */
private const val PAUSE = 0.25f
private const val LOOKS = 90
