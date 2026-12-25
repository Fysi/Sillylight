package app.sillylight.ui.moments

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DisplayMode
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RangeSlider
import androidx.compose.material3.RangeSliderState
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.sillylight.R
import app.sillylight.core.api.CellPoint
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.DayAndHours
import app.sillylight.core.moments.FURTHEST
import app.sillylight.core.moments.canBeWatched
import app.sillylight.core.moments.daylight
import app.sillylight.core.time.DayLabel
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.sky.toColor
import kotlin.math.roundToInt
import kotlin.time.Instant
import kotlinx.datetime.LocalDate

/** A day, hours and a place of their own, and what they call it. */
@Composable
fun NewMomentScreen(
    state: NewMomentState,
    name: TextFieldState,
    onRefresh: () -> Unit,
    onDay: (LocalDate) -> Unit,
    onHours: (DayAndHours) -> Unit,
    onPlace: () -> Unit,
    onSave: () -> Unit,
    onBack: () -> Unit,
) = Page(stringResource(R.string.moments_new), onBack = onBack) {
    val shown = state.suggestions as? Screen.Shown
    val chosen = state.chosen
    // How old the suggestions are does not matter here. Without them there is no saying what time it is at that place.
    if (shown == null || chosen == null) {
        item { ScreenState(state.suggestions, onRefresh) {} }
        return@Page
    }
    item {
        val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
        val window = chosen.window(times)
        Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
            OutlinedTextField(
                name, Modifier.fillMaxWidth(),
                label = { Text(stringResource(R.string.moments_name)) },
                supportingText = { Text(stringResource(R.string.moments_name_about)) },
            )
            Part(stringResource(R.string.moments_day)) {
                Text(LocalResources.current.day(DayLabel.OnDate(chosen.date)), style = MaterialTheme.typography.displaySmallEmphasized)
                PickDay(chosen.date, times, shown.now, onDay)
            }
            Part(stringResource(R.string.moments_hours)) {
                Text(
                    stringResource(R.string.moments_hours_from_to, times.clock(window.from), times.clock(window.to)),
                    style = MaterialTheme.typography.displaySmallEmphasized,
                )
                PickHours(chosen, times, state.place.cell, onHours)
            }
            Part(stringResource(R.string.moments_place)) {
                Text(state.place.name, style = MaterialTheme.typography.headlineSmallEmphasized)
                FilledTonalButton(onPlace, ButtonDefaults.shapes()) { Text(stringResource(R.string.moments_place_change)) }
            }
            val fits = window.canBeWatched(shown.now)
            if (!fits) Text(
                stringResource(if (window.from <= shown.now) R.string.moments_begun else R.string.moments_too_late),
                color = MaterialTheme.colorScheme.error,
            )
            Column { WatchIt(state.saving, onSave, enabled = fits) }
        }
    }
}

@Composable
private fun Part(title: String, content: @Composable () -> Unit) =
    Surface(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = MaterialTheme.typography.labelLargeEmphasized, color = MaterialTheme.colorScheme.onSurfaceVariant)
            content()
        }
    }

@Composable
private fun PickDay(date: LocalDate, times: LocalTimes, now: Instant, onDay: (LocalDate) -> Unit) {
    var open by remember { mutableStateOf(false) }
    FilledTonalButton({ open = true }, ButtonDefaults.shapes()) {
        Icon(painterResource(R.drawable.ic_moments_event), contentDescription = null, Modifier.padding(end = 8.dp))
        Text(stringResource(R.string.moments_day_change))
    }
    if (!open) return
    val days = times.date(now)..times.date(now + FURTHEST)
    // The calendar needs this much room and small letters. With less the date can be typed.
    val small = with(LocalDensity.current) {
        val window = LocalWindowInfo.current.containerSize
        window.width.toDp() < 392.dp || window.height.toDp() < 640.dp || fontScale > 1.3f
    }
    val state = rememberDatePickerState(
        initialSelectedDateMillis = date.toEpochDays() * DAY_MS,
        yearRange = days.start.year..days.endInclusive.year,
        initialDisplayMode = if (small) DisplayMode.Input else DisplayMode.Picker,
        selectableDates = remember(days) {
            object : SelectableDates {
                override fun isSelectableDate(utcTimeMillis: Long) = LocalDate.fromEpochDays(utcTimeMillis / DAY_MS) in days
            }
        },
    )
    // Material's own dialog for this is always 360 dp wide, so on a small phone its buttons are out of sight.
    BasicAlertDialog({ open = false }, Modifier.padding(16.dp).widthIn(max = 360.dp), DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(shape = MaterialTheme.shapes.extraLarge, color = DatePickerDefaults.colors().containerColor) {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                DatePicker(state, Modifier.padding(top = 16.dp), title = null, showModeToggle = !small)
                FlowRow(Modifier.align(Alignment.End).padding(8.dp), Arrangement.spacedBy(8.dp)) {
                    TextButton({ open = false }) { Text(stringResource(R.string.cancel)) }
                    TextButton({
                        open = false
                        state.selectedDateMillis?.let { onDay(LocalDate.fromEpochDays(it / DAY_MS)) }
                    }, enabled = state.selectedDateMillis != null) { Text(stringResource(R.string.moments_day_done)) }
                }
            }
        }
    }
}

/** The track is the light of that day at that place, from midnight to the next morning. */
@Composable
private fun PickHours(chosen: DayAndHours, times: LocalTimes, cell: CellPoint, onHours: (DayAndHours) -> Unit) {
    val last = DayAndHours.LATEST_HOUR.toFloat()
    val state = remember { RangeSliderState(chosen.from.toFloat(), chosen.to.toFloat(), steps = DayAndHours.LATEST_HOUR - 1, trackRange = 0f..last) }
    SideEffect {
        // Out of each other's way first: neither end can be set to beyond the other.
        state.startValue = 0f
        state.endValue = chosen.to.toFloat()
        state.startValue = chosen.from.toFloat()
    }
    val dark = isSystemInDarkTheme()
    val light = remember(chosen.date, cell, times, dark) { daylight(chosen.date, cell, times, dark).map { it.toColor() } }
    val shade = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.75f)
    val from = times.clock(times.at(chosen.date, chosen.from))
    val to = times.clock(times.at(chosen.date, chosen.to))
    RangeSlider(
        state,
        onValueChange = {
            val start = it.start.roundToInt()
            onHours(if (start != chosen.from) chosen.startingAt(start) else chosen.endingAt(it.endInclusive.roundToInt()))
        },
        startThumb = { Thumb(from) },
        endThumb = { Thumb(to) },
        track = {
            Canvas(Modifier.fillMaxWidth().height(56.dp).clip(MaterialTheme.shapes.large)) {
                drawRect(Brush.horizontalGradient(light))
                val hour = size.width / last
                drawRect(shade, size = Size(chosen.from * hour, size.height))
                drawRect(shade, Offset(chosen.to * hour, 0f), Size(size.width - chosen.to * hour, size.height))
            }
        },
    )
    Box(Modifier.fillMaxWidth()) {
        for (hour in if (LocalDensity.current.fontScale > 1.3f) listOf(0, 24) else listOf(0, 12, 24)) {
            Text(
                times.clock(times.at(chosen.date, hour)),
                Modifier.align { size, space, _ ->
                    val middle = space.width * hour / DayAndHours.LATEST_HOUR
                    IntOffset((middle - size.width / 2).coerceIn(0, space.width - size.width), 0)
                },
                style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** Slider's own semantics say that this is the start or the end, and the number of the hour. This adds what a clock calls it. */
@Composable
private fun Thumb(hour: String) =
    SliderDefaults.Thumb(remember { MutableInteractionSource() }, Modifier.semantics { contentDescription = hour })

private const val DAY_MS = 86_400_000L
