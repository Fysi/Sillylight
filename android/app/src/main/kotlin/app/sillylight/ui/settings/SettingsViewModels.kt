package app.sillylight.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.Deletion
import app.sillylight.core.api.Source
import app.sillylight.core.store.Settings
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.launch

class SettingsViewModel(private val container: AppContainer) : ViewModel() {
    val settings: StateFlow<Settings> = container.settings.value

    val deletion: StateFlow<Deletion> = container.deletion.asStateFlow()

    fun change(settings: Settings) {
        viewModelScope.launch { container.settings.update { settings } }
    }

    fun deleteMyData() = container.deleteMyData()

    /** "Everything is deleted" is said once. By the next visit there may be something new. */
    override fun onCleared() {
        container.deletion.compareAndSet(Deletion.Done, Deletion.NotAsked)
    }
}

class SourcesViewModel(container: AppContainer) : ViewModel() {
    /** From the replies and the patch on the phone, because only they know what they were made from. */
    val sources: StateFlow<List<Source>?> = flow<List<Source>?> {
        val patch = container.whereabouts.value.value.garden?.patch?.sources.orEmpty()
        emit((container.replies.sources() + patch).distinctBy { it.id })
    }.flowOn(Dispatchers.IO).whileWatched(viewModelScope, null)
}
