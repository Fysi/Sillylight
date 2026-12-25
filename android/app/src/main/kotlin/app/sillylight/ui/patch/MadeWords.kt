@file:OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)

package app.sillylight.ui.patch

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Season
import app.sillylight.core.api.Sentence
import app.sillylight.core.api.StandingOn
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.Way
import app.sillylight.core.patch.bestHour
import app.sillylight.core.patch.nextSolstice
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.common.MadeFrom
import app.sillylight.ui.common.Missing
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.words
import kotlin.math.roundToInt
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.atStartOfDayIn
import kotlinx.datetime.toLocalDateTime

/** Everything under the dial, or beside the picture on a wide screen. */
@Composable
fun MadeWords(state: PatchState.Made, said: GardenDay?, doors: PatchDoors) {
    val day = state.day
    val today = state.sun?.let { it.times.date(it.now) }
    if (state.sun != null && today != null) Dates(state, state.sun, today, doors.show)

    // With the reason at the top when there is nothing newer, and only the age at the bottom when all is well.
    val error = (day as? Screen.Stale)?.error ?: (day as? Screen.Failed)?.error
    val isInTrouble = day !is Screen.Shown || error != null
    val isOutdated = state.skylines == null || (error as? ApiError.Refused)?.code == ProblemCode.PatchOutdated
    when {
        isOutdated -> Outdated(doors.makeAgain)
        isInTrouble -> ScreenState(day, doors.retry) { Lines(it, said, today) }
        else -> CompositionLocalProvider(LocalPlainWords provides (LocalPlainWords.current || day.isOld)) { Lines(day, said, today) }
    }
    val returns = (day as? Screen.Shown)?.value?.season as? Season.Returns
    if (returns != null && today != null) {
        // The last of the range, when all of the patch has its sun back.
        FilledTonalButton({ doors.show(returns.latest) }, shapes = ButtonDefaults.shapes()) {
            Named(R.drawable.ic_patch_sun, stringResource(R.string.patch_see_it, longDate(returns.latest, today)))
        }
    }
    if (state.patch.coveredByM != null) Overhead(state.patch.standingOn, doors.standOn)
    Numbers(state, said)

    Button(doors.now, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp), shapes = ButtonDefaults.shapes()) {
        Text(stringResource(R.string.patch_on_now), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.titleMediumEmphasized)
        Icon(painterResource(R.drawable.ic_patch_now), contentDescription = null, Modifier.padding(start = 8.dp).size(20.dp))
    }
    state.next?.let { next ->
        TextButton({ doors.watch(next.day) }, shapes = ButtonDefaults.shapes()) {
            Named(R.drawable.ic_moments, stringResource(R.string.patch_watch, next.name))
        }
    }
    Text(
        stringResource(R.string.patch_survey, state.patch.survey.name, state.patch.survey.flown) + " " + stringResource(R.string.patch_exactness),
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    Changes(doors)

    if (day is Screen.Shown) CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onSurfaceVariant) {
        ProvideTextStyle(MaterialTheme.typography.bodyMedium) {
            Column {
                if (!isInTrouble) ScreenState(day, doors.retry) {}
                MadeFrom(day.value.oldestAt, day.value.calibrated, day.now)
                Missing(day.value.missing)
            }
        }
    }
    Credits((day as? Screen.Shown)?.value?.sources ?: state.patch.sources)
}

/** Which day the sun goes through. The shade moves at once, and what the server says about that day follows. */
@Composable
private fun Dates(state: PatchState.Made, sun: PatchState.Sun, today: LocalDate, onShow: (LocalDate?) -> Unit) {
    val cell = state.garden.pin.cell
    val (shortest, longest) = remember(today, cell) { nextSolstice(today, cell, highest = false) to nextSolstice(today, cell, highest = true) }
    val shown = sun.lit.day.date
    var picking by remember { mutableStateOf(false) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Choice(stringResource(R.string.patch_today), shown == today) { onShow(null) }
        if (shortest != today) Choice(stringResource(R.string.patch_shortest), shown == shortest) { onShow(shortest) }
        if (longest != today) Choice(stringResource(R.string.patch_longest), shown == longest) { onShow(longest) }
        val name = stringResource(R.string.patch_pick_day)
        ToggleButton(shown !in listOf(today, shortest, longest), { picking = true }) {
            Icon(painterResource(R.drawable.ic_patch_date), name, Modifier.size(20.dp))
        }
    }
    if (picking) PickDay(shown, today, onPick = { onShow(it.takeIf { it != today }) }, onClose = { picking = false })
}

@Composable
private fun Choice(name: String, chosen: Boolean, onChoose: () -> Unit) =
    ToggleButton(chosen, { onChoose() }, Modifier.semantics { role = Role.RadioButton }) { Text(name) }

@Composable
private fun PickDay(shown: LocalDate, today: LocalDate, onPick: (LocalDate) -> Unit, onClose: () -> Unit) {
    // The calendar counts in midnights of UTC, whatever the zone.
    val calendar = rememberDatePickerState(
        initialSelectedDateMillis = shown.atStartOfDayIn(TimeZone.UTC).toEpochMilliseconds(), yearRange = today.year..today.year + 1,
    )
    DatePickerDialog(
        onDismissRequest = onClose,
        confirmButton = {
            TextButton({
                calendar.selectedDateMillis?.let { onPick(Instant.fromEpochMilliseconds(it).toLocalDateTime(TimeZone.UTC).date) }
                onClose()
            }) { Text(stringResource(R.string.patch_pick)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    ) { DatePicker(calendar, Modifier.verticalScroll(rememberScrollState())) }
}

/** The server's own words, the first of them large. */
@Composable
private fun Lines(day: Screen.Shown<GardenDay>, said: GardenDay?, today: LocalDate?) {
    val season = day.value.season
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (said == null) {
            Text(stringResource(R.string.yesterdays_words), style = MaterialTheme.typography.bodyLarge)
        } else {
            said.lines.forEachIndexed { n, line: Sentence ->
                Text(line.words, style = if (n == 0) MaterialTheme.typography.headlineSmallEmphasized else MaterialTheme.typography.bodyLarge)
            }
        }
        // It has a sentence about the season whenever it knows, and that one is true for longer than a day.
        if (today != null && (said == null || season == Season.TooManyGaps || season == Season.Unknown)) {
            Text(LocalResources.current.season(season, today), style = MaterialTheme.typography.bodyLarge)
        }
    }
}

/** Something is over the pin, and only the user knows whether they sit under it or on it. */
@Composable
private fun Overhead(standingOn: StandingOn, onStandOn: (StandingOn) -> Unit) =
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.secondaryContainer) {
        Column(Modifier.fillMaxWidth().padding(20.dp), Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.patch_overhead), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
            for ((place, name) in listOf(StandingOn.Ground to R.string.patch_under_it, StandingOn.Roof to R.string.patch_on_top)) {
                ToggleButton(
                    standingOn == place, { if (standingOn != place) onStandOn(place) },
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics { role = Role.RadioButton },
                ) { Text(stringResource(name)) }
            }
        }
    }

@Composable
private fun Numbers(state: PatchState.Made, said: GardenDay?) {
    val resources = LocalResources.current
    val north = (state.picture as? PatchState.Picture.Ready)?.around?.scan?.gridNorthDeg ?: 0.0
    said?.bestSeat?.let { seat ->
        val way = Way.to(seat.eastM, seat.northM, north)
        Fact(
            if (way == null) stringResource(R.string.patch_seat_middle) else stringResource(R.string.patch_seat, resources.way(way)),
            stringResource(R.string.patch_seat_sun, resources.length(seat.litMin)), R.drawable.ic_patch_chair, Modifier.fillMaxWidth(), isFirst = true,
        )
    }
    // Said in words already when there is none.
    state.sun?.takeIf { said == null || it.lit.litMinutes > 0 }?.let { sun ->
        val windows = sun.lit.windows.map { stringResource(R.string.patch_from_to, sun.times.clock(it.from), sun.times.clock(it.to)) }
        Fact(resources.length(sun.lit.litMinutes), (listOf(stringResource(R.string.patch_hours_of_sun)) + windows).joinToString("\n"), null, Modifier.fillMaxWidth())
    }
    val sky = state.patch.points.first().skyPct.roundToInt()
    val facts = listOfNotNull<@Composable (Modifier) -> Unit>(
        { Fact(stringResource(R.string.percent, sky), stringResource(R.string.patch_open_sky), null, it) },
        state.sun?.let { sun ->
            said?.bestHour(sun.now)?.let { hour ->
                { Fact(stringResource(R.string.percent, hour.clearPct ?: 0), stringResource(R.string.patch_best_chance, sun.times.clock(hour.at)), null, it) }
            }
        },
    )
    if (LocalDensity.current.fontScale > 1.3f) for (fact in facts) fact(Modifier.fillMaxWidth())
    else Row(Modifier.height(IntrinsicSize.Max), Arrangement.spacedBy(12.dp)) { for (fact in facts) fact(Modifier.weight(1f).fillMaxHeight()) }
}

/** One number, or one place, and what it is. */
@Composable
private fun Fact(what: String, about: String, @DrawableRes icon: Int?, modifier: Modifier, isFirst: Boolean = false) = Surface(
    modifier.semantics(mergeDescendants = true) {}, MaterialTheme.shapes.extraLarge,
    if (isFirst) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh,
) {
    Row(Modifier.padding(20.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        icon?.let { Icon(painterResource(it), contentDescription = null, Modifier.size(40.dp)) }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            Text(what, style = if (isFirst) MaterialTheme.typography.titleLargeEmphasized else MaterialTheme.typography.headlineMediumEmphasized)
            Text(about, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** For a patch that this version, or the server, cannot use any more. The pin is still good. */
@Composable
private fun Outdated(onMakeAgain: () -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    Text(stringResource(R.string.error_patch_outdated), style = MaterialTheme.typography.titleLargeEmphasized)
    Button(onMakeAgain, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.patch_make_again)) }
}

@Composable
private fun Changes(doors: PatchDoors) {
    var asking by remember { mutableStateOf(false) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilledTonalButton(doors.move, shapes = ButtonDefaults.shapes()) { Named(R.drawable.ic_patch_move, stringResource(R.string.patch_move)) }
        TextButton({ asking = true }, shapes = ButtonDefaults.shapes()) { Named(R.drawable.ic_patch_delete, stringResource(R.string.patch_forget)) }
    }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.patch_forget_sure)) },
            text = { Text(stringResource(R.string.patch_forget_what)) },
            confirmButton = {
                TextButton({
                    asking = false
                    doors.forget()
                }) { Text(stringResource(R.string.patch_delete)) }
            },
            dismissButton = { TextButton({ asking = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun Named(@DrawableRes icon: Int, name: String) {
    Icon(painterResource(icon), contentDescription = null, Modifier.size(20.dp))
    Text(name, Modifier.padding(start = 8.dp))
}
