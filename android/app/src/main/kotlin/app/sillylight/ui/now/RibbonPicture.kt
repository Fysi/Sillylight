@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.now

import android.content.res.Resources
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.toPath
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.CacheDrawScope
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.graphics.shapes.Morph
import app.sillylight.R
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Range
import app.sillylight.core.now.DayLine
import app.sillylight.core.now.RAIN_ON_STRIP
import app.sillylight.core.now.stripColour
import app.sillylight.core.sky.skyPalette
import app.sillylight.core.sky.sunPosition
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.sky.toColor
import kotlin.math.abs
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant

/** So that no bar or label is cut by the round corners, and the marker fits at both ends. */
internal val RIBBON_INSET = 20.dp
private val TEMPERATURES = 60.dp
private val RAIN = 60.dp
private val GAP = 8.dp

private val dayStyle @Composable get() = MaterialTheme.typography.labelLargeEmphasized.copy(color = Color.White)
private val numberStyle @Composable get() = MaterialTheme.typography.labelLargeEmphasized.copy(color = Color.White)
private val hourStyle @Composable get() = MaterialTheme.typography.labelMedium.copy(color = Color.White)

/** The lanes stay, and the words between them take the room they need at the user's text size. */
@Composable
internal fun ribbonHeight(): Dp = with(LocalDensity.current) {
    TEMPERATURES + RAIN + GAP * 3 + dayStyle.lineHeight.toDp() + numberStyle.lineHeight.toDp() * 3 + hourStyle.lineHeight.toDp()
}

/** Where things are, from top to bottom: days, the highest number, the line, the lowest number, rain, hours. */
private class Lanes(size: Size, density: Density, private val line: DayLine, day: TextStyle, number: TextStyle, hour: TextStyle) {
    private val inset = with(density) { RIBBON_INSET.toPx() }
    private val width = size.width - 2 * inset
    private val gap = with(density) { GAP.toPx() }
    val numberHeight = with(density) { number.lineHeight.toPx() }

    val days = gap
    val belowDays = days + with(density) { day.lineHeight.toPx() }
    private val temperatures = belowDays + numberHeight
    private val temperatureHeight = with(density) { TEMPERATURES.toPx() }
    val temperatureMiddle = temperatures + temperatureHeight / 2
    val hours = size.height - gap - with(density) { hour.lineHeight.toPx() }
    val rainBottom = hours - gap / 2
    private val rainHeight = with(density) { RAIN.toPx() }

    private val ranges = line.hours.mapNotNull { it.tempC }
    private val middle = if (ranges.isEmpty()) 0.0 else (ranges.minOf { it.p10 } + ranges.maxOf { it.p90 }) / 2

    /** At least this many degrees from top to bottom, so that a day without weather looks like one. */
    private val span = if (ranges.isEmpty()) 1.0 else (ranges.maxOf { it.p90 } - ranges.minOf { it.p10 }).coerceAtLeast(6.0)

    fun x(at: Instant) = inset + width * line.fraction(at)
    fun y(degrees: Double) = temperatureMiddle - (temperatureHeight * (degrees - middle) / span).toFloat()
    fun rain(percent: Int) = rainBottom - rainHeight * percent / 100
    val rainMiddle = rainBottom - rainHeight / 2

    fun hoursTo(at: Instant): Float = ((at - line.from) / 1.hours).toFloat()

    /** Half way down where the temperature is not known. */
    fun temperatureAt(at: Instant): Float {
        val before = line.hour(at)?.tempC?.p50 ?: return temperatureMiddle
        val after = line.hour(at + 1.hours)?.tempC?.p50 ?: before
        return y(before + (after - before) * (hoursTo(at) % 1))
    }
}

/** Everything that stays where it is. */
@Composable
internal fun RibbonPicture(hand: DayHand) {
    val line = hand.line
    val measurer = rememberTextMeasurer(cacheSize = 32)
    val resources = LocalResources.current
    val (dayStyle, numberStyle, hourStyle) = Triple(dayStyle, numberStyle, hourStyle)
    val days = line.stops.groupBy { hand.times.date(it) }.values.map { it.first() to resources.day(hand.times.day(it.first(), line.now)) }
    val clocks = line.stops.drop(1).map { it to hand.times.clock(it) }
    val unknown = stringResource(R.string.unknown)
    Spacer(
        Modifier.fillMaxSize().drawWithCache {
            val lanes = Lanes(size, this, line, dayStyle, numberStyle, hourStyle)
            val sky = skyThrough(line, lanes)
            val stars = starsIn(line, lanes)
            val runs = line.hours.filter { it.tempC != null }.inRuns()
            val likely = runs.map { run -> bandPath(run, lanes, { it.p90 }, { it.p10 }) }
            val likelier = runs.map { run -> bandPath(run, lanes, { it.p75 }, { it.p25 }) }
            val middles = runs.map { run -> linePath(run, lanes) }
            val bars = line.hours.mapNotNull { hour -> hour.rainPct?.let { barPath(lanes, hour.at, it) } }
            val words = Words(this, measurer, resources, lanes, line)
            val placed = words.days(days, dayStyle) + words.hours(clocks, hourStyle) { hand.times.hour(it) } + words.gaps(unknown, hourStyle)
            // Deeper at the top, as the sky is.
            val depth = Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.40f), Color.Transparent))
            onDrawBehind {
                drawRect(sky)
                drawRect(depth)
                for (star in stars) drawCircle(Color.White, 0.8.dp.toPx(), star, alpha = 0.7f)
                for (path in likely) drawPath(path, Color.White, alpha = 0.16f)
                for (path in likelier) drawPath(path, Color.White, alpha = 0.22f)
                for (path in middles) drawPath(path, Color.White, style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                for (path in bars) drawPath(path, RAIN_ON_STRIP.toColor())
                for ((midnight, _) in days.drop(1)) {
                    drawLine(Color.White, Offset(lanes.x(midnight), 0f), Offset(lanes.x(midnight), size.height), 1.dp.toPx(), alpha = 0.35f)
                }
                // What has gone of this hour.
                drawRect(Color.Black, size = Size(lanes.x(line.now), size.height), alpha = 0.3f)
                for ((text, where) in placed) drawText(text, topLeft = where)
            }
        },
    )
}

private fun skyThrough(line: DayLine, lanes: Lanes): Brush {
    val times = generateSequence(line.from) { it + 20.minutes }.takeWhile { it <= line.to }.toList()
    val colours = times.map { stripColour(line.cell, it, line.hour(it)?.cloudPct?.p50?.div(100)).toColor() }
    return Brush.horizontalGradient(
        *Array(times.size) { line.fraction(times[it]) to colours[it] }, startX = lanes.x(line.from), endX = lanes.x(line.to),
    )
}

/** On clear nights, so that night is more than a colour. Where each of them stands means nothing. */
private fun starsIn(line: DayLine, lanes: Lanes): List<Offset> = line.hours.flatMapIndexed { n, hour ->
    val dark = sunPosition(line.cell.lat, line.cell.lon, hour.at + 30.minutes).altitude < -9
    val clear = hour.cloudPct?.let { it.p50 < 60 } == true
    if (!dark || !clear) return@flatMapIndexed emptyList()
    List(2) { k ->
        val (across, down) = (n * 0.618 + k * 0.37) % 1.0 to (n * 0.414 + k * 0.53) % 1.0
        val left = lanes.x(hour.at)
        Offset(left + ((lanes.x(hour.at + 1.hours) - left) * across).toFloat(), lanes.belowDays + ((lanes.hours - lanes.belowDays) * down).toFloat())
    }
}

/** Hours that follow each other. A gap in the forecast is a gap in the line. */
private fun List<Hour>.inRuns(): List<List<Hour>> = fold(mutableListOf<MutableList<Hour>>()) { runs, hour ->
    if (runs.lastOrNull()?.last()?.at == hour.at - 1.hours) runs.last() += hour else runs += mutableListOf(hour)
    runs
}

private fun linePath(run: List<Hour>, lanes: Lanes) = Path().apply {
    run.forEachIndexed { n, hour -> (lanes.x(hour.at) to lanes.y(hour.tempC!!.p50)).let { (x, y) -> if (n == 0) moveTo(x, y) else lineTo(x, y) } }
}

private fun bandPath(run: List<Hour>, lanes: Lanes, top: (Range) -> Double, bottom: (Range) -> Double) = Path().apply {
    run.forEachIndexed { n, hour -> (lanes.x(hour.at) to lanes.y(top(hour.tempC!!))).let { (x, y) -> if (n == 0) moveTo(x, y) else lineTo(x, y) } }
    for (hour in run.asReversed()) lineTo(lanes.x(hour.at), lanes.y(bottom(hour.tempC!!)))
    close()
}

private fun CacheDrawScope.barPath(lanes: Lanes, at: Instant, percent: Int) = Path().apply {
    val half = 1.dp.toPx()
    val (left, right) = lanes.x(at) + half to lanes.x(at + 1.hours) - half
    // A chance of nothing still leaves a mark, or it would look like a gap.
    val top = lanes.rain(percent).coerceAtMost(lanes.rainBottom - 2 * half)
    val corner = CornerRadius(minOf(4.dp.toPx(), (right - left) / 2, lanes.rainBottom - top))
    addRoundRect(RoundRect(Rect(left, top, right, lanes.rainBottom), topLeft = corner, topRight = corner))
}

/** Which words to write on the picture, and where. Those without room are left out: the numbers above say them all. */
private class Words(
    private val scope: CacheDrawScope,
    private val measurer: TextMeasurer,
    private val resources: Resources,
    private val lanes: Lanes,
    private val line: DayLine,
) {
    private val edge = with(scope) { 8.dp.toPx() }

    private fun TextLayoutResult.centredOn(x: Float, top: Float) =
        this to Offset((x - size.width / 2).coerceIn(edge, (scope.size.width - edge - size.width).coerceAtLeast(edge)), top)

    fun days(days: List<Pair<Instant, String>>, style: TextStyle) = days.mapIndexedNotNull { n, (from, name) ->
        val text = measurer.measure(name, style)
        val left = lanes.x(from) + edge
        val end = days.getOrNull(n + 1)?.let { lanes.x(it.first) } ?: scope.size.width
        if (left + text.size.width > end) null else text to Offset(left, lanes.days)
    }

    fun hours(clocks: List<Pair<Instant, String>>, style: TextStyle, hourOf: (Instant) -> Int): List<Pair<TextLayoutResult, Offset>> {
        val texts = clocks.map { (at, clock) -> Triple(at, hourOf(at), measurer.measure(clock, style)) }
        val widest = texts.maxOfOrNull { it.third.size.width } ?: return emptyList()
        val oneHour = lanes.x(line.from + 1.hours) - lanes.x(line.from)
        val every = listOf(3, 6, 12, 24).first { it == 24 || it * oneHour > widest + 2 * edge }
        return texts.filter { (at, hour, text) ->
            hour % every == 0 && lanes.x(at) - text.size.width / 2 >= edge && lanes.x(at) + text.size.width / 2 <= scope.size.width - edge
        }.map { (at, _, text) -> text.centredOn(lanes.x(at), lanes.hours) }
    }

    /** The warmest, the coldest and the likeliest rain. The finger gets the rest. */
    fun numbers(style: TextStyle): List<Pair<TextLayoutResult, Offset>> = buildList {
        val known = line.hours.filter { it.tempC != null }
        val (warmest, coldest) = known.maxByOrNull { it.tempC!!.p50 } to known.minByOrNull { it.tempC!!.p50 }
        warmest?.let { add(measurer.measure("${it.tempC.middle}°", style).centredOn(lanes.x(it.at), lanes.y(it.tempC!!.p90) - lanes.numberHeight)) }
        if (coldest?.tempC.middle != warmest?.tempC.middle) {
            coldest?.let { add(measurer.measure("${it.tempC.middle}°", style).centredOn(lanes.x(it.at), lanes.y(it.tempC!!.p10))) }
        }
        line.hours.filter { it.rainPct != null }.maxByOrNull { it.rainPct!! }?.let {
            val text = measurer.measure(resources.getString(R.string.now_ribbon_peak, it.rainPct), style)
            // A gap has a word of its own, so this one keeps to its side of it.
            val gap = missing { hour -> hour.rainPct != null }.lastOrNull { (_, end) -> end <= it.at }?.let { (_, end) -> lanes.x(end) } ?: 0f
            val middle = lanes.x(it.at + 30.minutes).coerceAtLeast(gap + text.size.width / 2)
            add(text.centredOn(middle, lanes.rain(it.rainPct!!) - lanes.numberHeight))
        }
    }

    /** Where hours are missing, or have no number. */
    fun gaps(unknown: String, style: TextStyle): List<Pair<TextLayoutResult, Offset>> {
        val word = measurer.measure(unknown, style)
        fun inLane(middle: Float, isKnown: (Hour) -> Boolean) = missing(isKnown).map { (from, to) ->
            val fits = lanes.x(to) - lanes.x(from) >= word.size.width
            val text = if (fits) word else measurer.measure("?", style)
            text.centredOn((lanes.x(from) + lanes.x(to)) / 2, middle - text.size.height / 2)
        }
        return inLane(lanes.temperatureMiddle) { it.tempC != null } + inLane(lanes.rainMiddle) { it.rainPct != null }
    }

    private fun missing(isKnown: (Hour) -> Boolean): List<Pair<Instant, Instant>> {
        val starts = generateSequence(line.from) { it + 1.hours }.takeWhile { it < line.to }.filterNot { line.hour(it)?.let(isKnown) == true }
        return starts.fold(emptyList()) { runs, at ->
            if (runs.lastOrNull()?.second == at) runs.dropLast(1) + (runs.last().first to at + 1.hours) else runs + (at to at + 1.hours)
        }
    }
}

/** A sun by day and a moon by night, rolling along the temperature. */
@Composable
internal fun RibbonMarker(hand: DayHand, grown: Boolean) {
    val (dayStyle, numberStyle, hourStyle) = Triple(dayStyle, numberStyle, hourStyle)
    val measurer = rememberTextMeasurer()
    val resources = LocalResources.current
    val grow by animateFloatAsState(if (grown) 1.3f else 1f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "marker")
    val shape = remember { Morph(MaterialShapes.Circle, MaterialShapes.Sunny) }
    Spacer(
        Modifier.fillMaxSize().drawWithCache {
            val lanes = Lanes(size, this, hand.line, dayStyle, numberStyle, hourStyle)
            val numbers = Words(this, measurer, resources, lanes, hand.line).numbers(numberStyle)
            val path = Path()
            onDrawBehind {
                val at = hand.at
                val sky = hand.sky
                val centre = Offset(lanes.x(at), lanes.temperatureAt(at))
                for ((text, where) in numbers) {
                    // Makes way for the marker and its line. The marker's own numbers are elsewhere, and larger.
                    val away = abs(where.x + text.size.width / 2 - centre.x) - text.size.width / 2
                    val beside = abs(where.y + text.size.height / 2 - centre.y) < text.size.height / 2 + MARKER.toPx() / 2
                    drawText(text, topLeft = where, alpha = (away / 8.dp.toPx() - if (beside) 2f else 0f).coerceIn(0f, 1f))
                }
                drawLine(Color.White, centre.copy(y = lanes.belowDays), centre.copy(y = lanes.rainBottom), 2.dp.toPx())
                val day = ((sky.sun.altitude + 6) / 6).coerceIn(0.0, 1.0).toFloat()
                shape.toPath(day, path)
                val across = MARKER.toPx() * grow
                withTransform({
                    translate(centre.x - across / 2, centre.y - across / 2)
                    rotate(ROLL * lanes.hoursTo(at), Offset(across / 2, across / 2))
                    scale(across, across, Offset.Zero)
                }) {
                    drawPath(path, lerp(MOON, skyPalette(sky).sun.toColor(), day))
                }
            }
        },
    )
}

private val MARKER = 34.dp
private val MOON = Color(0xFFF1EFE4)

/** Degrees that it turns in an hour. */
private const val ROLL = 24f
