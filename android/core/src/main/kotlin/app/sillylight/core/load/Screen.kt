package app.sillylight.core.load

import app.sillylight.core.api.ApiError
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.Warnings
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant

/** Everything a screen can be in the middle of. */
sealed interface Screen<out T> {
    /** Nothing to show yet, and an answer on its way. */
    data object Loading : Screen<Nothing>

    /** Nothing to show, and the server or the connection let us down. */
    data class Failed(val error: ApiError) : Screen<Nothing>

    /** Something to show. */
    sealed interface Shown<out T> : Screen<T> {
        val value: T

        /** When the phone got it. */
        val at: Instant

        /** Moves on every minute while the screen is open, so nothing on it goes quietly out of date. */
        val now: Instant

        val age: Duration get() = (now - at).coerceAtLeast(Duration.ZERO)

        /** Then nobody has looked at the warnings lately either, so it tells no jokes. */
        val isOld: Boolean
    }

    data class Fresh<out T>(override val value: T, override val at: Instant, override val now: Instant) : Shown<T> {
        override val isOld get() = false
    }

    /** A copy from earlier. [error] says why there is nothing newer, and is null while we are still asking. */
    data class Stale<out T>(
        override val value: T,
        override val at: Instant,
        override val now: Instant,
        val error: ApiError?,
    ) : Shown<T> {
        /** Not while a copy from minutes ago is being replaced, or an open screen would change its tune every time. */
        override val isOld get() = error != null || age >= 1.hours
    }
}

/** The same state about part of the value, or about something worked out from it. */
fun <T, R> Screen<T>.map(change: (T) -> R): Screen<R> = when (this) {
    is Screen.Loading -> this
    is Screen.Failed -> this
    is Screen.Fresh -> Screen.Fresh(change(value), at, now)
    is Screen.Stale -> Screen.Stale(change(value), at, now, error)
}

/** "Clear" and "active" are about the moment somebody checked. In an old copy nobody has checked lately. */
fun Warnings.statusIn(copy: Screen.Shown<*>): WarningStatus =
    if (copy.isOld && (status == WarningStatus.Clear || status == WarningStatus.Active)) WarningStatus.Stale else status
