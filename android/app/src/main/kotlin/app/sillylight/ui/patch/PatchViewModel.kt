package app.sillylight.ui.patch

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Patch
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.PatchRequest
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.api.SunRequest
import app.sillylight.core.load.Screen
import app.sillylight.core.store.Garden
import app.sillylight.ui.common.whileWatched
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

sealed interface PatchState {
    /** No pin yet. */
    data object None : PatchState
    data object Making : PatchState

    /** The scan of this area is on its way to the server, which can take a while. */
    data object Preparing : PatchState
    data object NotCovered : PatchState
    data class Failed(val error: ApiError) : PatchState
    data class Made(val patch: Patch, val day: Screen<GardenDay>) : PatchState
}

@OptIn(ExperimentalCoroutinesApi::class)
class PatchViewModel(private val container: AppContainer) : ViewModel() {
    private val refresh = Channel<Unit>(Channel.CONFLATED)

    val state: StateFlow<PatchState> = container.whereabouts.value.map { it.garden }.distinctUntilChanged().flatMapLatest { garden ->
        val patch = garden?.patch
        when {
            garden == null -> flowOf(PatchState.None)
            patch == null -> make(garden)
            else -> container.loader.watch(sun(garden.pin, patch), refresh).map { PatchState.Made(patch, it) }
        }
    }.whileWatched(viewModelScope, PatchState.Making)

    /** Keeps the pin first, so that a scan which takes a while is asked for again next time. */
    fun choose(pin: Pin) = change(Garden(pin))

    fun makeAgain() {
        container.whereabouts.value.value.garden?.let { change(Garden(it.pin, it.standingOn)) }
    }

    /** Also what the server said about it. */
    fun forget() {
        val patch = container.whereabouts.value.value.garden?.patch
        change(null)
        if (patch != null) viewModelScope.launch(Dispatchers.IO) { container.replies.delete(sunKey(patch)) }
    }

    fun refresh() {
        refresh.trySend(Unit)
    }

    private fun change(garden: Garden?) {
        viewModelScope.launch { container.whereabouts.update { it.copy(garden = garden) } }
    }

    private fun make(garden: Garden): Flow<PatchState> = flow {
        while (true) {
            emit(PatchState.Making)
            when (val reply = container.api.patch(PatchRequest(garden.pin, garden.standingOn))) {
                is Reply.Failed -> emit(PatchState.Failed(reply.error))
                is Reply.Ok -> when (val value = reply.value) {
                    is PatchReply.Ready -> {
                        // Unless the user has moved or deleted the pin while we waited.
                        container.whereabouts.update {
                            if (it.garden === garden) it.copy(garden = Garden(garden.pin, garden.standingOn, value.patch)) else it
                        }
                        return@flow
                    }
                    PatchReply.NotCovered -> emit(PatchState.NotCovered)
                    is PatchReply.Preparing -> {
                        wait(value.retryAfterSecs)
                        continue
                    }
                    is PatchReply.SourceBusy -> {
                        wait(value.retryAfterSecs)
                        continue
                    }
                    PatchReply.Unknown -> emit(PatchState.Failed(ApiError.Unreadable(requestId = null)))
                }
            }
            refresh.receive()
        }
    }

    private suspend fun FlowCollector<PatchState>.wait(seconds: Int) {
        emit(PatchState.Preparing)
        delay(seconds.seconds.coerceIn(SHORTEST_WAIT, LONGEST_WAIT))
    }

    /** The pin and the patch are in the question and not in the name of its copy. */
    private fun sunKey(patch: Patch) = "sun ${patch.madeAt}"

    private fun sun(pin: Pin, patch: Patch) = Question(sunKey(patch), GardenDay.serializer()) {
        container.api.sun(SunRequest(pin.cell, patch))
    }

    private companion object {
        val SHORTEST_WAIT = 5.seconds
        val LONGEST_WAIT = 600.seconds
    }
}
