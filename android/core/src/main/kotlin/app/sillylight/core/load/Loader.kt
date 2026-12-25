package app.sillylight.core.load

import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.store.Copy
import app.sillylight.core.store.FileCache
import app.sillylight.core.store.FileCache.Companion.CLOCK_SLIP
import kotlin.time.Clock
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Asks questions for screens: the copy on the phone first, then the server, then again whenever the copy gets old. */
@OptIn(ExperimentalCoroutinesApi::class)
class Loader(
    private val cache: FileCache,
    private val clock: Clock,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) {
    private val beginnings = MutableStateFlow(0)

    /**
     * Runs for as long as somebody collects it. Screens stop collecting when they are out of sight, so coming back to
     * one checks the age again. Anything sent to [refresh] asks straight away.
     */
    fun <T : Any> watch(question: Question<T>, refresh: ReceiveChannel<Unit>): Flow<Screen<T>> =
        beginnings.flatMapLatest { fromTheStart(question, refresh) }.distinctUntilChanged()

    /** Forgets every copy, also those on open screens. They ask again, and answers already on their way are dropped. */
    suspend fun forgetAll() {
        withContext(io) { cache.clear() }
        beginnings.update { it + 1 }
    }

    private fun <T : Any> fromTheStart(question: Question<T>, refresh: ReceiveChannel<Unit>): Flow<Screen<T>> = flow {
        var copy = withContext(io) { cache.load(question.key, question.serializer, clock.now()) }
        var error: ApiError? = null
        var askAt = copy?.let { it.at + FRESH_FOR } ?: clock.now()
        while (true) {
            if (clock.now() >= askAt) {
                emit(screen(copy, null))
                when (val reply = question.ask()) {
                    is Reply.Ok -> {
                        val now = clock.now()
                        copy = Copy(reply.value, now)
                        error = null
                        askAt = now + FRESH_FOR
                        // Whether or not this works, we have an answer to show.
                        withContext(io) { cache.save(question.key, reply.text, now) }
                    }
                    is Reply.Failed -> {
                        error = reply.error
                        askAt = clock.now() + ((error as? ApiError.Refused)?.retryAfter ?: TRY_AGAIN_AFTER).coerceAtLeast(TICK)
                    }
                }
            }
            emit(screen(copy, error))
            val asked = withTimeoutOrNull(minOf(TICK, askAt - clock.now())) { refresh.receive() } != null
            // Someone put the phone's clock back, so the age of the copy means nothing now.
            val clockWentBack = copy != null && copy.at > clock.now() + CLOCK_SLIP
            if (clockWentBack) copy = null
            if (asked || clockWentBack) askAt = clock.now()
        }
    }

    private fun <T> screen(copy: Copy<T>?, error: ApiError?): Screen<T> {
        val now = clock.now()
        return when {
            copy == null && error == null -> Screen.Loading
            copy == null -> Screen.Failed(error!!)
            error == null && now - copy.at < FRESH_FOR -> Screen.Fresh(copy.value, copy.at, now)
            else -> Screen.Stale(copy.value, copy.at, now, error)
        }
    }

    companion object {
        /** The server's own inputs change about once an hour. */
        val FRESH_FOR = 15.minutes

        private val TRY_AGAIN_AFTER = 2.minutes
        private val TICK = 1.minutes
    }
}
