@file:OptIn(ExperimentalCoroutinesApi::class)

package app.sillylight.core.place

import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlacesFound
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Reply
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.scan
import kotlinx.coroutines.flow.transformLatest

/** What to show under the box. [busy] while an answer to the latest letters is on its way. */
data class Search(val finding: Finding, val busy: Boolean)

/** None of these prints what was typed or found, which is often a home. */
sealed interface Finding {
    /** Too few letters to look for anything. */
    data object Nothing : Finding

    /** Best match first. Empty when there is no such place. */
    class Found(val places: List<Place>) : Finding

    /** The letters so far cannot be looked up, such as half a postcode. [advice] is the server's. */
    data class Unfinished(val advice: String?) : Finding

    /** The service that knows postcodes is down. Names still work. */
    data object NoPostcodes : Finding

    data class Failed(val error: ApiError) : Finding
}

/**
 * Answers while somebody types, once there are three letters and a short pause. New letters drop the question before
 * them, and what it found stays until there is something newer. Anything from [again] asks the same once more.
 */
fun search(typed: Flow<String>, again: Flow<Unit>, ask: suspend (String) -> Reply<PlacesFound>): Flow<Search> = flow {
    var latest: Finding = Finding.Nothing
    val texts = typed.map { it.trim() }.distinctUntilChanged()
    combine(texts, again.scan(0) { times, _ -> times + 1 }, ::Pair).transformLatest { (text, _) ->
        if (text.length < FEWEST_LETTERS) {
            latest = Finding.Nothing
        } else {
            emit(Search(latest, busy = true))
            delay(PAUSE)
            latest = found(ask(text))
        }
        emit(Search(latest, busy = false))
    }.collect { emit(it) }
}

private fun found(reply: Reply<PlacesFound>): Finding = when (reply) {
    is Reply.Ok -> Finding.Found(reply.value.places)
    is Reply.Failed -> {
        val error = reply.error
        when ((error as? ApiError.Refused)?.code) {
            ProblemCode.InvalidRequest -> Finding.Unfinished(error.detail)
            ProblemCode.TryAgain -> Finding.NoPostcodes
            else -> Finding.Failed(error)
        }
    }
}

private const val FEWEST_LETTERS = 3
private val PAUSE = 333.milliseconds
