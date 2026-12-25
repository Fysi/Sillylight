package app.sillylight.core.api

import kotlin.time.Duration
import kotlinx.serialization.KSerializer

/** What came back: a value, or why there is none. */
sealed interface Reply<out T> {
    /**
     * [text] is the reply as it came, for keeping a copy that a newer version can still read in full. It can hold a
     * patch, so this does not print itself.
     */
    class Ok<out T>(val value: T, val text: String) : Reply<T> {
        override fun toString() = "Ok(hidden)"
    }

    data class Failed(val error: ApiError) : Reply<Nothing>
}

/** Never holds what was sent or received, so it can be shown, logged or reported. */
sealed interface ApiError {
    /** What to quote in a bug report. Null when nothing came back. */
    val requestId: String?

    /** No connection, or no answer in time. */
    data object Offline : ApiError {
        override val requestId get() = null
    }

    /** The server said no. [retryAfter] is how long it asked us to wait. */
    data class Refused(
        val code: ProblemCode,
        val detail: String?,
        val retryAfter: Duration?,
        override val requestId: String?,
    ) : ApiError

    /** An answer that this version cannot read, or that makes no sense. */
    data class Unreadable(override val requestId: String?) : ApiError
}

/** Something a screen can ask for, and the name a copy of the reply is kept under. */
class Question<T>(val key: String, val serializer: KSerializer<T>, val ask: suspend () -> Reply<T>)
