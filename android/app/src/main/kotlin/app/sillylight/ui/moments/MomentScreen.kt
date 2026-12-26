package app.sillylight.ui.moments

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Input
import app.sillylight.core.api.Moment
import app.sillylight.core.api.MomentState as State
import app.sillylight.core.api.SkyStep
import app.sillylight.core.api.Versions
import app.sillylight.core.api.Window
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.countIn
import app.sillylight.core.moments.isOver
import app.sillylight.core.moments.moonsUntil
import app.sillylight.core.moments.shouldAskAgain
import app.sillylight.core.moments.spells
import app.sillylight.core.moments.steps
import app.sillylight.core.moments.tally
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.Missing
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.error
import app.sillylight.ui.common.words
import kotlin.time.Instant

/** One moment: the wall of its versions, or the wait for them. */
@Composable
fun MomentScreen(state: MomentState, onRefresh: () -> Unit, onStop: () -> Unit, onAnsweredAboutNews: () -> Unit, onBack: () -> Unit) {
    val moment = (state.moment as? Screen.Shown)?.value
    val times = remember(moment?.timeZone) { moment?.let { LocalTimes(it.timeZone) } }
    val name = if (moment == null || times == null) stringResource(R.string.tab_moments) else title(state.label, times, moment.window)
    Page(name, onBack = onBack) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                ScreenState(state.moment, onRefresh) { shown ->
                    if (moment == null || times == null) Text(stringResource(R.string.moments_gone))
                    else About(moment, state, times, shown, onStop, onAnsweredAboutNews)
                }
            }
        }
    }
}

@Composable
private fun About(
    moment: Moment,
    state: MomentState,
    times: LocalTimes,
    shown: Screen.Shown<Moment?>,
    onStop: () -> Unit,
    onAnsweredAboutNews: () -> Unit,
) {
    val now = shown.now
    val versions = moment.versions?.takeIf { it.steps != null }
    val lines = if (times.stillToday(shown.at, now)) moment.lines.map { it.words } else emptyList()
    // With large letters it would fill the screen, and the wall would be out of sight.
    if (!isLarge()) WhenAndWhere(moment, state, times, now)
    when {
        moment.isOver(now) -> Headline(stringResource(R.string.moments_over))
        lines.isEmpty() -> Text(stringResource(R.string.yesterdays_words))
        else -> Headline(lines.first(), versions?.countIn(lines.first()))
    }
    val answerFrom = moment.answerFrom
    when {
        versions != null -> Wall(versions, state.before, moment.cell, times, summary = lines.firstOrNull().orEmpty())
        moment.isOver(now) -> Unit
        moment.state == State.TooFar && answerFrom != null -> {
            val moons = remember(answerFrom, times.date(now)) { moonsUntil(answerFrom, now, times) }
            if (moons.isNotEmpty()) NightsToGo(moons, south = moment.cell.lat < 0)
        }
        else -> NoWall()
    }
    if (isLarge()) WhenAndWhere(moment, state, times, now)
    val ahead = moment.window.from > now
    val asking = mayAskAboutNews(state.answeredAboutNews)
    // Where they see it: without an answer there will be no news.
    if (ahead && asking) News(asking, onAnsweredAboutNews)
    versions?.let { Key(it, state.before, moment.cell, times) }
    for (line in lines.drop(1)) Text(line, style = MaterialTheme.typography.bodyLarge)
    if (ahead) {
        moment.dryPct?.takeIf { pct -> lines.none { "$pct%" in it } }?.let {
            Text(stringResource(R.string.moments_chance, it), style = MaterialTheme.typography.bodyLarge)
        }
        // The server has a line about these two only when that leaves it without an answer.
        if (Input.Rain in moment.missing && moment.dryPct != null) Text(stringResource(R.string.moments_chance_counted), style = MaterialTheme.typography.bodyLarge)
        Missing(moment.missing - setOf(Input.Versions, Input.Rain))
        // The wait has its own picture, and the server's line has the day.
        if (moment.state != State.TooFar) NextLook(moment, times, shown)
        if (!asking) News(asking, onAnsweredAboutNews)
    }
    if (moment.notices.isNotEmpty()) Story(moment, times, now)
    state.problem?.let { Text(LocalResources.current.error(it), color = MaterialTheme.colorScheme.error) }
    Stop(onStop)
    Credits(moment.sources)
}

@Composable
private fun WhenAndWhere(moment: Moment, state: MomentState, times: LocalTimes, now: Instant) {
    val whereabouts = placeName(state.label, moment.cell, state.place)
    Text(
        // The title says when it is if they did not call it anything.
        if (state.label?.name == null) whereabouts else span(times, moment.window, now) + "\n" + whereabouts,
        style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** The server's sentence, and in it the [count] that this screen is about. What leads up to that gets a line of its own. */
@Composable
private fun Headline(sentence: String, count: IntRange? = null) {
    val huge = if (isLarge()) MaterialTheme.typography.displaySmallEmphasized else MaterialTheme.typography.displayLargeEmphasized
    val rest = MaterialTheme.typography.headlineSmall
    val colour = MaterialTheme.colorScheme.primary
    Text(
        buildAnnotatedString {
            if (count == null) return@buildAnnotatedString append(sentence)
            if (count.first > 0) appendLine(sentence.take(count.first).trimEnd())
            withStyle(SpanStyle(colour, fontSize = huge.fontSize, fontWeight = huge.fontWeight, letterSpacing = huge.letterSpacing)) { append(sentence.substring(count)) }
            append(sentence.drop(count.last + 1))
        },
        Modifier.semantics { heading() },
        style = rest.copy(lineHeight = TextUnit.Unspecified),
    )
}

@Composable
private fun isLarge() = LocalDensity.current.fontScale >= 1.5f

@Composable
private fun Wall(versions: Versions, before: Versions?, cell: CellPoint, times: LocalTimes, summary: String) {
    val count = versions.skies.size
    var chosen by rememberSaveable { mutableStateOf<Int?>(null) }
    val place = chosen?.takeIf { it < count }
    val position = place?.let { stringResource(R.string.moments_version, it + 1, count) }
    SkyWall(
        versions, before, cell, place, { chosen = it },
        summary = pluralStringResource(R.plurals.moments_wall, count, count, summary),
        chosenWords = position,
        modifier = Modifier.padding(vertical = 4.dp),
    )
    Surface(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainer) {
        Row(Modifier.padding(8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Step(R.drawable.ic_moments_chevron_left, R.string.moments_version_previous, enabled = place != null && place > 0) { chosen = place!! - 1 }
            Column(Modifier.weight(1f).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }, horizontalAlignment = Alignment.CenterHorizontally) {
                if (place == null) {
                    Text(stringResource(R.string.moments_wall_hint), style = MaterialTheme.typography.titleMedium)
                } else {
                    Text(position!!, style = MaterialTheme.typography.titleMediumEmphasized)
                    for (spell in versions.spells(place)) Text(words(spell, times), style = MaterialTheme.typography.bodyLarge)
                }
            }
            Step(R.drawable.ic_moments_chevron_right, R.string.moments_version_next, enabled = (place ?: -1) < count - 1) { chosen = (place ?: -1) + 1 }
        }
    }
}

/** What the wall shows, in words. */
@Composable
private fun Key(versions: Versions, before: Versions?, cell: CellPoint, times: LocalTimes) {
    Tally(versions, cell)
    if (before != null && (before.dry != versions.dry || before.of != versions.of)) {
        Text(stringResource(R.string.moments_before, before.dry, before.of), style = MaterialTheme.typography.bodyLarge)
    }
    val from = times.clock(versions.covers.from)
    val to = times.clock(versions.covers.to)
    Text(
        if (versions.stepH > 1) pluralStringResource(R.plurals.moments_wall_covers, versions.stepH, from, to, versions.stepH)
        else stringResource(R.string.moments_wall_covers_same, from, to),
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun Step(icon: Int, name: Int, enabled: Boolean, onClick: () -> Unit) =
    FilledTonalIconButton(onClick, IconButtonDefaults.shapes(), enabled = enabled) {
        Icon(painterResource(icon), stringResource(name))
    }

/** How many skies there are of each kind, each with a sample in the light of the wall, which makes it the key as well. */
@Composable
private fun Tally(versions: Versions, cell: CellPoint) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        for ((step, count) in versions.tally()) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                val sky = List(versions.steps!!) { step }
                StillSky(sky, versions.covers, cell, RoundedCornerShape(if (step == SkyStep.Dry) 14.dp else 6.dp), Modifier.size(36.dp))
                val words = when (step) {
                    SkyStep.Dry -> R.string.moments_tally_dry
                    SkyStep.Damp -> R.string.moments_tally_damp
                    SkyStep.Wet -> R.string.moments_tally_wet
                    SkyStep.Washout -> R.string.moments_tally_washout
                    SkyStep.Unknown -> R.string.moments_tally_unknown
                }
                Text(stringResource(words, count), style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}

/**
 * Empty frames. The versions are on their way or out of reach, and the server's lines say which. It can be hours, so
 * nothing here pretends to be loading.
 */
@Composable
private fun NoWall() = Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    val ink = MaterialTheme.colorScheme.outline
    Canvas(Modifier.fillMaxWidth().aspectRatio(3f)) {
        val gap = 6.dp.toPx()
        val side = (size.width - 5 * gap) / 6
        val frame = Stroke(1.5.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx())))
        for (place in 0 until 12) {
            val corner = Offset(place % 6 * (side + gap), place / 6 * (side + gap))
            drawRoundRect(ink, corner, Size(side, side), CornerRadius(side * 0.3f), frame)
        }
    }
    Text(stringResource(R.string.moments_no_wall), style = MaterialTheme.typography.bodyLarge)
}

@Composable
private fun NextLook(moment: Moment, times: LocalTimes, shown: Screen.Shown<*>) {
    val at = moment.nextLookAt
    val now = shown.now
    Text(
        when {
            at <= now -> if (shouldAskAgain(listOf(moment), shown.at, now)) stringResource(R.string.moments_looking_now) else return
            times.date(at) == times.date(now) -> stringResource(R.string.moments_look_again, times.clock(at))
            else -> stringResource(R.string.moments_look_again_day, LocalResources.current.day(times.day(at, now)), times.clock(at))
        },
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** Every notice there has been, whether or not they were allowed to be notifications. */
@Composable
private fun Story(moment: Moment, times: LocalTimes, now: Instant) {
    Heading(stringResource(R.string.moments_story))
    for (notice in moment.notices) {
        Column {
            Text(
                stringResource(R.string.moments_story_when, LocalResources.current.day(times.day(notice.at, now)), times.clock(notice.at)),
                style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(notice.line.words, style = MaterialTheme.typography.bodyLarge)
        }
    }
}

@Composable
private fun Stop(onStop: () -> Unit) {
    var asking by rememberSaveable { mutableStateOf(false) }
    OutlinedButton({ asking = true }, ButtonDefaults.shapes()) { Text(stringResource(R.string.moments_stop)) }
    if (!asking) return
    AlertDialog(
        onDismissRequest = { asking = false },
        title = { Text(stringResource(R.string.moments_stop_question)) },
        text = { Text(stringResource(R.string.moments_stop_about)) },
        confirmButton = {
            TextButton({
                asking = false
                onStop()
            }) { Text(stringResource(R.string.moments_stop)) }
        },
        dismissButton = { TextButton({ asking = false }) { Text(stringResource(R.string.cancel)) } },
    )
}
