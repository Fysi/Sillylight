package app.sillylight.ui.now

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Answer
import app.sillylight.core.api.AnswerKind
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Sky
import app.sillylight.core.api.SkyMomentKind
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.Window
import app.sillylight.core.load.Screen
import app.sillylight.core.load.statusIn
import app.sillylight.core.now.inForce
import app.sillylight.core.now.stillSaid
import app.sillylight.core.now.worthShowing
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.common.Missing
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.label
import app.sillylight.ui.common.missing
import app.sillylight.ui.common.oldest
import app.sillylight.ui.common.words

/** Everything under the ribbon, and only what there is. */
@Composable
fun Rest(state: NowState, sky: Screen<Sky>, hand: DayHand?, doors: NowDoors) {
    val forecast = state.forecast
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (forecast is Screen.Shown) WarningsInForce(forecast)
        Part(state.outlook) { SecondOpinion(it) }
        Part(state.answers) { AnswerList(it) }
        Part(sky) { LookUp(it) }
        if (forecast is Screen.Shown) NextDays(forecast)
        Part(state.outlook) { AfterThat(it, forecast, state.place.cell) }
        if (hand != null) HourDetails(hand)
        About(state, sky, doors)
    }
}

/** A reply that is there. The others are named at the end, in [About]. An old one tells no jokes. */
@Composable
internal fun <T> Part(screen: Screen<T>, content: @Composable (Screen.Shown<T>) -> Unit) {
    if (screen !is Screen.Shown) return
    CompositionLocalProvider(LocalPlainWords provides (LocalPlainWords.current || screen.isOld)) { content(screen) }
}

/** Titles word for word, and the way to the official page. */
@Composable
internal fun WarningsInForce(shown: Screen.Shown<Forecast>) {
    val warnings = shown.value.warnings
    val titles = warnings.inForce(shown.now)
    if (titles.isEmpty()) return
    Surface(
        Modifier.fillMaxWidth().padding(top = 12.dp), shape = MaterialTheme.shapes.extraLarge,
        color = seriousColour(), contentColor = Color.White,
    ) {
        Column(Modifier.padding(20.dp), Arrangement.spacedBy(8.dp)) {
            Icon(painterResource(R.drawable.ic_now_warning), contentDescription = null)
            val old = warnings.statusIn(shown) != WarningStatus.Active
            Text(stringResource(if (old) R.string.now_warnings_stale else R.string.now_warnings_active), style = MaterialTheme.typography.bodyLarge)
            for (title in titles) Text(title, style = MaterialTheme.typography.titleLargeEmphasized)
            Button(opensWebsite(warnings.url), ButtonDefaults.shapes(), colors = onSkyColours()) { WarningsLink() }
        }
    }
}

@Composable
internal fun WarningsLink() {
    Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = null, Modifier.padding(end = 8.dp))
    Text(stringResource(R.string.now_warnings_read))
}

@Composable
internal fun opensWebsite(url: String): () -> Unit {
    val browser = LocalUriHandler.current
    return { browser.openUri(url) }
}

@Composable
private fun SecondOpinion(shown: Screen.Shown<Outlook>) {
    val outlook = shown.value
    val opinion = outlook.secondOpinion ?: return
    if (!LocalTimes(outlook.timeZone).stillToday(shown.at, shown.now)) return
    Surface(
        Modifier.fillMaxWidth().padding(top = 12.dp), shape = MaterialTheme.shapes.extraLarge,
        color = MaterialTheme.colorScheme.secondaryContainer,
    ) {
        Column(Modifier.padding(20.dp), Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.now_second_opinion), style = MaterialTheme.typography.labelLargeEmphasized)
            Text(opinion.words, style = MaterialTheme.typography.titleLarge)
        }
    }
}

@Composable
internal fun AnswerList(shown: Screen.Shown<Answers>) {
    val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
    // Without its words an answer still says what it could not get.
    val answers = shown.worthShowing() + shown.value.answers.filter { it.line == null && it.missing.isNotEmpty() }
    if (answers.isEmpty()) return
    Heading(stringResource(R.string.now_answers))
    Segments(answers) { answer ->
        val resources = LocalResources.current
        Line(
            icon = when (answer.kind) {
                AnswerKind.Washing -> R.drawable.ic_now_washing
                AnswerKind.Windscreen -> R.drawable.ic_now_windscreen
                AnswerKind.DriestHour -> R.drawable.ic_now_driest
                AnswerKind.Unknown -> null
            },
            title = listOfNotNull(answer.name?.let { stringResource(it) }, answer.window?.let { it.words(times) }).joinToString(", "),
            words = answer.line?.words ?: resources.missing(answer.missing)!!,
            small = listOfNotNull(
                resources.label(answer.label).takeIf { answer.line != null },
                stringResource(R.string.now_for_garden).takeIf { answer.usedPatch },
                resources.missing(answer.missing).takeIf { answer.line != null },
            ).joinToString(", "),
        )
    }
}

private val Answer.name: Int?
    get() = when (kind) {
        AnswerKind.Washing -> R.string.now_answer_washing
        AnswerKind.Windscreen -> R.string.now_answer_windscreen
        AnswerKind.DriestHour -> R.string.now_answer_driest
        AnswerKind.Unknown -> null
    }

@Composable
private fun Window.words(times: LocalTimes) = stringResource(R.string.now_from_to, times.clock(from), times.clock(to))

private class Seen(@param:DrawableRes val icon: Int?, val title: String, val words: String?, val small: String)

@Composable
private fun LookUp(shown: Screen.Shown<Sky>) {
    val sky = shown.value
    val times = remember(sky.timeZone) { LocalTimes(sky.timeZone) }
    if (!times.stillToday(shown.at, shown.now)) return
    val moments = sky.moments.filter { it.window?.isOver(shown.now) != true }.map { moment ->
        Seen(
            when (moment.kind) {
                SkyMomentKind.Rainbow -> R.drawable.ic_now_rainbow
                SkyMomentKind.FirstFrost -> R.drawable.ic_now_windscreen
                SkyMomentKind.Sunset -> R.drawable.ic_now_sunset
                SkyMomentKind.Unknown -> null
            },
            moment.window?.words(times).orEmpty(), moment.line.words, LocalResources.current.label(moment.label),
        )
    }
    val sun = listOfNotNull(
        sky.sun.rises?.takeIf { it > shown.now }?.let { R.string.now_sunrise to it },
        // One of the moments may be about it.
        sky.sun.sets?.takeIf { at -> at > shown.now && sky.moments.none { it.kind == SkyMomentKind.Sunset } }?.let { R.string.now_sunset to it },
    ).map { (name, at) -> Seen(R.drawable.ic_now_sunset, stringResource(R.string.now_day_time, stringResource(name), times.clock(at)), null, "") }
    if (moments.isEmpty() && sun.isEmpty()) return
    Heading(stringResource(R.string.now_look_up))
    Segments(moments + sun) { Line(it.icon, it.title, it.words, it.small) }
}

/** Rows that belong together. */
@Composable
internal fun <T> Segments(items: List<T>, row: @Composable SegmentScope.(T) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
        items.forEachIndexed { n, item -> SegmentScope(n, items.size).row(item) }
    }
}

internal class SegmentScope(private val index: Int, private val count: Int) {
    @Composable
    fun Line(@DrawableRes icon: Int?, title: String, words: String?, small: String) = SegmentedListItem(
        shapes = ListItemDefaults.segmentedShapes(index, count),
        colors = rowColours(),
        modifier = Modifier.semantics(mergeDescendants = true) {},
        leadingContent = icon?.let { { Icon(painterResource(it), contentDescription = null, tint = MaterialTheme.colorScheme.primary) } },
        overlineContent = title.takeIf { it.isNotEmpty() && words != null }?.let { { Text(it) } },
        supportingContent = small.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
    ) { Text(words ?: title, style = MaterialTheme.typography.bodyLarge) }
}

/** Lighter than the sheet in both themes. */
@Composable
internal fun rowColours() = ListItemDefaults.segmentedColors(containerColor = MaterialTheme.colorScheme.surfaceBright)

/** Ages, what is missing, and whom to thank. */
@Composable
internal fun About(state: NowState, sky: Screen<Sky>, doors: NowDoors) {
    val resources = LocalResources.current
    val forecast = state.forecast.shown
    val now = listOf(state.forecast, state.answers, state.outlook, sky).filterIsInstance<Screen.Shown<*>>().maxOfOrNull { it.now } ?: return
    Heading(stringResource(R.string.now_about))
    (state.forecast as? Screen.Shown)?.let { WarningsQuietly(it) }
    val oldest = listOfNotNull(forecast?.oldestAt, state.answers.shown?.oldestAt, state.outlook.shown?.issuedAt, sky.shown?.oldestAt).minOrNull()
    if (oldest != null) Text(resources.oldest(now - oldest), style = MaterialTheme.typography.bodyMedium)
    forecast?.site?.let {
        Text(
            stringResource(R.string.now_site, it.name ?: stringResource(R.string.now_site_unnamed), it.distanceKm),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    Missing((forecast?.missing.orEmpty() + sky.shown?.missing.orEmpty() + state.outlook.shown?.missing.orEmpty()).distinct())
    val failed = listOf(state.answers to R.string.now_the_answers, sky to R.string.now_the_sky, state.outlook to R.string.now_the_outlook)
        .filter { it.first is Screen.Failed }.map { stringResource(it.second) }
    if (failed.isNotEmpty()) {
        Text(stringResource(R.string.now_not_loaded, failed.joinToString()), style = MaterialTheme.typography.bodyMedium)
        // A forecast that failed has a button of its own.
        if (forecast != null) TextButton(doors.refresh, ButtonDefaults.shapes()) { Text(stringResource(R.string.try_again)) }
    }
    val sources = forecast?.sources.orEmpty() + state.answers.shown?.sources.orEmpty() + sky.shown?.sources.orEmpty() + state.outlook.shown?.sources.orEmpty()
    Credits(sources.distinctBy { it.id })
}

/** Without a check that it can rely on, the server says to look for yourself, and once is enough. */
internal val Screen.Shown<Forecast>.saysToLook
    get() = stillSaid && value.warnings.status.let { it == WarningStatus.NotConfigured || it == WarningStatus.Stale }

/** When there is nothing to shout about, or nobody could look. */
@Composable
private fun WarningsQuietly(shown: Screen.Shown<Forecast>) {
    val warnings = shown.value.warnings
    if (warnings.inForce(shown.now).isNotEmpty()) return
    val status = if (warnings.statusIn(shown) == WarningStatus.Clear) R.string.now_warnings_clear else R.string.now_warnings_unknown
    if (!shown.saysToLook) Text(stringResource(status), style = MaterialTheme.typography.bodyMedium)
    OutlinedButton(opensWebsite(warnings.url), ButtonDefaults.shapes()) { WarningsLink() }
}

