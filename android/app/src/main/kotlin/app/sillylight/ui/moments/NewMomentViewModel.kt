package app.sillylight.ui.moments

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.MomentKind
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.Place
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Suggestions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.DayAndHours
import app.sillylight.core.moments.nextSaturday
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
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.datetime.LocalDate

data class NewMomentState(
    /** Also says what the time is at that place, without which there are no hours to pick. */
    val suggestions: Screen<Suggestions> = Screen.Loading,
    /** Null until the suggestions are there. */
    val chosen: DayAndHours? = null,
    val place: Place = AppContainer.GREENWICH,
    val saving: Saving = Saving.No,
)

/** [day] is what to start with, if they came from a suggestion. */
@OptIn(ExperimentalCoroutinesApi::class)
class NewMomentViewModel(private val container: AppContainer, private val day: LocalDate?) : ViewModel() {
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val chosen = MutableStateFlow<DayAndHours?>(null)
    private val saving = MutableStateFlow<Saving>(Saving.No)
    private val savedOnes = Channel<String>(Channel.CONFLATED)

    /** Here and not with the screen, because Android writes what a screen saves to disk, and this is their business. */
    val name = TextFieldState()

    /** The id of the new moment, once. */
    val saved: Flow<String> = savedOnes.receiveAsFlow()

    val state: StateFlow<NewMomentState> = with(container) {
        combine(
            place.map { it.cell }.distinctUntilChanged()
                .flatMapLatest { loader.watch(api.suggestions(it), again) }
                .onEach { if (it is Screen.Shown && chosen.value == null) begin(it.value) },
            chosen, place, saving, ::NewMomentState,
        ).whileWatched(viewModelScope, NewMomentState())
    }

    private fun begin(suggestions: Suggestions) {
        val times = LocalTimes(suggestions.timeZone)
        val date = day ?: nextSaturday(container.clock.now(), times)
        val suggested = suggestions.on(date)
        chosen.value = suggested?.let { DayAndHours.of(it.window, times) } ?: DayAndHours(date, from = 10, to = 18)
        name.setTextAndPlaceCursorAtEnd(suggested?.name.orEmpty())
    }

    fun pickDay(date: LocalDate) {
        val suggestions = (state.value.suggestions as? Screen.Shown)?.value ?: return
        chosen.update { it?.copy(date = date) }
        // A name that came with a day goes with it. One that they wrote themselves stays.
        if (name.text.isEmpty() || suggestions.suggestions.any { it.name.contentEquals(name.text) }) {
            name.setTextAndPlaceCursorAtEnd(suggestions.on(date)?.name.orEmpty())
        }
    }

    fun pickHours(hours: DayAndHours) {
        chosen.value = hours
    }

    fun save() {
        val now = state.value
        val times = LocalTimes((now.suggestions as? Screen.Shown)?.value?.timeZone ?: return)
        val window = now.chosen?.window(times) ?: return
        if (saving.value == Saving.Now) return // A double tap.
        saving.value = Saving.Now
        viewModelScope.launch {
            val moment = NewMoment(now.place.cell, window, MomentKind.StaysDry)
            val label = MomentLabel(name.text.trim().toString().ifEmpty { null }, now.place.name)
            saving.value = when (val reply = container.watch.start(moment, label)) {
                is Reply.Ok -> Saving.No.also { savedOnes.trySend(reply.value.id) }
                is Reply.Failed -> Saving.Failed(reply.error)
            }
        }
    }

    fun refresh() {
        again.trySend(Unit)
    }

    private fun Suggestions.on(date: LocalDate) = LocalTimes(timeZone).let { times -> suggestions.find { times.date(it.window.from) == date } }
}
