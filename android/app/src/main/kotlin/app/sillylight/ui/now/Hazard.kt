package app.sillylight.ui.now

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Sky
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.load.statusIn
import app.sillylight.core.now.inForce
import app.sillylight.core.now.stillSaid
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words

/**
 * When the official page has to come first: then what we know, in plain words. No sky, nothing to play with, and every
 * hour is written out, gusts included.
 */
@Composable
internal fun HazardScreen(state: NowState, sky: Screen<Sky>, doors: NowDoors) {
    val dark = seriousColour()
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surfaceContainerLow) {
        LazyColumn(Modifier.behindTheClock { dark }.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))) {
            item {
                Surface(color = dark, contentColor = Color.White) {
                    OnSky {
                        PlaceAndSettings(state.place.name, doors)
                        when (val forecast = state.forecast) {
                            is Screen.Shown -> OfficialFirst(forecast)
                            is Screen.Failed -> NothingKnown(state.warningsUrl)
                            Screen.Loading -> {}
                        }
                        if (!state.chosen) Welcome(doors)
                    }
                }
            }
            item {
                Box(Modifier.fillMaxWidth(), Alignment.TopCenter) {
                    Column(Modifier.widthIn(max = 640.dp).padding(sheetPadding()), Arrangement.spacedBy(12.dp)) {
                        ScreenState(state.forecast, doors.refresh) { shown ->
                            if (shown.stillSaid) Beside(shown.value)
                            HoursWrittenOut(shown)
                            NextDays(shown)
                        }
                        Part(state.answers) { AnswerList(it) }
                        Part(state.outlook) { AfterThat(it, state.forecast, state.place.cell) }
                        state.fortnight?.let { Fortnight(it, doors) }
                        About(state, sky, doors)
                    }
                }
            }
        }
    }
}

/** Dark enough for white words in both themes. Not red: how bad it is, is for the Met Office to say. */
@Composable
internal fun seriousColour() = MaterialTheme.colorScheme.run { if (isSystemInDarkTheme()) surfaceContainerHighest else inverseSurface }

@Composable
private fun OfficialFirst(shown: Screen.Shown<Forecast>) {
    val warnings = shown.value.warnings
    val titles = warnings.inForce(shown.now)
    val status = warnings.statusIn(shown)
    Column(Modifier.padding(end = 12.dp, bottom = 12.dp), Arrangement.spacedBy(12.dp)) {
        WarningsButton(warnings.url)
        if (titles.isNotEmpty() || !shown.saysToLook) Text(
            stringResource(
                when {
                    titles.isNotEmpty() -> if (status == WarningStatus.Active) R.string.now_warnings_active else R.string.now_warnings_stale
                    status == WarningStatus.Clear -> R.string.now_warnings_clear
                    else -> R.string.now_warnings_unknown
                },
            ),
            style = MaterialTheme.typography.bodyLarge,
        )
        for (title in titles) Text(title, style = MaterialTheme.typography.titleLargeEmphasized)
        Text(
            if (shown.stillSaid) shown.value.headline.words else stringResource(R.string.now_too_old),
            Modifier.padding(top = 4.dp), style = MaterialTheme.typography.headlineMediumEmphasized.copy(lineBreak = LineBreak.Heading),
        )
    }
}

@Composable
internal fun WarningsButton(url: String, enabled: Boolean = true) =
    Button(opensWebsite(url), ButtonDefaults.shapes(), Modifier.heightIn(min = 56.dp), enabled, colors = onSkyColours()) { WarningsLink() }

@Composable
private fun NothingKnown(url: String?) = Column(Modifier.padding(end = 12.dp, bottom = 12.dp), Arrangement.spacedBy(12.dp)) {
    url?.let { WarningsButton(it) }
    Text(stringResource(R.string.now_none), style = MaterialTheme.typography.headlineMediumEmphasized)
    Text(stringResource(R.string.now_warnings_unknown), style = MaterialTheme.typography.bodyLarge)
}

@Composable
private fun HoursWrittenOut(shown: Screen.Shown<Forecast>) {
    val forecast = shown.value
    val times = remember(forecast.timeZone) { LocalTimes(forecast.timeZone) }
    val hours = forecast.hoursFrom(shown.now).take(24)
    if (hours.isEmpty()) return Text(stringResource(R.string.now_no_hours))
    val resources = LocalResources.current
    Heading(stringResource(R.string.now_hours))
    for ((day, ofDay) in hours.groupBy { times.day(it.at, shown.now) }) {
        Text(resources.day(day), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMediumEmphasized)
        Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceBright) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
                for (hour in ofDay) HourRow(hour, if (hour.at <= shown.now) stringResource(R.string.now_this_hour) else times.clock(hour.at))
            }
        }
    }
}

@Composable
private fun HourRow(hour: Hour, time: String) {
    val resources = LocalResources.current
    val words = resources.spokenHour(time, hour) + ", " + stringResource(R.string.now_gusts_of, resources.speed(hour.gustMs))
    val style = MaterialTheme.typography.bodyLarge.steady
    if (LocalConfiguration.current.fontScale >= 1.3f) return Text(words, Modifier.padding(vertical = 4.dp), style = style)
    Column(Modifier.clearAndSetSemantics { contentDescription = words }.padding(vertical = 6.dp)) {
        Row {
            Text(time, Modifier.weight(0.8f), style = MaterialTheme.typography.titleMediumEmphasized.steady)
            Text(resources.degrees(hour.tempC.middle), Modifier.weight(0.7f), style = style)
            Text(stringResource(R.string.now_rain_short, resources.percent(hour.rainPct)), Modifier.weight(1f), style = style)
            Text(stringResource(R.string.now_gusts_of, resources.speed(hour.gustMs)), Modifier.weight(1.5f), style = style)
        }
        val worse = resources.snowAndLightning(hour, short = true)
        if (worse.isNotEmpty()) Row {
            Spacer(Modifier.weight(0.8f))
            Text(worse.joinToString(), Modifier.weight(3.2f), style = MaterialTheme.typography.bodyLargeEmphasized.steady)
        }
    }
}
