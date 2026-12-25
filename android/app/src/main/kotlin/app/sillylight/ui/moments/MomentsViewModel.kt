package app.sillylight.ui.moments

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.MomentKind
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Suggestion
import app.sillylight.core.api.Suggestions
import app.sillylight.core.load.Screen
import app.sillylight.ui.common.whileWatched
import kotlin.time.Duration.Companion.days
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

data class MomentsState(
    val moments: Screen<Moments> = Screen.Loading,
    val suggestions: Screen<Suggestions> = Screen.Loading,
    val names: Map<NewMoment, String> = emptyMap(),
    /** Why the last tap did not work. */
    val problem: ApiError? = null,
)

@OptIn(ExperimentalCoroutinesApi::class)
class MomentsViewModel(private val container: AppContainer) : ViewModel() {
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val suggestAgain = Channel<Unit>(Channel.CONFLATED)
    private val problem = MutableStateFlow<ApiError?>(null)
    private val cell: Flow<CellPoint> =
        container.whereabouts.value.map { (it.place ?: AppContainer.GREENWICH).cell }.distinctUntilChanged()

    val state: StateFlow<MomentsState> = with(container) {
        val moments = Question("moments", Moments.serializer()) { install.moments() }
        combine(
            loader.watch(moments, again),
            cell.flatMapLatest { loader.watch(api.suggestions(it), suggestAgain) },
            labels.all,
            problem,
            ::MomentsState,
        ).whileWatched(viewModelScope, MomentsState())
    }

    fun watch(suggestion: Suggestion) = act {
        val cell = (container.whereabouts.value.value.place ?: AppContainer.GREENWICH).cell
        val moment = NewMoment(cell, suggestion.window, MomentKind.StaysDry)
        container.install.watch(moment).also {
            if (it is Reply.Ok) {
                container.labels.name(moment, suggestion.name)
                container.labels.tidy(before = container.clock.now() - KEPT_AFTER)
            }
        }
    }

    fun stopWatching(id: String) = act { container.install.stopWatching(id) }

    fun refresh() {
        again.trySend(Unit)
        suggestAgain.trySend(Unit)
    }

    private fun act(ask: suspend () -> Reply<*>) {
        viewModelScope.launch {
            problem.value = null
            val reply = ask()
            problem.value = (reply as? Reply.Failed)?.error
            if (reply is Reply.Ok) again.trySend(Unit)
        }
    }

    private companion object {
        /** The server shows a moment for this long after it has passed. */
        val KEPT_AFTER = 7.days
    }
}
