package app.sillylight.ui.place

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceSearch
import app.sillylight.core.place.Finding
import app.sillylight.core.place.Search
import app.sillylight.core.place.forgetting
import app.sillylight.core.place.lookingAt
import app.sillylight.core.place.search
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

data class PlaceState(val search: Search, val recent: List<Place>)

class PlaceViewModel(private val container: AppContainer) : ViewModel() {
    private val typed = MutableStateFlow("")
    private val again = MutableSharedFlow<Unit>()

    val state: StateFlow<PlaceState> = combine(
        search(typed, again) { container.api.search(PlaceSearch(AppContainer.REGION, it)) },
        container.whereabouts.value,
    ) { search, whereabouts -> PlaceState(search, whereabouts.recent) }
        .whileWatched(viewModelScope, PlaceState(Search(Finding.Nothing, busy = false), container.whereabouts.value.value.recent))

    /** What is in the box so far. */
    fun type(text: String) {
        typed.value = text
    }

    fun tryAgain() {
        viewModelScope.launch { again.emit(Unit) }
    }

    /** Leaves the garden alone: people look at the weather elsewhere without moving house. */
    fun choose(place: Place) {
        // `whereabouts` finishes a change that has begun, so the screen can close at once.
        viewModelScope.launch { container.whereabouts.update { it.lookingAt(place) } }
    }

    fun forget(place: Place) {
        viewModelScope.launch { container.whereabouts.update { it.forgetting(place) } }
    }
}
