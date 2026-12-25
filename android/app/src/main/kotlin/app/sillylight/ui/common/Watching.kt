package app.sillylight.ui.common

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn

/**
 * Runs only while a screen shows it, so nothing is fetched behind the user's back and coming back to a screen checks
 * how old everything is. Five seconds is long enough to turn the phone round without starting again.
 */
fun <T> Flow<T>.whileWatched(scope: CoroutineScope, first: T): StateFlow<T> =
    stateIn(scope, SharingStarted.WhileSubscribed(5_000), first)
