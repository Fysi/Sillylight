package app.sillylight.core.time

import kotlin.time.Clock
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow

/** The time now, and again every minute for as long as somebody listens. */
fun Clock.everyMinute(): Flow<Instant> = flow {
    while (true) {
        emit(now())
        delay(1.minutes)
    }
}
