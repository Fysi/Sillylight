package app.sillylight.ui.moments

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.MomentKind
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.Place
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.worthWatching
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import kotlinx.datetime.LocalDate

data class MomentsState(
    val moments: Screen<Moments> = Screen.Loading,
    val suggestions: Screen<Suggestions> = Screen.Loading,
    val labels: Map<NewMoment, MomentLabel> = emptyMap(),
    /** Where a new moment would be. */
    val place: Place = AppContainer.GREENWICH,
    val saving: Saving = Saving.No,
)

/** What became of the last tap on "Watch it". */
sealed interface Saving {
    data object No : Saving
    data object Now : Saving
    data class Failed(val error: ApiError) : Saving
}

val AppContainer.place: Flow<Place> get() = whereabouts.value.map { it.place ?: AppContainer.GREENWICH }.distinctUntilChanged()

/** A day that is worth watching. */
data class Offer(val name: String, val day: LocalDate)

/** What Moments offers first. Null until that is known, and when there is nothing. */
@OptIn(ExperimentalCoroutinesApi::class)
fun AppContainer.nextOffer(): Flow<Offer?> = place.map { it.cell }.distinctUntilChanged().flatMapLatest { cell ->
    combine(watch.list(Channel(Channel.CONFLATED)), loader.watch(api.suggestions(cell), Channel())) { watched, suggested ->
        val offers = (suggested as? Screen.Shown)?.takeIf { watched != Screen.Loading } ?: return@combine null
        offers.value.suggestions.worthWatching((watched as? Screen.Shown)?.value?.moments.orEmpty(), cell, offers.now).firstOrNull()
            ?.let { Offer(it.name, LocalTimes(offers.value.timeZone).date(it.window.from)) }
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class MomentsViewModel(private val container: AppContainer) : ViewModel() {
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val suggestAgain = Channel<Unit>(Channel.CONFLATED)
    private val saving = MutableStateFlow<Saving>(Saving.No)
    private val savedOnes = Channel<String>(Channel.CONFLATED)

    /** The id of each moment that was saved here, once. */
    val saved: Flow<String> = savedOnes.receiveAsFlow()

    val state: StateFlow<MomentsState> = with(container) {
        combine(
            watch.list(again),
            place.map { it.cell }.distinctUntilChanged().flatMapLatest { loader.watch(api.suggestions(it), suggestAgain) },
            labels.all,
            place,
            saving,
            ::MomentsState,
        ).whileWatched(viewModelScope, MomentsState())
    }

    fun watch(suggestion: Suggestion) {
        val place = state.value.place
        if (saving.value == Saving.Now) return // A double tap.
        saving.value = Saving.Now
        viewModelScope.launch {
            val moment = NewMoment(place.cell, suggestion.window, MomentKind.StaysDry)
            saving.value = when (val reply = container.watch.start(moment, MomentLabel(suggestion.name, place.name))) {
                is Reply.Ok -> Saving.No.also { savedOnes.trySend(reply.value.id) }
                is Reply.Failed -> Saving.Failed(reply.error)
            }
        }
    }

    fun refresh() {
        again.trySend(Unit)
        suggestAgain.trySend(Unit)
    }
}
