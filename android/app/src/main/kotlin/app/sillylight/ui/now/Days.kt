package app.sillylight.ui.now

import android.content.res.Resources
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Outlook
import app.sillylight.core.load.Screen
import app.sillylight.core.now.DayStrip
import app.sillylight.core.now.RAIN_ON_STRIP
import app.sillylight.core.now.partOfDay
import app.sillylight.core.now.stripColour
import app.sillylight.core.now.strips
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.sky.toColor
import kotlin.math.round
import kotlin.time.Instant

@Composable
internal fun NextDays(shown: Screen.Shown<Forecast>) {
    val forecast = shown.value
    val times = remember(forecast.timeZone) { LocalTimes(forecast.timeZone) }
    val days = remember(forecast, shown.now) { forecast.strips(shown.now) }
    if (days.isEmpty()) return
    val resources = LocalResources.current
    Heading(stringResource(R.string.now_days))
    DayRows(days, forecast.cell, times, shown.now) { day ->
        val wettest = day.slots.filter { it.rainPct != null }.maxByOrNull { it.rainPct!! }?.takeIf { it.rainPct!! >= 30 }
        val rain = day.rainPct?.let { stringResource(R.string.now_day_rain, it) } ?: stringResource(R.string.now_rain_unknown)
        val snow = day.snowPct?.let { stringResource(R.string.now_day_snow, it) }
        val spokenSnow = day.snowPct?.let { stringResource(R.string.now_day_snow_chance, it) }
        val likeliest = wettest?.let { stringResource(R.string.now_day_likeliest, times.clock(it.from)) }
        RainWords(
            listOfNotNull(rain.takeIf { day.rains }, snow).joinToString(),
            listOfNotNull(resources.rainChance(day.rainPct).takeIf { day.rains }, spokenSnow, likeliest).joinToString(),
            snows = snow != null,
        )
    }
}

/**
 * From other sources than the days before it, so it has a place and a rule of its own: these chances are for six hours.
 * When there is no forecast it is all that we know, from today on.
 */
@Composable
internal fun AfterThat(shown: Screen.Shown<Outlook>, forecast: Screen<Forecast>, cell: CellPoint) {
    if (forecast == Screen.Loading) return
    val before = forecast.shown
    val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
    val days = remember(shown.value, before, shown.now) { shown.value.strips(shown.now, before?.strips(shown.now)?.lastOrNull()?.date) }
    if (days.isEmpty()) return
    val parts = stringArrayResource(R.array.now_parts)
    Heading(stringResource(if (before == null) R.string.now_days else R.string.now_outlook))
    Text(stringResource(R.string.now_outlook_about), style = MaterialTheme.typography.bodyMedium)
    DayRows(days, cell, times, shown.now) { day ->
        day.wettest?.let {
            RainWords(
                stringResource(R.string.now_day_rain_up_to, it.rainPct!!),
                stringResource(R.string.now_day_up_to, it.rainPct!!, parts[times.partOfDay(it.from).ordinal]),
            )
        } ?: stringResource(R.string.now_rain_unknown).let { RainWords(it, it) }
    }
}

private class RainWords(val seen: String, val spoken: String, val snows: Boolean = false)

@Composable
private fun DayRows(days: List<DayStrip>, cell: CellPoint, times: LocalTimes, now: Instant, rain: @Composable (DayStrip) -> RainWords) {
    val resources = LocalResources.current
    val big = LocalConfiguration.current.fontScale >= 1.3f
    Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
        days.forEachIndexed { n, day ->
            val name = resources.day(times.day(day.date, now))
            val words = rain(day)
            val spoken = stringResource(R.string.now_day_spoken, name, resources.degrees(day.lowC), resources.spokenDegrees(day.highC), words.spoken)
            SegmentedListItem(
                ListItemDefaults.segmentedShapes(n, days.size),
                Modifier.clearAndSetSemantics { contentDescription = spoken },
                colors = rowColours(),
            ) {
                if (big) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(name, style = MaterialTheme.typography.titleMediumEmphasized)
                        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                            Degrees(resources, day)
                            Seen(words, MaterialTheme.typography.bodyMedium, LocalContentColor.current, Modifier.weight(1f))
                        }
                        Strip(day, cell, Modifier.fillMaxWidth())
                    }
                } else {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        Column(Modifier.width(92.dp)) {
                            Text(name, style = MaterialTheme.typography.titleMediumEmphasized)
                            Seen(words, MaterialTheme.typography.bodySmall, MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        Strip(day, cell, Modifier.weight(1f))
                        Degrees(resources, day, Modifier.width(76.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun Seen(words: RainWords, style: TextStyle, colour: Color, modifier: Modifier = Modifier) =
    Row(modifier, Arrangement.spacedBy(4.dp)) {
        if (words.snows) {
            val line = with(LocalDensity.current) { style.lineHeight.toDp() }
            Icon(painterResource(R.drawable.ic_now_snowflake), contentDescription = null, Modifier.size(line), colour)
        }
        Text(words.seen, style = style, color = colour)
    }

@Composable
private fun Degrees(resources: Resources, day: DayStrip, modifier: Modifier = Modifier) {
    val style = MaterialTheme.typography.titleMedium.steady
    if (day.lowC == null && day.highC == null) return Text(stringResource(R.string.unknown), modifier, style = style)
    Row(modifier, Arrangement.spacedBy(8.dp, Alignment.End)) {
        Text(resources.degrees(day.lowC), style = style, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(resources.degrees(day.highC), style = style)
    }
}

/**
 * The light of a whole day with its chance of rain, so that the same hour is in the same place in every row. Where
 * nobody knows the chance there is no sky either, or it would look dry.
 */
@Composable
private fun Strip(day: DayStrip, cell: CellPoint, modifier: Modifier) {
    val gone = MaterialTheme.colorScheme.surfaceContainerHighest
    Spacer(
        modifier.height(40.dp).clip(MaterialTheme.shapes.medium).drawWithCache {
            fun x(at: Instant) = ((at - day.from) / (day.to - day.from)).toFloat() * size.width
            val known = day.slots.filter { it.rainPct != null }
            val times = List(49) { day.from + (day.to - day.from) * it / 48 }
            val sky = Brush.horizontalGradient(times.map { at -> stripColour(cell, at, day.slots.lastOrNull { it.from <= at }?.cloud).toColor() })
            val half = 0.5.dp.toPx()
            val bars = known.map { slot ->
                val area = Rect(x(slot.from) + half, size.height * (1 - slot.rainPct!! / 100f) - 2 * half, x(slot.to) - half, size.height)
                val corner = CornerRadius(minOf(3.dp.toPx(), area.width / 2, area.height))
                Path().apply { addRoundRect(RoundRect(area, topLeft = corner, topRight = corner)) }
            }
            onDrawBehind {
                drawRect(gone)
                // Whole pixels, so that no seam shows between two hours.
                for (slot in known) {
                    val left = round(x(slot.from))
                    drawRect(sky, Offset(left, 0f), Size(round(x(slot.to)) - left, size.height))
                }
                for (bar in bars) drawPath(bar, RAIN_ON_STRIP.toColor())
            }
        },
    )
}
