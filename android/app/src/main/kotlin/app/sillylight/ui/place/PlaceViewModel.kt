package app.sillylight.ui.place

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceSearch
import app.sillylight.core.api.Reply
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

sealed interface PlaceState {
    data object Nothing : PlaceState
    data object Searching : PlaceState
    data class Failed(val error: ApiError) : PlaceState
    data class Found(val places: List<Place>) : PlaceState
}

class PlaceViewModel(private val container: AppContainer) : ViewModel() {
    private val found = MutableStateFlow<PlaceState>(PlaceState.Nothing)
    private var search: Job? = null

    val state: StateFlow<PlaceState> = found.asStateFlow()

    fun search(text: String) {
        search?.cancel()
        search = viewModelScope.launch {
            found.value = PlaceState.Searching
            found.value = when (val reply = container.api.search(PlaceSearch(AppContainer.REGION, text.trim()))) {
                is Reply.Ok -> PlaceState.Found(reply.value.places)
                is Reply.Failed -> PlaceState.Failed(reply.error)
            }
        }
    }

    /** Leaves the garden alone: people look at the weather elsewhere without moving house. */
    fun choose(place: Place) {
        // `whereabouts` finishes a change that has begun, so the screen can close at once.
        viewModelScope.launch { container.whereabouts.update { it.copy(place = place) } }
    }
}
