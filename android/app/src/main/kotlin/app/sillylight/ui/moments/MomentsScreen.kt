package app.sillylight.ui.moments

import android.content.res.Resources
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Window
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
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
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import kotlin.time.Instant
import kotlinx.serialization.Serializable

@Serializable
data object MomentsKey : NavKey

fun EntryProviderScope<NavKey>.momentsEntries(container: AppContainer, navigator: Navigator) {
    entry<MomentsKey> {
        val moments = viewModel { MomentsViewModel(container) }
        val state by moments.state.collectAsStateWithLifecycle()
        MomentsScreen(
            state = state,
            onRefresh = moments::refresh,
            onWatch = moments::watch,
            onStop = moments::stopWatching,
            onSettings = { navigator.openMenu(SettingsKey) },
        )
    }
}

/** For now, real data as plain text. */
@Composable
fun MomentsScreen(
    state: MomentsState,
    onRefresh: () -> Unit,
    onWatch: (Suggestion) -> Unit,
    onStop: (String) -> Unit,
    onSettings: () -> Unit,
) = Page(stringResource(R.string.tab_moments), onSettings) {
    item {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            state.problem?.let { Text(LocalResources.current.error(it), color = MaterialTheme.colorScheme.error) }
            ScreenState(state.moments, onRefresh) { shown ->
                if (shown.value.moments.isEmpty()) Text(stringResource(R.string.moments_none))
                for (moment in shown.value.moments) MomentText(moment, state.names[moment.asked], shown.at, shown.now) { onStop(moment.id) }
            }
            Heading(stringResource(R.string.moments_suggestions))
            ScreenState(state.suggestions, onRefresh) { shown ->
                val times = remember(shown.value.timeZone) { LocalTimes(shown.value.timeZone) }
                for (suggestion in shown.value.suggestions.filter { it.window.from > shown.now }) {
                    Text("${suggestion.name}, ${LocalResources.current.span(times, suggestion.window, shown.now, times.clock(suggestion.window.from), times.clock(suggestion.window.to))}")
                    OutlinedButton({ onWatch(suggestion) }) { Text(stringResource(R.string.moments_watch, suggestion.name)) }
                }
                Credits(shown.value.sources)
            }
        }
    }
}

@Composable
private fun MomentText(moment: Moment, name: String?, at: Instant, now: Instant, onStop: () -> Unit) {
    val times = remember(moment.timeZone) { LocalTimes(moment.timeZone) }
    val title = name ?: stringResource(R.string.moments_unnamed)
    Card(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = MaterialTheme.typography.titleMediumEmphasized)
            Text(LocalResources.current.span(times, moment.window, now, times.clock(moment.window.from), times.clock(moment.window.to)))
            if (times.stillToday(at, now)) for (line in moment.lines) Text(line.words)
            else Text(stringResource(R.string.yesterdays_words))
            Missing(moment.missing)
            Button(onStop) { Text(stringResource(R.string.moments_stop, title)) }
            Credits(moment.sources)
        }
    }
}

/** Like "Fri 1 Jan, 12pm to 4pm". */
private fun Resources.span(times: LocalTimes, window: Window, now: Instant, from: String, to: String) =
    getString(R.string.moments_span, day(times.day(window.from, now)), from, to)
