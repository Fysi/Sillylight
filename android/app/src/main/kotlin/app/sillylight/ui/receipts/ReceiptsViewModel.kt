package app.sillylight.ui.receipts

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.NewReport
import app.sillylight.core.api.Place
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Reply
import app.sillylight.core.load.Screen
import app.sillylight.core.receipts.HomeQuestion
import app.sillylight.core.receipts.questionNow
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.whileWatched
import app.sillylight.ui.moments.place
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

data class ReceiptsState(
    val receipts: Screen<Receipts> = Screen.Loading,
    val place: Place = AppContainer.GREENWICH,
    val asking: Asking = Asking.Nothing,
)

/** A question about what they can see from their window and we cannot. */
sealed interface Asking {
    data object Nothing : Asking
    data class About(val question: HomeQuestion, val sending: Boolean = false, val error: ApiError? = null) : Asking
    data object Answered : Asking
}

@OptIn(ExperimentalCoroutinesApi::class)
class ReceiptsViewModel(private val container: AppContainer) : ViewModel() {
    private val refresh = Channel<Unit>(Channel.CONFLATED)

    /** What became of the last tap. Null before the first. */
    private val tapped = MutableStateFlow<Asking?>(null)

    val state: StateFlow<ReceiptsState> = with(container) {
        combine(
            place.flatMapLatest { here -> loader.watch(api.receipts(here.cell), refresh).map { here to it } },
            answered.value,
            tapped,
        ) { (here, receipts), answered, tapped ->
            val question = (receipts as? Screen.Shown)?.let { questionNow(it.now, LocalTimes(it.value.timeZone), answered) }
            val asking = when {
                tapped is Asking.About && (tapped.sending || tapped.question == question) -> tapped
                question != null -> Asking.About(question)
                tapped == Asking.Answered -> tapped
                else -> Asking.Nothing
            }
            ReceiptsState(receipts, here, asking)
        }.whileWatched(viewModelScope, ReceiptsState())
    }

    fun refresh() {
        refresh.trySend(Unit)
    }

    fun answer(question: HomeQuestion, yes: Boolean) {
        if ((tapped.value as? Asking.About)?.sending == true) return // A double tap.
        val cell = state.value.place.cell
        tapped.value = Asking.About(question, sending = true)
        viewModelScope.launch {
            val now = container.clock.now()
            when (val reply = container.install.report(NewReport(cell, now, if (yes) question.yes else question.no))) {
                is Reply.Ok -> {
                    container.answered.update { it.copy(at = it.at + (question to now)) }
                    tapped.value = Asking.Answered
                }
                is Reply.Failed -> tapped.value = Asking.About(question, error = reply.error)
            }
        }
    }
}
