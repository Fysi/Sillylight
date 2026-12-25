package app.sillylight.ui.receipts

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.Receipts
import app.sillylight.core.load.Screen
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map

@OptIn(ExperimentalCoroutinesApi::class)
class ReceiptsViewModel(container: AppContainer) : ViewModel() {
    private val refresh = Channel<Unit>(Channel.CONFLATED)

    val state: StateFlow<Screen<Receipts>> = container.whereabouts.value
        .map { (it.place ?: AppContainer.GREENWICH).cell }
        .distinctUntilChanged()
        .flatMapLatest { container.loader.watch(container.api.receipts(it), refresh) }
        .whileWatched(viewModelScope, Screen.Loading)

    fun refresh() {
        refresh.trySend(Unit)
    }
}
