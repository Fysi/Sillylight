package app.sillylight.ui.receipts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import app.sillylight.R
import app.sillylight.core.api.Check
import app.sillylight.core.api.MeasuredBy
import app.sillylight.core.api.RainEvent
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.core.receipts.Outcome
import app.sillylight.core.receipts.SmallPrint
import app.sillylight.core.receipts.isMoreThanForecast
import app.sillylight.core.receipts.missed
import app.sillylight.core.receipts.outcome
import app.sillylight.core.receipts.worst
import app.sillylight.core.time.DayLabel
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words
import app.sillylight.ui.sky.toColor
import java.math.BigDecimal

/** The last fortnight as a till receipt: what we said and what happened, the worst miss first and largest. */
@Composable
fun Bill(shown: Screen.Shown<Receipts>, place: String, times: LocalTimes) {
    val receipts = shown.value
    val checks = receipts.here
    TillPaper(narrow = isNarrow()) {
        Head(place, checks)
        DashedLine()
        if (checks.isEmpty()) {
            Loud(stringResource(R.string.receipts_none))
            Text(stringResource(R.string.receipts_none_about), style = printed(MaterialTheme.typography.bodyMedium))
            Text(stringResource(R.string.receipts_none_when), style = printed(MaterialTheme.typography.bodyMedium))
            return@TillPaper
        }
        // The server's sentence says "yesterday". A miss is never hidden, so in an old copy it is said again with its date.
        val worst = if (times.stillToday(shown.at, shown.now)) receipts.worstMiss?.words else checks.worst()?.let {
            stringResource(if (it.replayed) R.string.receipts_worst_replayed else R.string.receipts_worst, dated(it), it.saidPct, outcome(it))
        }
        worst?.let {
            Loud(it)
            DashedLine()
        }
        val print = SmallPrint(checks, times)
        val (replayed, live) = checks.partition { it.replayed }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Columns()
            for (check in live) Line(check, print, times)
        }
        if (replayed.isNotEmpty()) {
            if (live.isNotEmpty()) DashedLine()
            Text(stringResource(R.string.receipts_replayed), style = printed(MaterialTheme.typography.titleSmallEmphasized))
            Text(stringResource(R.string.receipts_replayed_about), style = printed(MaterialTheme.typography.bodySmall), color = LocalPaper.current.faint.toColor())
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { for (check in replayed) Line(check, print, times) }
        }
        receipts.score?.let {
            DashedLine(double = true)
            Text(stringResource(R.string.receipts_total).uppercase(), style = printed(MaterialTheme.typography.titleMediumEmphasized))
            Text(it.words, style = printed(MaterialTheme.typography.bodyLargeEmphasized))
        }
        DashedLine()
        Footnotes(checks, print, times)
        BarCode(checks.map { it.saidPct })
    }
}

@Composable
private fun printed(style: TextStyle) = style.copy(fontFamily = FontFamily.Monospace, letterSpacing = 0.em)

@Composable
private fun Head(place: String, checks: List<Check>) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
    @Composable
    fun Centred(text: String, style: TextStyle, modifier: Modifier = Modifier) =
        Text(text, modifier.fillMaxWidth(), style = printed(style), textAlign = TextAlign.Center)
    // What a shop has printed on its rolls beforehand, in its own colour. The rest is the record, and that is ink.
    val house = MaterialTheme.colorScheme.primary
    Centred(stringResource(R.string.app_name).uppercase(), MaterialTheme.typography.titleLargeEmphasized.copy(color = house))
    Spacer(Modifier.padding(top = 2.dp, bottom = 8.dp).fillMaxWidth().height(4.dp).background(house))
    Centred(stringResource(R.string.receipts_here), MaterialTheme.typography.bodyMedium, Modifier.semantics { heading() })
    Centred(place, MaterialTheme.typography.bodyMedium)
    if (checks.isEmpty()) return@Column
    val (first, last) = dated(checks.last()) to dated(checks.first())
    Centred(if (first == last) first else stringResource(R.string.receipts_dates, first, last), MaterialTheme.typography.bodyMedium)
}

/** The largest print whose longest word still fits on the paper. */
@Composable
private fun Loud(words: String) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val measurer = rememberTextMeasurer()
    val sizes = with(MaterialTheme.typography) { listOf(headlineMediumEmphasized, headlineSmallEmphasized, titleLargeEmphasized, titleMediumEmphasized) }
    val styles = sizes.map { printed(it).copy(fontWeight = FontWeight.Bold) }
    val fitting = styles.firstOrNull { style ->
        words.split(' ').all { measurer.measure(it, style).size.width <= constraints.maxWidth }
    }
    Text(words, style = (fitting ?: styles.last()).copy(lineBreak = LineBreak.Heading))
}

/** With large letters what happened goes under what we said, still in its own column. */
@Composable
private fun isNarrow(): Boolean = LocalDensity.current.fontScale > 1.3f

@Composable
private fun Columns() = Columns(
    stringResource(R.string.receipts_day).uppercase(),
    stringResource(R.string.receipts_said).uppercase(),
    stringResource(R.string.receipts_happened).uppercase(),
    printed(MaterialTheme.typography.labelLargeEmphasized),
)

/** TalkBack hears a sentence instead. */
@Composable
private fun Columns(day: String, said: String, happened: String, style: TextStyle) = Column(Modifier.clearAndSetSemantics {}) {
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Text(day, Modifier.weight(1f), style = style)
        if (isNarrow()) return@Row Text(said, style = style)
        Text(said, Modifier.width(SAID), style = style, textAlign = TextAlign.End)
        Text(happened, Modifier.weight(1.2f), style = style, textAlign = TextAlign.End)
    }
    if (isNarrow()) Text(happened, Modifier.fillMaxWidth(), style = style, textAlign = TextAlign.End)
}

@Composable
private fun dated(check: Check): String = LocalResources.current.day(DayLabel.OnDate(check.date))

@Composable
private fun outcome(check: Check): String = stringResource(
    when (check.outcome) {
        Outcome.Rained -> R.string.receipts_rained
        Outcome.StayedDry -> R.string.receipts_stayed_dry
        Outcome.NotMeasuredYet -> R.string.receipts_pending
        Outcome.CannotTell -> R.string.receipts_cannot_tell
    },
)

/** One day. A miss is printed in reverse, which shows without any colour. */
@Composable
private fun Line(check: Check, print: SmallPrint, times: LocalTimes) {
    val paper = LocalPaper.current
    val date = dated(check)
    val outcome = outcome(check)
    val odd = oddities(check, print, times)
    val spoken = listOfNotNull(
        stringResource(R.string.receipts_line, date, check.saidPct, outcome),
        stringResource(R.string.receipts_line_missed).takeIf { check.missed },
        odd,
    ).joinToString(" ")
    val known = check.outcome == Outcome.Rained || check.outcome == Outcome.StayedDry
    val ink = when {
        check.missed -> paper.paper
        known -> paper.ink
        else -> paper.faint
    }.toColor()
    val style = printed(if (check.missed) MaterialTheme.typography.bodyMediumEmphasized else MaterialTheme.typography.bodyMedium)
    CompositionLocalProvider(LocalContentColor provides ink) {
        Column(
            Modifier.fillMaxWidth()
                .then(if (check.missed) Modifier.background(paper.ink.toColor(), RoundedCornerShape(3.dp)).padding(horizontal = 6.dp, vertical = 3.dp) else Modifier)
                .semantics(mergeDescendants = true) { contentDescription = spoken },
        ) {
            Columns(date, stringResource(R.string.percent, check.saidPct), outcome, style)
            odd?.let { Text(it, Modifier.clearAndSetSemantics {}, style = printed(MaterialTheme.typography.bodySmall)) }
        }
    }
}

/** What was different about this day. Null for most, because the small print has it for all of them. */
@Composable
private fun oddities(check: Check, print: SmallPrint, times: LocalTimes): String? = listOfNotNull(
    print.measuredByIfOdd(check)?.let {
        when (it) {
            is MeasuredBy.Gauge -> stringResource(R.string.receipts_odd_gauge, it.name, it.distanceKm)
            MeasuredBy.Radar -> stringResource(R.string.receipts_odd_radar)
            MeasuredBy.Unknown -> stringResource(R.string.receipts_odd_unknown)
        }
    },
    print.hoursIfOdd(check)?.let { stringResource(R.string.receipts_odd_hours, times.clock(check.window.from), times.clock(check.window.to)) },
    print.rainIfOdd(check)?.let { stringResource(R.string.receipts_odd_rain, it.millimetres) },
).joinToString(", ").ifEmpty { null }

@Composable
private fun Footnotes(checks: List<Check>, print: SmallPrint, times: LocalTimes) {
    val usual = checks.firstOrNull { print.hoursIfOdd(it) == null }?.window
    val notes = listOfNotNull(
        print.rain?.let { stringResource(R.string.receipts_rain, it.millimetres) },
        stringResource(R.string.receipts_rain_more).takeIf { print.rain?.isMoreThanForecast == true },
        usual?.let {
            if (times.hour(it.from) == 0 && times.hour(it.to) == 0) stringResource(R.string.receipts_all_day)
            else stringResource(R.string.receipts_hours, times.clock(it.from), times.clock(it.to))
        },
        when (val by = print.measuredBy) {
            is MeasuredBy.Gauge -> stringResource(R.string.receipts_gauge, by.name, by.distanceKm)
            MeasuredBy.Radar -> stringResource(R.string.receipts_radar)
            MeasuredBy.Unknown, null -> null
        },
        stringResource(R.string.receipts_reversed).takeIf { checks.any { it.missed } },
        stringResource(R.string.receipts_cannot_tell_about).takeIf { checks.any { it.outcome == Outcome.CannotTell } },
    )
    Text(notes.joinToString(" "), style = printed(MaterialTheme.typography.bodySmall))
}

/** Without a tail of zeros. */
val RainEvent.millimetres: String get() = BigDecimal.valueOf(minMm).stripTrailingZeros().toPlainString()

/** Room for "100%", up to the size of text at which [isNarrow] takes over. */
private val SAID = 48.dp
