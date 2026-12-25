package app.sillylight.ui.moments

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.Place
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Versions
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.asked
import app.sillylight.core.load.Screen
import app.sillylight.core.load.map
import app.sillylight.ui.common.whileWatched
import kotlin.time.Instant
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch

data class MomentState(
    /** Null inside when the server has no such moment any more. */
    val moment: Screen<Moment?> = Screen.Loading,
    val label: MomentLabel? = null,
    /** Where they are looking, whose name may fit a moment without one. */
    val place: Place = AppContainer.GREENWICH,
    /** The wall as it was when they were last here. */
    val before: Versions? = null,
    val answeredAboutNews: Boolean = false,
    /** Why it could not be stopped. */
    val problem: ApiError? = null,
)

class MomentViewModel(private val container: AppContainer, private val id: String) : ViewModel() {
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val problem = MutableStateFlow<ApiError?>(null)
    private val stoppedOnes = Channel<Unit>(Channel.CONFLATED)

    /** Before anything is on show, because being seen changes it. */
    private val before = container.watch.following.value.moments[id]?.seen

    /** Once, when it is no longer being watched. */
    val stopped: Flow<Unit> = stoppedOnes.receiveAsFlow()

    val state: StateFlow<MomentState> = with(container) {
        combine(watch.list(again, open = id).map(::mine), labels.all, place, watch.following, problem) { moment, labels, place, following, problem ->
            val label = (moment as? Screen.Shown)?.value?.let { labels[it.asked] }
            MomentState(moment, label, place, before, following.answeredAboutNews, problem)
        }.whileWatched(viewModelScope, MomentState())
    }

    /** How old the first copy without this moment was. */
    private var absentAt: Instant? = null

    /** A copy from before it was saved does not have it. Only a newer one can say that it is gone. */
    private fun mine(all: Screen<Moments>): Screen<Moment?> {
        val mine = all.map { list -> list.moments.find { it.id == id } }
        if (mine !is Screen.Shown || mine.value != null) return mine
        val first = absentAt ?: mine.at.also {
            absentAt = it
            again.trySend(Unit)
        }
        if (mine.at > first) return mine
        return (mine as? Screen.Stale)?.error?.let { Screen.Failed(it) } ?: Screen.Loading
    }

    fun stop() {
        viewModelScope.launch {
            problem.value = null
            when (val reply = container.watch.stop(id)) {
                is Reply.Ok -> stoppedOnes.trySend(Unit)
                is Reply.Failed -> problem.value = reply.error
            }
        }
    }

    fun answeredAboutNews() {
        viewModelScope.launch { container.watch.answeredAboutNews() }
    }

    fun refresh() {
        again.trySend(Unit)
    }
}
