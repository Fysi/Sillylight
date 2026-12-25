package app.sillylight.ui.receipts

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.ToggleButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.onVisibilityChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import app.sillylight.R
import app.sillylight.core.api.Bin
import app.sillylight.core.api.RainEvent
import app.sillylight.core.api.Reliability
import app.sillylight.core.receipts.ENOUGH_DAYS
import app.sillylight.core.receipts.best
import app.sillylight.core.receipts.happenedPct
import app.sillylight.core.receipts.hasEnoughDays
import app.sillylight.core.receipts.nearestTo
import app.sillylight.core.receipts.probably
import app.sillylight.ui.common.Heading
import kotlin.math.roundToInt

/** Whether 70% means 70%, everywhere together. Live and replayed days are never added up. */
@Composable
fun Everywhere(region: List<Reliability>, saidAlready: RainEvent?) {
    val best = region.best() ?: return
    var replayed by rememberSaveable { mutableStateOf(best.replayed) }
    // The live record can appear or disappear while this is open.
    val part = region.find { it.replayed == replayed } ?: best
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Heading(stringResource(R.string.receipts_region))
        if (region.size > 1) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (one in region.sortedBy { it.replayed }) {
                    ToggleButton(one == part, { replayed = one.replayed }, Modifier.semantics { role = Role.RadioButton }) {
                        Text(stringResource(if (one.replayed) R.string.receipts_replayed else R.string.receipts_live))
                    }
                }
            }
        }
        if (part.replayed) Text(stringResource(R.string.receipts_replayed_about), style = MaterialTheme.typography.bodyMedium)
        if (part.event != saidAlready) {
            Text(pluralStringResource(R.plurals.receipts_region_rain, part.event.periodH, part.event.millimetres, part.event.periodH), style = MaterialTheme.typography.bodyMedium)
        }
        if (part.hasEnoughDays) WithPercentages(part) else OnlyCounts(part)
        if (part.undecided > 0) {
            Text(pluralStringResource(R.plurals.receipts_undecided, part.undecided, part.undecided), style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** Too few days for a chart: it would show luck. */
@Composable
private fun OnlyCounts(part: Reliability) {
    Text(pluralStringResource(R.plurals.receipts_too_few, part.days, part.days, ENOUGH_DAYS), style = MaterialTheme.typography.bodyLarge)
    for (bin in part.bins) Text(counted(bin), style = MaterialTheme.typography.bodyLarge)
}

@Composable
private fun counted(bin: Bin) =
    pluralStringResource(R.plurals.receipts_bin, bin.happened, bin.saidPct.roundToInt(), bin.happened, bin.of)

@Composable
private fun WithPercentages(part: Reliability) {
    Text(stringResource(R.string.receipts_region_question), style = MaterialTheme.typography.headlineMediumEmphasized)
    part.nearestTo(70.0)?.let { bin ->
        Text(
            counted(bin) + " " + stringResource(R.string.receipts_bin_pct, bin.happenedPct!!.roundToInt()),
            style = MaterialTheme.typography.bodyLarge,
        )
    }
    val settling = remember(part) { Animatable(0f) }
    val spring = MaterialTheme.motionScheme.slowSpatialSpec<Float>()
    var inSight by remember { mutableStateOf(false) }
    if (inSight) LaunchedEffect(part) { settling.animateTo(1f, spring) }
    Surface(
        Modifier.fillMaxWidth().onVisibilityChanged(minFractionVisible = 0.4f) { inSight = it },
        shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column(Modifier.padding(20.dp), Arrangement.spacedBy(if (isLarge()) 16.dp else 0.dp)) {
            val bins = part.bins.filter { it.of > 0 }
            val sides = sides(bins)
            if (!isLarge()) Names()
            for (bin in bins) BinRow(part, bin, sides) { settling.value }
            Scale(sides)
            Key()
        }
    }
    Text(pluralStringResource(R.plurals.receipts_days, part.days, part.days), style = MaterialTheme.typography.bodyMedium)
    val skill = part.skillPct
    Text(
        when {
            skill == null -> stringResource(R.string.receipts_skill_unknown)
            skill.roundToInt() > 0 -> stringResource(R.string.receipts_skill, skill.roundToInt())
            skill.roundToInt() < 0 -> stringResource(R.string.receipts_skill_negative, -skill.roundToInt())
            else -> stringResource(R.string.receipts_skill_none)
        },
        style = MaterialTheme.typography.bodyLarge,
    )
}

/** The room beside the plots: the same in every row, or their scales would not line up. */
private class Sides(val said: Dp, val counted: Dp)

@Composable
private fun sides(bins: List<Bin>): Sides {
    if (isLarge()) return Sides(0.dp, 0.dp) // The numbers stand above the plots.
    val measurer = rememberTextMeasurer()
    @Composable
    fun widest(texts: List<String>, style: TextStyle): Dp {
        val pixels = texts.maxOfOrNull { measurer.measure(it, style).size.width } ?: 0
        return with(LocalDensity.current) { pixels.toDp() } + 9.dp
    }
    return Sides(
        widest(bins.map { stringResource(R.string.percent, it.saidPct.roundToInt()) }, saidStyle()),
        widest(bins.map { stringResource(R.string.receipts_of, it.happened, it.of) }, countedStyle()),
    )
}

@Composable
private fun saidStyle() = MaterialTheme.typography.titleMedium.copy(fontFeatureSettings = "tnum")

@Composable
private fun countedStyle() = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum")

@Composable
private fun isLarge() = LocalDensity.current.fontScale > 1.3f

@Composable
private fun Names() = Row(Modifier.fillMaxWidth().clearAndSetSemantics {}, Arrangement.SpaceBetween) {
    for (name in listOf(R.string.receipts_we_said, R.string.receipts_it_rained)) {
        Text(stringResource(name), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A line of the chart and of the table at once: TalkBack reads it as a sentence. */
@Composable
private fun BinRow(part: Reliability, bin: Bin, sides: Sides, settled: () -> Float) {
    val happened = bin.happenedPct!!
    val range = part.probably(bin)!!
    val sentence = counted(bin) + " " + stringResource(R.string.receipts_bin_pct, happened.roundToInt()) + " " +
        stringResource(R.string.receipts_bin_range, range.start.roundToInt(), range.endInclusive.roundToInt())
    val ink = MaterialTheme.colorScheme.onSurface
    val colour = MaterialTheme.colorScheme.primary
    val grid = MaterialTheme.colorScheme.outlineVariant
    val surface = MaterialTheme.colorScheme.surfaceContainer

    @Composable
    fun Plot(modifier: Modifier) = Canvas(modifier.height(44.dp)) {
        for (pct in listOf(0, 50, 100)) drawLine(grid, Offset(at(pct.toDouble()), 0f), Offset(at(pct.toDouble()), size.height), 1.dp.toPx())
        val now = settled()
        // It starts where we said it would be, and goes to where it was.
        fun moved(pct: Double) = at(lerp(bin.saidPct.toFloat(), pct.toFloat(), now).toDouble().coerceIn(0.0, 100.0))
        drawBand(colour, moved(range.start), moved(range.endInclusive))
        drawSaid(ink, at(bin.saidPct))
        drawHappened(colour, moved(happened), ring = surface)
    }

    @Composable
    fun Said(modifier: Modifier = Modifier) =
        Text(stringResource(R.string.percent, bin.saidPct.roundToInt()), modifier, style = saidStyle())

    @Composable
    fun Counted() = Text(stringResource(R.string.receipts_of, bin.happened, bin.of), style = countedStyle())
    Column(Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = sentence }) {
        if (isLarge()) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                Said()
                Counted()
            }
            Plot(Modifier.fillMaxWidth())
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Said(Modifier.width(sides.said))
                Plot(Modifier.weight(1f))
                Box(Modifier.width(sides.counted), Alignment.CenterEnd) { Counted() }
            }
        }
    }
}

/** Where a percentage is, with room for half a dot at both ends. */
private fun DrawScope.at(pct: Double): Float = DOT.toPx() + (size.width - 2 * DOT.toPx()) * (pct / 100).toFloat()

private fun DrawScope.drawBand(colour: Color, from: Float, to: Float) {
    val high = 14.dp.toPx()
    drawRoundRect(colour, Offset(from, (size.height - high) / 2), Size(to - from, high), CornerRadius(high / 2), alpha = 0.28f)
}

private fun DrawScope.drawSaid(ink: Color, x: Float) =
    drawLine(ink, Offset(x, size.height * 0.14f), Offset(x, size.height * 0.86f), 3.dp.toPx(), StrokeCap.Round)

/** The ring keeps the dot apart from the line behind it. */
private fun DrawScope.drawHappened(colour: Color, x: Float, ring: Color) {
    drawCircle(ring, DOT.toPx() + 2.dp.toPx(), Offset(x, size.height / 2))
    drawCircle(colour, DOT.toPx(), Offset(x, size.height / 2))
}

@Composable
private fun Scale(sides: Sides) = Box(
    Modifier.fillMaxWidth().padding(start = sides.said, end = sides.counted).clearAndSetSemantics {},
) {
    for ((pct, place) in listOf(0 to Alignment.CenterStart, 50 to Alignment.Center, 100 to Alignment.CenterEnd)) {
        Text(stringResource(R.string.percent, pct), Modifier.align(place), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** The marks differ in shape, so that nobody needs their colours. */
@Composable
private fun Key() = Column(Modifier.padding(top = 8.dp), Arrangement.spacedBy(4.dp)) {
    val ink = MaterialTheme.colorScheme.onSurface
    val colour = MaterialTheme.colorScheme.primary
    val surface = MaterialTheme.colorScheme.surfaceContainer
    val marks = listOf<Pair<Int, DrawScope.() -> Unit>>(
        R.string.receipts_key_said to { drawSaid(ink, size.width / 2) },
        R.string.receipts_key_happened to { drawHappened(colour, size.width / 2, ring = surface) },
        R.string.receipts_key_range to { drawBand(colour, 0f, size.width) },
    )
    for ((words, mark) in marks) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Canvas(Modifier.size(28.dp)) { mark() }
            Text(stringResource(words), style = MaterialTheme.typography.bodySmall)
        }
    }
}

private val DOT = 7.dp
