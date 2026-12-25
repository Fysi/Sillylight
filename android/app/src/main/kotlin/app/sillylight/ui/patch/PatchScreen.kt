package app.sillylight.ui.patch

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.core.api.Pin
import app.sillylight.core.api.StandingOn
import app.sillylight.ui.moments.openNewMoment
import app.sillylight.ui.place.PlaceKey
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import app.sillylight.ui.shell.Tab
import kotlinx.datetime.LocalDate
import kotlinx.serialization.Serializable

@Serializable
data object PatchKey : NavKey

fun EntryProviderScope<NavKey>.patchEntries(container: AppContainer, navigator: Navigator) {
    entry<PatchKey> {
        val patch = viewModel { PatchViewModel(container) }
        val state by patch.state.collectAsStateWithLifecycle()
        val cross by patch.cross.collectAsStateWithLifecycle()
        PatchScreen(state, cross, remember(patch, navigator) { doors(patch, navigator) })
    }
}

/** Everything that somebody can do on this tab. */
class PatchDoors(
    val lookAround: (Pin, withinM: Float?) -> Unit = { _, _ -> },
    val search: () -> Unit = {},
    val moveCross: (Pin) -> Unit = {},
    val settle: () -> Unit = {},
    val confirm: () -> Unit = {},
    val standOn: (StandingOn) -> Unit = {},
    val show: (LocalDate?) -> Unit = {},
    val move: () -> Unit = {},
    val makeAgain: () -> Unit = {},
    val keepOld: () -> Unit = {},
    val forget: () -> Unit = {},
    val retry: () -> Unit = {},
    val now: () -> Unit = {},
    val watch: (LocalDate) -> Unit = {},
    val settings: () -> Unit = {},
)

private fun doors(patch: PatchViewModel, navigator: Navigator) = PatchDoors(
    lookAround = patch::lookAround,
    search = { navigator.open(PlaceKey) },
    moveCross = patch::moveCross,
    settle = patch::settle,
    confirm = patch::confirm,
    standOn = patch::standOn,
    show = patch::show,
    move = patch::move,
    makeAgain = patch::makeAgain,
    keepOld = patch::keepOld,
    forget = patch::forget,
    retry = patch::retry,
    now = { navigator.show(Tab.Now) },
    watch = navigator::openNewMoment,
    settings = { navigator.openMenu(SettingsKey) },
)

@Composable
fun PatchScreen(state: PatchState, cross: Pin?, doors: PatchDoors) = when (state) {
    PatchState.Opening -> PatchPage(doors.settings) {}
    is PatchState.Start -> StartScreen(state.place, doors)
    is PatchState.Waiting -> WaitingScreen(state, doors)
    is PatchState.NotCovered -> NotCoveredScreen(state.replaces, doors)
    is PatchState.Failed -> FailedScreen(state.error, state.replaces, doors)
    is PatchState.Placing -> if (cross != null) PlacingScreen(state, cross, doors) else PatchPage(doors.settings) {}
    is PatchState.Made -> MadeScreen(state, doors)
}
