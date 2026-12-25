package app.sillylight.ui.patch

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Patch
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Season
import app.sillylight.core.load.Screen
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Failure
import app.sillylight.ui.common.MadeFrom
import app.sillylight.ui.common.Missing
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.Waiting
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import kotlinx.serialization.Serializable

@Serializable
data object PatchKey : NavKey

fun EntryProviderScope<NavKey>.patchEntries(container: AppContainer, navigator: Navigator) {
    entry<PatchKey> {
        val patch = viewModel { PatchViewModel(container) }
        val state by patch.state.collectAsStateWithLifecycle()
        PatchScreen(
            state = state,
            onExample = { patch.choose(EXAMPLE_PIN) },
            onRefresh = patch::refresh,
            onMakeAgain = patch::makeAgain,
            onForget = patch::forget,
            onSettings = { navigator.openMenu(SettingsKey) },
        )
    }
}

/** For now, real data as plain text, for a public garden instead of the user's own. */
@Composable
fun PatchScreen(
    state: PatchState,
    onExample: () -> Unit,
    onRefresh: () -> Unit,
    onMakeAgain: () -> Unit,
    onForget: () -> Unit,
    onSettings: () -> Unit,
) = Page(stringResource(R.string.tab_patch), onSettings) {
    item {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            when (state) {
                PatchState.None -> {
                    Text(stringResource(R.string.patch_about))
                    Button(onExample) { Text(stringResource(R.string.patch_example)) }
                }
                PatchState.Making -> Waiting(stringResource(R.string.patch_making))
                PatchState.Preparing -> Waiting(stringResource(R.string.patch_preparing))
                PatchState.NotCovered -> Text(stringResource(R.string.patch_not_covered))
                is PatchState.Failed -> Failure(state.error, onRefresh)
                is PatchState.Made -> {
                    PatchText(state.patch)
                    ScreenState(state.day, onRefresh) { DayText(it) }
                    OutlinedButton(onMakeAgain) { Text(stringResource(R.string.patch_make_again)) }
                }
            }
            if (state != PatchState.None) OutlinedButton(onForget) { Text(stringResource(R.string.patch_forget)) }
        }
    }
}

@Composable
private fun PatchText(patch: Patch) {
    Text(stringResource(R.string.patch_survey, patch.survey.name, patch.survey.flown))
    Text(stringResource(R.string.patch_open_sky, patch.points.first().skyPct))
}

@Composable
private fun DayText(shown: Screen.Shown<GardenDay>) {
    val resources = LocalResources.current
    val day = shown.value
    val times = remember(day.timeZone) { LocalTimes(day.timeZone) }
    MadeFrom(day.oldestAt, day.calibrated, shown.now)
    if (times.stillToday(day.from, shown.now)) for (line in day.lines) Text(line.words)
    else Text(stringResource(R.string.yesterdays_words))
    for (sun in day.windows) {
        Text(stringResource(R.string.patch_sun, resources.day(times.day(sun.from, shown.now)), times.clock(sun.from), times.clock(sun.to)))
    }
    Text(
        when (val season = day.season) {
            Season.AllYear -> stringResource(R.string.patch_all_year)
            Season.Never -> stringResource(R.string.patch_never)
            is Season.Leaves -> stringResource(R.string.patch_leaves, resources.day(times.day(season.earliest, shown.now)))
            is Season.Returns -> stringResource(R.string.patch_returns, resources.day(times.day(season.earliest, shown.now)))
            Season.TooManyGaps, Season.Unknown -> stringResource(R.string.patch_season_unknown)
        },
    )
    Missing(day.missing)
    Credits(day.sources)
}

/** A public landmark: the courtyard of the Royal Observatory in Greenwich. */
private val EXAMPLE_PIN = Pin(51.4779, -0.0015)
