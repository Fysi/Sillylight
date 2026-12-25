package app.sillylight.ui.now

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Place
import app.sillylight.core.load.Screen
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map

/** Everything about one place, so that a new place never appears above the old one's weather. */
data class NowState(
    val place: Place,
    val forecast: Screen<Forecast> = Screen.Loading,
    val outlook: Screen<Outlook> = Screen.Loading,
    val answers: Screen<Answers> = Screen.Loading,
)

@OptIn(ExperimentalCoroutinesApi::class)
class NowViewModel(container: AppContainer) : ViewModel() {
    private val refreshes = List(3) { Channel<Unit>(Channel.CONFLATED) }

    val state: StateFlow<NowState> = with(container) {
        whereabouts.value.map { it.place ?: AppContainer.GREENWICH }.distinctUntilChangedBy { it.name to it.cell }.flatMapLatest { place ->
            combine(
                loader.watch(api.forecast(place.cell), refreshes[0]),
                loader.watch(api.outlook(place.cell), refreshes[1]),
                loader.watch(api.answers(place.cell), refreshes[2]),
            ) { forecast, outlook, answers -> NowState(place, forecast, outlook, answers) }
        }.whileWatched(viewModelScope, NowState(whereabouts.value.value.place ?: AppContainer.GREENWICH))
    }

    fun refresh() {
        for (refresh in refreshes) refresh.trySend(Unit)
    }
}
