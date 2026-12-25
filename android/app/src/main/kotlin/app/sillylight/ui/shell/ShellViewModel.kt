package app.sillylight.ui.shell

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.liveAt
import app.sillylight.core.sky.skyState
import app.sillylight.core.store.Settings
import app.sillylight.core.time.everyMinute
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map

/** What the whole app is coloured by: the sky at the place being looked at, and the settings. */
@OptIn(ExperimentalCoroutinesApi::class)
class ShellViewModel(container: AppContainer) : ViewModel() {
    private val refresh = Channel<Unit>(Channel.CONFLATED)
    private val cell = container.whereabouts.value.map { (it.place ?: AppContainer.GREENWICH).cell }.distinctUntilChanged()

    val settings: StateFlow<Settings> = container.settings.value

    val sky: StateFlow<Screen<Sky>> = cell
        .flatMapLatest { container.loader.watch(container.api.sky(it), refresh) }
        .whileWatched(viewModelScope, Screen.Loading)

    /** What to draw. The sun moves with the clock even when nothing else is known. */
    val skyState: StateFlow<SkyState> = combine(cell, container.clock.everyMinute(), sky) { cell, now, sky ->
        skyState(cell, now, sky.liveAt(now))
    }.whileWatched(viewModelScope, skyState(AppContainer.GREENWICH.cell, container.clock.now(), live = null))

    /** Now shows severe weather, so the bar under it has to look the part as well. */
    var isSevere by mutableStateOf(false)

    fun refresh() {
        refresh.trySend(Unit)
    }
}
