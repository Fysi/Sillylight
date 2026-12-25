package app.sillylight.ui.moments

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Place
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.DayAndHours
import app.sillylight.core.moments.inOrder
import app.sillylight.core.moments.isOver
import app.sillylight.core.moments.steps
import app.sillylight.core.moments.worthWatching
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.error
import app.sillylight.ui.common.words
import app.sillylight.ui.place.PlaceKey
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import app.sillylight.ui.shell.Tab
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.daysUntil
import kotlinx.serialization.Serializable

@Serializable
data object MomentsKey : NavKey

/** One moment, by the server's random id, which says nothing about what or where it is. */
@Serializable
data class MomentKey(val id: String) : NavKey

/** [day] is null for a day of their own. */
@Serializable
data class NewMomentKey(val day: LocalDate?) : NavKey

/** From a notification, wherever they were. */
fun Navigator.openMoment(id: String) = openInMoments(MomentKey(id))

/** A new moment on a day that was suggested somewhere else. */
fun Navigator.openNewMoment(day: LocalDate) = openInMoments(NewMomentKey(day))

private fun Navigator.openInMoments(key: NavKey) {
    show(Tab.Moments)
    if (top == key) return
    show(Tab.Moments) // Back to the list, so that going back does not lead through other moments.
    open(key)
}

fun EntryProviderScope<NavKey>.momentsEntries(container: AppContainer, navigator: Navigator) {
    entry<MomentsKey> {
        val moments = viewModel { MomentsViewModel(container) }
        val state by moments.state.collectAsStateWithLifecycle()
        LaunchedEffect(moments, navigator) { moments.saved.collect { navigator.open(MomentKey(it)) } }
        MomentsScreen(
            state = state,
            onRefresh = moments::refresh,
            onOpen = { navigator.open(MomentKey(it)) },
            onWatch = moments::watch,
            onChange = { navigator.open(NewMomentKey(it)) },
            onSettings = { navigator.openMenu(SettingsKey) },
        )
    }
    entry<NewMomentKey> { key ->
        val new = viewModel { NewMomentViewModel(container, key.day) }
        val state by new.state.collectAsStateWithLifecycle()
        LaunchedEffect(new, navigator) {
            new.saved.collect {
                navigator.back()
                navigator.open(MomentKey(it))
            }
        }
        NewMomentScreen(
            state = state,
            name = new.name,
            onRefresh = new::refresh,
            onDay = new::pickDay,
            onHours = new::pickHours,
            onPlace = { navigator.open(PlaceKey) },
            onSave = new::save,
            onBack = navigator::back,
        )
    }
    entry<MomentKey> { key ->
        val moment = viewModel { MomentViewModel(container, key.id) }
        val state by moment.state.collectAsStateWithLifecycle()
        LaunchedEffect(moment, navigator) { moment.stopped.collect { navigator.back() } }
        MomentScreen(state, moment::refresh, moment::stop, moment::answeredAboutNews, navigator::back)
    }
}

@Composable
fun MomentsScreen(
    state: MomentsState,
    onRefresh: () -> Unit,
    onOpen: (String) -> Unit,
    onWatch: (Suggestion) -> Unit,
    onChange: (LocalDate?) -> Unit,
    onSettings: () -> Unit,
) = Page(stringResource(R.string.tab_moments), onSettings) {
    val watched = (state.moments as? Screen.Shown)?.value?.moments
    // With nothing to look at yet, the first thing on the page is the way to change that.
    if (watched?.isEmpty() == true) {
        item { Text(stringResource(R.string.moments_none), style = MaterialTheme.typography.bodyLarge) }
    } else {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ScreenState(state.moments, onRefresh) { shown ->
                    for (moment in shown.value.moments.inOrder(shown.now)) {
                        MomentCard(moment, state.labels[moment.asked], state.place, shown.at, shown.now) { onOpen(moment.id) }
                    }
                }
            }
        }
    }
    item {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            // Its age only matters if there is nothing newer, and then the list above has said so.
            val suggestions = state.suggestions as? Screen.Shown
            if (suggestions == null) {
                Heading(stringResource(R.string.moments_suggestions))
                ScreenState(state.suggestions, onRefresh) {}
            } else {
                Choices(suggestions, watched.orEmpty(), state, onWatch, onChange)
            }
        }
    }
}

@Composable
private fun ColumnScope.Choices(
    shown: Screen.Shown<Suggestions>,
    watched: List<Moment>,
    state: MomentsState,
    onWatch: (Suggestion) -> Unit,
    onChange: (LocalDate?) -> Unit,
) {
    val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
    val offers = shown.value.suggestions.worthWatching(watched, state.place.cell, shown.now)
    offers.firstOrNull()?.let { next ->
        NextUp(next, times, shown.now, state.place, state.saving, { onWatch(next) }, { onChange(times.date(next.window.from)) })
    }
    // Above the suggestions, because there can be a dozen of those.
    FilledTonalButton({ onChange(null) }, ButtonDefaults.shapes()) { Text(stringResource(R.string.moments_another)) }
    if (offers.size > 1) Heading(stringResource(R.string.moments_suggestions))
    for (offer in offers.drop(1)) {
        Card({ onChange(times.date(offer.window.from)) }, Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large, colors = quietCard()) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 14.dp)) {
                Text(offer.name, style = MaterialTheme.typography.titleMediumEmphasized)
                Text(span(times, offer.window, shown.now), style = MaterialTheme.typography.bodyMedium)
                OneDay(offer, times, state.place, Modifier.padding(top = 10.dp).height(20.dp))
            }
        }
    }
    Credits(shown.value.sources)
}

/** The next day worth watching, one tap away. */
@Composable
private fun NextUp(
    suggestion: Suggestion,
    times: LocalTimes,
    now: Instant,
    place: Place,
    saving: Saving,
    onWatch: () -> Unit,
    onChange: () -> Unit,
) {
    Card(
        Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.extraLargeIncreased,
        colors = CardDefaults.cardColors(MaterialTheme.colorScheme.primaryContainer, MaterialTheme.colorScheme.onPrimaryContainer),
    ) {
        Column(Modifier.padding(24.dp)) {
            val days = times.date(now).daysUntil(times.date(suggestion.window.from))
            Text(
                if (days < 2) stringResource(R.string.moments_next) else pluralStringResource(R.plurals.moments_next_in, days, days),
                style = MaterialTheme.typography.labelLargeEmphasized,
            )
            Text(suggestion.name, Modifier.padding(top = 4.dp, bottom = 12.dp), style = MaterialTheme.typography.displaySmallEmphasized)
            Text(span(times, suggestion.window, now), style = MaterialTheme.typography.titleMedium)
            Text(place.name, style = MaterialTheme.typography.bodyMedium)
            // Sunrise and sunset can be the very colour of this card.
            Surface(Modifier.padding(vertical = 16.dp), shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surface) {
                OneDay(suggestion, times, place, Modifier.padding(16.dp).height(48.dp))
            }
            WatchIt(saving, onWatch) {
                FilledTonalButton(onChange, ButtonDefaults.shapesFor(LARGE), Modifier.heightIn(min = LARGE)) {
                    Text(stringResource(R.string.moments_change))
                }
            }
        }
    }
}

/** How much of the light of that day it has, from midnight to midnight: the same picture as where the hours are picked. */
@Composable
private fun OneDay(suggestion: Suggestion, times: LocalTimes, place: Place, modifier: Modifier) =
    DayOfLight(DayAndHours.of(suggestion.window, times), times, place.cell, until = 24, modifier.fillMaxWidth())

/** The button that saves, what is happening after a tap on it, and why that did not work. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WatchIt(saving: Saving, onWatch: () -> Unit, enabled: Boolean = true, beside: @Composable () -> Unit = {}) {
    (saving as? Saving.Failed)?.let {
        Text(LocalResources.current.error(it.error), Modifier.padding(bottom = 12.dp), color = MaterialTheme.colorScheme.error)
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(
            onWatch, ButtonDefaults.shapesFor(LARGE), Modifier.heightIn(min = LARGE),
            enabled = enabled && saving != Saving.Now,
            contentPadding = ButtonDefaults.contentPaddingFor(LARGE),
        ) {
            if (saving == Saving.Now) LoadingIndicator(Modifier.size(28.dp).padding(end = 8.dp), LocalContentColor.current)
            Text(stringResource(R.string.moments_watch), style = ButtonDefaults.textStyleFor(LARGE))
        }
        beside()
    }
}

/** One moment on the list: what it is, how its versions look side by side, and what the server says about it. */
@Composable
private fun MomentCard(moment: Moment, label: MomentLabel?, place: Place, at: Instant, now: Instant, onClick: () -> Unit) {
    val times = remember(moment.timeZone) { LocalTimes(moment.timeZone) }
    Card(onClick, Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.extraLarge, colors = quietCard()) {
        moment.versions?.takeIf { it.steps != null }?.let {
            Panorama(it, moment.cell, RectangleShape, Modifier.fillMaxWidth().height(96.dp))
        }
        Column(Modifier.padding(horizontal = 20.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title(label, times, moment.window), style = MaterialTheme.typography.headlineSmallEmphasized)
            val whereabouts = placeName(label, moment.cell, place)
            Text(
                if (label?.name == null) whereabouts else span(times, moment.window, now) + "\n" + whereabouts,
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(6.dp))
            when {
                moment.isOver(now) -> Text(stringResource(R.string.moments_over), style = MaterialTheme.typography.titleMedium)
                times.stillToday(at, now) -> moment.lines.firstOrNull()?.let {
                    Text(it.words, style = MaterialTheme.typography.titleMedium)
                }
                else -> Text(stringResource(R.string.yesterdays_words))
            }
        }
    }
}

@Composable
private fun quietCard() = CardDefaults.cardColors(MaterialTheme.colorScheme.surfaceContainer, MaterialTheme.colorScheme.onSurface)

private val LARGE = ButtonDefaults.MediumContainerHeight
