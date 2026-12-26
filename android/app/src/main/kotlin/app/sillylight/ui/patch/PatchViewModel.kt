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
import app.sillylight.core.api.Place
import app.sillylight.core.api.PreviewReply
import app.sillylight.core.api.PreviewRequest
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.api.StandingOn
import app.sillylight.core.api.SunRequest
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.LitDay
import app.sillylight.core.patch.Scan
import app.sillylight.core.patch.Skylines
import app.sillylight.core.patch.SunDay
import app.sillylight.core.patch.Terrain
import app.sillylight.core.patch.skylines
import app.sillylight.core.patch.unpack
import app.sillylight.core.store.Garden
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.whileWatched
import app.sillylight.ui.moments.Offer
import app.sillylight.ui.moments.nextOffer
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.datetime.LocalDate

/** A scan, ready to be drawn. */
class Surroundings(val scan: Scan, val terrain: Terrain)

sealed interface PatchState {
    /** For the blink in which the phone reads what it knows. */
    data object Opening : PatchState

    /** No pin yet. [place] is where the forecast is for. */
    data class Start(val place: Place?) : PatchState

    /** Something is on its way. With [wait] the server does not have it yet, and we ask again after that. */
    data class Waiting(val step: Step, val wait: Duration?, val busy: Boolean, val replaces: Boolean) : PatchState
    data class NotCovered(val replaces: Boolean) : PatchState
    data class Failed(val error: ApiError, val replaces: Boolean) : PatchState

    /** The picture is there and somebody is looking for the right spot on it. [withinM] is how well the phone knew. */
    data class Placing(val around: Surroundings, val more: More, val withinM: Float?, val replaces: Boolean) : PatchState

    data class Made(
        val garden: Garden,
        val patch: Patch,
        val picture: Picture,
        /** Null for a patch that this version cannot draw. */
        val skylines: Skylines?,
        val today: Screen<GardenDay>,
        /** The day on show. The same as [today] until somebody chooses another. */
        val day: Screen<GardenDay>,
        /** What the phone works out for that day by itself. */
        val sun: Sun?,
        /** Something to go on to, for as long as they stay with a patch that was just made. */
        val next: Offer? = null,
    ) : PatchState

    /** There as soon as the time zone is known. */
    data class Sun(val lit: LitDay, val times: LocalTimes, val now: Instant)

    enum class Step { Scan, Patch }

    /** What became of the next piece of the scan, for somebody who went near the edge of this one. */
    enum class More { NotNeeded, Asking, NotThere, Failed }

    sealed interface Picture {
        data object Asking : Picture
        data class Ready(val around: Surroundings) : Picture

        /** The patch works without its picture. */
        data class Missing(val error: ApiError) : Picture
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class PatchViewModel(private val container: AppContainer) : ViewModel() {
    private val tryAgain = Channel<Unit>(Channel.CONFLATED)
    private val refresh = Channel<Unit>(Channel.CONFLATED)

    /** A garden that is to take the place of the one with the patch [old], which stays until the new one is ready. */
    private class Instead(val garden: Garden, val old: Patch)
    private val instead = MutableStateFlow<Instead?>(null)

    private val date = MutableStateFlow<LocalDate?>(null)

    /** Where the cross is while somebody is placing the pin. Only in memory. */
    private val _cross = MutableStateFlow<Pin?>(null)
    val cross: StateFlow<Pin?> = _cross

    /** Where the cross was when the finger was last lifted. */
    private val settled = MutableStateFlow<Pin?>(null)
    private var locatedWithinM: Float? = null

    /** The last scan that came, with the reply it was in. */
    private var held: Pair<String, Surroundings>? = null
    private var notBefore: Pair<Any, Instant>? = null
    private var justMade: Patch? = null

    val state: StateFlow<PatchState> = combine(container.whereabouts.value, instead) { where, instead ->
        // Once there is another patch the plan has been carried out, and once there is none it is off.
        val plan = instead?.garden?.takeIf { where.garden?.patch === instead.old }
        Triple(where.garden, plan, where.place.takeIf { where.garden == null })
    }.distinctUntilChanged().flatMapLatest { (garden, plan, place) ->
        val wanted = plan ?: garden
        val patch = wanted?.patch
        when {
            wanted == null -> {
                held = null
                _cross.value = null
                flowOf(PatchState.Start(place))
            }
            patch != null -> made(wanted, patch)
            wanted.standingOn == null -> placing(wanted.pin, replaces = plan != null)
            else -> making(wanted, garden, replaces = plan != null)
        }
    }.whileWatched(viewModelScope, PatchState.Opening)

    // Choosing the spot.

    /** Shows what is around [pin], so that the right spot can be found by looking. */
    fun lookAround(pin: Pin, withinM: Float? = null) {
        locatedWithinM = withinM
        startAt(pin)
        begin(Garden(pin))
    }

    /** The cross follows the finger. */
    fun moveCross(pin: Pin) {
        _cross.value = pin
    }

    /** The finger is up, so this is worth asking the server about if it is near the edge. */
    fun settle() {
        settled.value = _cross.value
    }

    fun confirm() {
        _cross.value?.let { begin(Garden(it, StandingOn.Ground)) }
    }

    /** For a pin that something is over: under it, or on top. */
    fun standOn(standingOn: StandingOn) = withGarden { begin(Garden(it.pin, standingOn)) }

    fun move() = withGarden {
        locatedWithinM = null
        startAt(it.pin)
        begin(Garden(it.pin))
    }

    fun makeAgain() = withGarden { begin(Garden(it.pin, it.standingOn ?: StandingOn.Ground)) }

    /** Back to the patch that was there before. */
    fun keepOld() {
        instead.value = null
    }

    /** Also what the server said about it, and the picture. */
    fun forget() {
        val patch = container.whereabouts.value.value.garden?.patch
        instead.value = null
        date.value = null
        viewModelScope.launch {
            container.whereabouts.update { it.copy(garden = null) }
            withContext(Dispatchers.IO) {
                container.relief.clear()
                deleteAnswer(patch)
            }
        }
    }

    // Looking at it.

    /** Null is today. */
    fun show(day: LocalDate?) {
        date.value = day
    }

    fun retry() {
        tryAgain.trySend(Unit)
        refresh.trySend(Unit)
    }

    private fun startAt(pin: Pin) {
        _cross.value = pin
        settled.value = null
    }

    private fun withGarden(change: (Garden) -> Unit) {
        container.whereabouts.value.value.garden?.let(change)
    }

    /** Keeps the pin before anything is asked, so that a scan which takes a while is asked for again next time. */
    private fun begin(garden: Garden) {
        val old = container.whereabouts.value.value.garden?.patch
        if (old != null) instead.value = Instead(garden, old)
        else viewModelScope.launch { container.whereabouts.update { it.copy(garden = garden) } }
    }

    private fun placing(pin: Pin, replaces: Boolean): Flow<PatchState> = flow {
        // After the app was closed in between.
        if (_cross.value == null) startAt(pin)
        var around = held?.second?.takeIf { it.shows(_cross.value ?: pin) } ?: until(PatchState.Step.Scan, pin, replaces) { preview(pin) }
        // Asked about once and never again, whatever came: a reply without the spot in it must not make us ask forever.
        var answered: Pin? = null
        while (true) {
            suspend fun show(more: PatchState.More) = emit(PatchState.Placing(around, more, locatedWithinM, replaces))
            show(PatchState.More.NotNeeded)
            val further = settled.filterNotNull().first { it != answered && !around.shows(it) }
            show(PatchState.More.Asking)
            val answer = preview(further)
            if (answer is Answer.Later) {
                delay(answer.after)
                continue
            }
            answered = further
            if (answer is Answer.Got) around = answer.value
            else {
                show(if (answer is Answer.NotCovered) PatchState.More.NotThere else PatchState.More.Failed)
                settled.first { it != further }
            }
        }
    }

    private fun making(garden: Garden, kept: Garden?, replaces: Boolean): Flow<PatchState> = flow {
        val patch = until(PatchState.Step.Patch, garden.pin, replaces) { patch(garden) }
        withContext(Dispatchers.IO) { deleteAnswer(kept?.patch) }
        date.value = null
        justMade = patch
        // Unless the user has moved or deleted the pin while we waited.
        container.whereabouts.update {
            if (it.garden === kept) it.copy(garden = Garden(garden.pin, garden.standingOn, patch)) else it
        }
    }

    private fun made(garden: Garden, patch: Patch): Flow<PatchState> {
        val skylines = patch.skylines()
        var sun: PatchState.Sun? = null
        val today = container.loader.watch(Question(sunKey(patch), GardenDay.serializer()) { sun(garden, patch, null) }, refresh)
        // Whoever comes back later starts here again, and then it is an old one.
        val next = if (patch === justMade) container.nextOffer().onStart { emit(null) } else flowOf(null)
        justMade = null
        return combine(picture(garden), today, date.flatMapLatest { another(garden, patch, it) }, date, next) { picture, today, another, date, next ->
            if (today != Screen.Loading) sun = sun(garden, skylines, sun, (today as? Screen.Shown)?.value?.timeZone, date)
            PatchState.Made(garden, patch, picture, skylines, today, another ?: today, sun, next)
        }
    }

    /** [before] with another time, or another day. That takes a moment, so it is only done when it has to be. */
    private suspend fun sun(garden: Garden, skylines: Skylines?, before: PatchState.Sun?, zone: String?, date: LocalDate?): PatchState.Sun? {
        val times = before?.times ?: LocalTimes(zone ?: zone() ?: return null)
        val now = container.clock.now()
        val day = date ?: times.date(now)
        if (before?.lit?.day?.date == day) return before.copy(now = now)
        return withContext(Dispatchers.Default) {
            skylines?.let { PatchState.Sun(LitDay(SunDay(garden.pin.cell, day, times), it), times, now) }
        }
    }

    /** For when nothing has come about today: the shade itself needs only the clock. */
    private suspend fun zone(): String? =
        (container.loader.watch(container.api.regions(), refresh).first { it != Screen.Loading } as? Screen.Shown)
            ?.value?.regions?.firstOrNull { it.id == AppContainer.REGION }?.timeZone

    /** Kept beside the patch, so that it is there without a signal and nobody is asked for it twice. */
    private fun picture(garden: Garden): Flow<PatchState.Picture> = flow {
        val kept = held?.second?.takeIf { it.shows(garden.pin) }
        if (kept != null) {
            emit(PatchState.Picture.Ready(kept))
            save(garden)
            return@flow
        }
        emit(PatchState.Picture.Asking)
        val copy = withContext(Dispatchers.IO) { container.relief.load(RELIEF, PreviewReply.serializer(), container.clock.now()) }
        val scan = (copy?.value as? PreviewReply.Ready)?.let { unpacked(it) }?.takeIf { it.shows(garden.pin) }
        if (scan != null) {
            emit(PatchState.Picture.Ready(scan))
            return@flow
        }
        while (true) {
            when (val answer = preview(garden.pin)) {
                is Answer.Got -> {
                    emit(PatchState.Picture.Ready(answer.value))
                    save(garden)
                    return@flow
                }
                is Answer.Later -> delay(answer.after)
                // A patch comes from a scan, so to hear that there is none here makes no sense.
                is Answer.Failed, Answer.NotCovered -> {
                    emit(PatchState.Picture.Missing((answer as? Answer.Failed ?: UNREADABLE).error))
                    tryAgain.receive()
                }
            }
        }
    }

    private suspend fun save(garden: Garden) {
        val (text, _) = held ?: return
        withContext(Dispatchers.IO) {
            container.relief.save(RELIEF, text, container.clock.now())
            // Somebody may have deleted everything while this was being written.
            if (container.whereabouts.value.value.garden !== garden) container.relief.clear()
        }
    }

    /** What the server says about another day than today, only in memory. */
    private fun another(garden: Garden, patch: Patch, date: LocalDate?): Flow<Screen<GardenDay>?> = flow {
        if (date == null) return@flow emit(null)
        while (true) {
            emit(Screen.Loading)
            when (val reply = sun(garden, patch, date)) {
                is Reply.Ok -> return@flow emit(container.clock.now().let { Screen.Fresh(reply.value, it, it) })
                is Reply.Failed -> emit(Screen.Failed(reply.error))
            }
            tryAgain.receive()
        }
    }

    // Asking the server.

    private sealed interface Answer<out T> {
        class Got<T>(val value: T) : Answer<T>

        /** Not yet, or not now: ask again [after] that. */
        class Later(val after: Duration, val busy: Boolean) : Answer<Nothing>
        data object NotCovered : Answer<Nothing>
        class Failed(val error: ApiError) : Answer<Nothing>
    }

    /** Asks until there is something, as often as the server says and also after coming back to this screen. */
    private suspend fun <T> FlowCollector<PatchState>.until(
        step: PatchState.Step, pin: Pin, replaces: Boolean, ask: suspend () -> Answer<T>,
    ): T {
        var busy = false
        while (true) {
            val wait = notBefore?.takeIf { it.first == step to pin }?.let { it.second - container.clock.now() }
            if (wait != null && wait.isPositive()) {
                emit(PatchState.Waiting(step, wait, busy, replaces))
                delay(wait)
            }
            emit(PatchState.Waiting(step, null, busy, replaces))
            when (val answer = ask()) {
                is Answer.Got -> return answer.value
                is Answer.Later -> {
                    busy = answer.busy
                    notBefore = (step to pin) to container.clock.now() + answer.after
                }
                Answer.NotCovered -> {
                    emit(PatchState.NotCovered(replaces))
                    awaitCancellation()
                }
                is Answer.Failed -> {
                    emit(PatchState.Failed(answer.error, replaces))
                    tryAgain.receive()
                }
            }
        }
    }

    private suspend fun preview(pin: Pin): Answer<Surroundings> = when (val reply = container.api.preview(PreviewRequest(pin))) {
        is Reply.Failed -> Answer.Failed(reply.error)
        is Reply.Ok -> when (val value = reply.value) {
            is PreviewReply.Ready -> unpacked(value)?.let {
                held = reply.text to it
                Answer.Got(it)
            } ?: UNREADABLE
            is PreviewReply.Preparing -> later(value.retryAfterSecs, busy = false)
            is PreviewReply.SourceBusy -> later(value.retryAfterSecs, busy = true)
            PreviewReply.NotCovered -> Answer.NotCovered
            PreviewReply.Unknown -> UNREADABLE
        }
    }

    private suspend fun patch(garden: Garden): Answer<Patch> =
        when (val reply = container.api.patch(PatchRequest(garden.pin, garden.standingOn))) {
            is Reply.Failed -> Answer.Failed(reply.error)
            is Reply.Ok -> when (val value = reply.value) {
                is PatchReply.Ready -> Answer.Got(value.patch)
                is PatchReply.Preparing -> later(value.retryAfterSecs, busy = false)
                is PatchReply.SourceBusy -> later(value.retryAfterSecs, busy = true)
                PatchReply.NotCovered -> Answer.NotCovered
                PatchReply.Unknown -> UNREADABLE
            }
        }

    private suspend fun sun(garden: Garden, patch: Patch, date: LocalDate?) = container.api.sun(SunRequest(garden.pin.cell, patch, date))

    private fun later(seconds: Int, busy: Boolean) = Answer.Later(seconds.seconds.coerceIn(SHORTEST_WAIT, LONGEST_WAIT), busy)

    private suspend fun unpacked(reply: PreviewReply.Ready): Surroundings? =
        withContext(Dispatchers.Default) { reply.preview.unpack()?.let { Surroundings(it, Terrain(it)) } }

    private fun Surroundings.shows(pin: Pin) = scan.roomAround(scan.spotOf(pin)) >= ROOM_M

    /** The pin and the patch are in the question and not in the name of its copy. */
    private fun sunKey(patch: Patch) = "sun ${patch.madeAt}"

    /** What the server said about [patch], which goes when the patch goes. */
    private fun deleteAnswer(patch: Patch?) {
        if (patch != null) container.replies.delete(sunKey(patch))
    }

    private companion object {
        const val RELIEF = "relief"
        val UNREADABLE = Answer.Failed(ApiError.Unreadable(requestId = null))
        val SHORTEST_WAIT = 5.seconds
        val LONGEST_WAIT = 600.seconds

        /** Closer to the edge than this, the picture around a pin would have too little in it. */
        const val ROOM_M = 25.0
    }
}
