package app.sillylight.ui.now

import android.content.res.Resources
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Hour
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Range
import app.sillylight.core.api.Sky
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.load.statusIn
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.TEXT_BAND
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.common.MadeFrom
import app.sillylight.ui.common.Missing
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.SettingsButton
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.label
import app.sillylight.ui.common.words
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import app.sillylight.ui.shell.ShellViewModel
import app.sillylight.ui.sky.SkyBackground
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable

@Serializable
data object NowKey : NavKey

fun EntryProviderScope<NavKey>.nowEntries(container: AppContainer, shell: ShellViewModel, navigator: Navigator) {
    entry<NowKey> {
        val now = viewModel { NowViewModel(container) }
        val state by now.state.collectAsStateWithLifecycle()
        val sky by shell.sky.collectAsStateWithLifecycle()
        val drawn by shell.skyState.collectAsStateWithLifecycle()
        NowScreen(
            state = state,
            sky = sky,
            drawn = drawn,
            onRefresh = {
                now.refresh()
                shell.refresh()
            },
            onSettings = { navigator.openMenu(SettingsKey) },
        )
    }
}

/** For now, real data as plain text under the real sky. */
@Composable
fun NowScreen(state: NowState, sky: Screen<Sky>, drawn: SkyState, onRefresh: () -> Unit, onSettings: () -> Unit) {
    // The replies come one by one, so one of them can know about a hazard while the others still joke.
    val moods = listOfNotNull(state.forecast.shown?.mood, state.outlook.shown?.mood, state.answers.shown?.mood, sky.shown?.mood)
    val serious = moods.any { it != Mood.Witty } || (state.forecast as? Screen.Shown)?.isOld == true
    CompositionLocalProvider(LocalPlainWords provides (LocalPlainWords.current || serious)) {
        SkyAndSheet(state, sky, drawn, onRefresh, onSettings)
    }
}

private val <T> Screen<T>.shown: T? get() = (this as? Screen.Shown)?.value

@Composable
private fun SkyAndSheet(state: NowState, sky: Screen<Sky>, drawn: SkyState, onRefresh: () -> Unit, onSettings: () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val screenHeight = constraints.maxHeight
        // The clock and battery are white here, so a light sheet must never slide under them.
        val clock = WindowInsets.safeDrawing.getTop(LocalDensity.current)
        var textHeight by remember { mutableIntStateOf(0) }
        val textBottom = clock + textHeight
        SkyBackground({ drawn }, textBottom = { textBottom.toFloat() / screenHeight })
        LazyColumn(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))) {
            item {
                Box(Modifier.fillMaxWidth().onSizeChanged { textHeight = it.height }) { Headline(state, onSettings) }
            }
            // The strip where the sun lives: from the end of the text down to the horizon.
            item { Spacer(Modifier.height(with(LocalDensity.current) { (textBottom * (1 / TEXT_BAND - 1)).toInt().toDp() })) }
            item {
                val rest = with(LocalDensity.current) { (screenHeight - textBottom / TEXT_BAND).toInt().coerceAtLeast(0).toDp() }
                Surface(Modifier.fillParentMaxWidth().heightIn(min = rest), shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)) {
                    Box(contentAlignment = Alignment.TopCenter) {
                        Column(
                            Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(20.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            ScreenState(state.forecast, onRefresh) { ForecastText(it) }
                            Heading(stringResource(R.string.now_answers))
                            ScreenState(state.answers, onRefresh) { AnswersText(it) }
                            Heading(stringResource(R.string.now_look_up))
                            ScreenState(sky, onRefresh) { SkyText(it) }
                            Heading(stringResource(R.string.now_outlook))
                            ScreenState(state.outlook, onRefresh) { OutlookText(it) }
                        }
                    }
                }
            }
        }
    }
}

/** White on the bare sky, which `SkyContrastTest` keeps readable. */
@Composable
private fun Headline(state: NowState, onSettings: () -> Unit) {
    CompositionLocalProvider(LocalContentColor provides Color.White) {
        Column(
            Modifier.fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
                .padding(start = 20.dp, end = 8.dp, bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(state.place.name, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleMediumEmphasized)
                SettingsButton(onSettings)
            }
            val shown = state.forecast as? Screen.Shown ?: return@Column
            val current = shown.now <= shown.value.validUntil
            Text(
                if (current) shown.value.headline.words else stringResource(R.string.now_too_old),
                Modifier.padding(end = 12.dp),
                style = MaterialTheme.typography.headlineMediumEmphasized,
            )
            if (current) {
                for (line in shown.value.beside) Text(line.words, Modifier.padding(end = 12.dp), style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

@Composable
private fun ForecastText(shown: Screen.Shown<Forecast>) {
    val resources = LocalResources.current
    val forecast = shown.value
    val times = remember(forecast.timeZone) { LocalTimes(forecast.timeZone) }
    val site = forecast.site
    MadeFrom(forecast.oldestAt, forecast.calibrated, shown.now)
    Text(stringResource(R.string.now_site, site.name ?: stringResource(R.string.now_site_unnamed), site.distanceKm))
    val warnings = forecast.warnings
    Text(
        stringResource(
            when (warnings.statusIn(shown)) {
                WarningStatus.Active -> R.string.now_warnings_active
                WarningStatus.Clear -> R.string.now_warnings_clear
                WarningStatus.Stale -> if (warnings.active.isEmpty()) R.string.now_warnings_unknown else R.string.now_warnings_stale
                WarningStatus.NotConfigured, WarningStatus.Unknown -> R.string.now_warnings_unknown
            },
            warnings.url,
        ),
    )
    for (title in warnings.active) Text(title, style = MaterialTheme.typography.titleMediumEmphasized)
    forecast.trackRecord?.takeIf { shown.now <= forecast.validUntil }?.let { Text(it.words) }
    Missing(forecast.missing)
    val hours = forecast.hoursFrom(shown.now).take(24)
    if (hours.isEmpty()) Text(stringResource(R.string.now_no_hours))
    for ((day, ofDay) in hours.groupBy { times.day(it.at, shown.now) }) {
        Heading(resources.day(day))
        for (hour in ofDay) Text(hourText(resources, hour, if (hour.at <= shown.now) resources.getString(R.string.now_this_hour) else times.clock(hour.at)))
    }
    Heading(stringResource(R.string.now_days))
    for (day in forecast.daysFrom(shown.now)) {
        Text(
            stringResource(
                R.string.now_day,
                resources.day(times.day(day.date, shown.now)),
                resources.degrees(day.lowC),
                resources.degrees(day.highC),
                resources.percent(day.rainPct),
            ),
        )
    }
    Credits(forecast.sources)
}

@Composable
private fun AnswersText(shown: Screen.Shown<Answers>) {
    val resources = LocalResources.current
    val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
    val current = times.stillToday(shown.at, shown.now)
    MadeFrom(shown.value.oldestAt, shown.value.calibrated, shown.now)
    if (!current) Text(stringResource(R.string.yesterdays_words))
    for (answer in shown.value.answers) {
        answer.line?.takeIf { current && answer.window?.isOver(shown.now) != true }?.let { Text("${it.words} (${resources.label(answer.label)})") }
        Missing(answer.missing)
    }
    Credits(shown.value.sources)
}

@Composable
private fun SkyText(shown: Screen.Shown<Sky>) {
    val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
    val sky = shown.value
    MadeFrom(sky.oldestAt, sky.calibrated, shown.now)
    if (times.stillToday(shown.at, shown.now)) {
        for (moment in sky.moments) if (moment.window?.isOver(shown.now) != true) Text("${moment.line.words} (${LocalResources.current.label(moment.label)})")
        sky.sun.sets?.let { Text(stringResource(R.string.now_sunset, times.clock(it))) }
    } else {
        Text(stringResource(R.string.yesterdays_words))
    }
    Missing(sky.missing)
    Credits(sky.sources)
}

@Composable
private fun OutlookText(shown: Screen.Shown<Outlook>) {
    val resources = LocalResources.current
    val outlook = shown.value
    val times = remember(outlook.timeZone) { LocalTimes(outlook.timeZone) }
    MadeFrom(outlook.issuedAt, calibrated = null, shown.now)
    if (times.stillToday(shown.at, shown.now)) outlook.secondOpinion?.let { Text(it.words) }
    Missing(outlook.missing)
    for (part in outlook.parts.filter { it.to > shown.now }) {
        Text(
            stringResource(
                R.string.now_part,
                resources.day(times.day(part.from, shown.now)),
                times.clock(part.from),
                resources.degrees(part.lowC),
                resources.degrees(part.highC),
                resources.percent(part.rainPct),
            ),
        )
    }
    Credits(outlook.sources)
}

private fun hourText(resources: Resources, hour: Hour, time: String): String = resources.getString(
    R.string.now_hour,
    time,
    resources.degrees(hour.tempC?.p50?.roundToInt()),
    resources.percent(hour.rainPct),
    resources.wind(hour.windMs),
)

private fun Resources.degrees(celsius: Int?) = celsius?.let { getString(R.string.degrees, it) } ?: getString(R.string.unknown)

private fun Resources.percent(percent: Int?) = percent?.let { getString(R.string.percent, it) } ?: getString(R.string.unknown)

private fun Resources.wind(ms: Range?) = ms?.let { getString(R.string.miles_an_hour, (it.p50 * MPH_IN_ONE_MS).roundToInt()) } ?: getString(R.string.unknown)

private const val MPH_IN_ONE_MS = 2.236936
