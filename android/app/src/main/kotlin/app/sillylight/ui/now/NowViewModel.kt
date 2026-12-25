package app.sillylight.ui.now

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Patch
import app.sillylight.core.api.Place
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.core.now.answersFor
import app.sillylight.core.now.patchAt
import app.sillylight.core.place.lookingAt
import app.sillylight.core.store.Whereabouts
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch

/** Everything about one place, so that a new place never appears above the old one's weather. */
data class NowState(
    val place: Place,
    /** False while we show Greenwich because nobody has chosen a place. */
    val chosen: Boolean,
    val forecast: Screen<Forecast> = Screen.Loading,
    val outlook: Screen<Outlook> = Screen.Loading,
    val answers: Screen<Answers> = Screen.Loading,
    /** How we did there lately, for somebody who has just told us where they live. Null for everybody else. */
    val fortnight: Screen<Receipts>? = null,
    /** The official page, when there is no forecast to lead to it. */
    val warningsUrl: String? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class NowViewModel(private val container: AppContainer) : ViewModel() {
    private val refreshes = List(5) { Channel<Unit>(Channel.CONFLATED) }

    /** The patch that the last answers were asked for with. */
    private var askedWith: Patch? = null

    val state: StateFlow<NowState> = container.whereabouts.value.map(::Asked).distinctUntilChanged().flatMapLatest(::watch)
        .whileWatched(viewModelScope, Asked(container.whereabouts.value.value).let { NowState(it.place, it.chosen) })

    private fun watch(asked: Asked): Flow<NowState> = with(container) {
        val cell = asked.place.cell
        asked.patch?.let { patch ->
            // The copy on the phone is for the garden as it was before.
            if (askedWith != null && askedWith != patch) refreshes[2].trySend(Unit)
            askedWith = patch
        }
        val lost = MutableStateFlow(false)
        combine(
            loader.watch(api.forecast(cell), refreshes[0]).onEach { lost.value = it is Screen.Failed },
            loader.watch(api.outlook(cell), refreshes[1]),
            loader.watch(asked.patch?.let { api.answersFor(it, cell) } ?: api.answers(cell), refreshes[2]),
            if (asked.isNew) loader.watch(api.receipts(cell), refreshes[3]) else flowOf(null),
            lost.flatMapLatest { if (it) warningsUrl() else flowOf(null) },
        ) { forecast, outlook, answers, fortnight, url -> NowState(asked.place, asked.chosen, forecast, outlook, answers, fortnight, url) }
    }

    private fun warningsUrl(): Flow<String?> = with(container) {
        loader.watch(api.regions(), refreshes[4]).map { regions ->
            (regions as? Screen.Shown)?.value?.regions?.firstOrNull { it.id == AppContainer.REGION }?.warningsUrl
        }
    }

    fun refresh() {
        for (refresh in refreshes) refresh.trySend(Unit)
    }

    fun lookAt(place: Place) {
        viewModelScope.launch { container.whereabouts.update { it.lookingAt(place) } }
    }

    /** They have seen how we did. */
    fun welcomed() {
        viewModelScope.launch { container.whereabouts.update { it.copy(welcomed = true) } }
    }

    /** The part of what the phone knows that changes what to ask. A `Place` has no equality of its own. */
    private class Asked(whereabouts: Whereabouts) {
        val place = whereabouts.place ?: AppContainer.GREENWICH
        val chosen = whereabouts.place != null
        val isNew = chosen && !whereabouts.welcomed
        val patch = whereabouts.patchAt(place.cell)

        private val all = listOf(place.name, place.cell, chosen, isNew, patch)
        override fun equals(other: Any?) = other is Asked && other.all == all
        override fun hashCode() = all.hashCode()
    }
}
