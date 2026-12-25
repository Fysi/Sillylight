package app.sillylight.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.sillylight.AppContainer
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Reply
import app.sillylight.core.api.Source
import app.sillylight.core.store.Settings
import app.sillylight.ui.common.whileWatched
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.launch

/** How far "delete my data" got. The phone's part always works, so only the server's can fail. */
sealed interface Deletion {
    data object NotAsked : Deletion
    data object Running : Deletion
    data object Done : Deletion
    data class ServerFailed(val error: ApiError) : Deletion
}

class SettingsViewModel(private val container: AppContainer) : ViewModel() {
    val settings: StateFlow<Settings> = container.settings.value

    private val state = MutableStateFlow<Deletion>(Deletion.NotAsked)
    val deletion: StateFlow<Deletion> = state.asStateFlow()

    fun change(settings: Settings) {
        viewModelScope.launch { container.settings.update { settings } }
    }

    fun deleteMyData() {
        viewModelScope.launch {
            state.value = Deletion.Running
            state.value = when (val reply = container.deleteMyData()) {
                is Reply.Ok -> Deletion.Done
                is Reply.Failed -> Deletion.ServerFailed(reply.error)
            }
        }
    }
}

class SourcesViewModel(container: AppContainer) : ViewModel() {
    /** From the replies and the patch on the phone, because only they know what they were made from. */
    val sources: StateFlow<List<Source>?> = flow<List<Source>?> {
        val patch = container.whereabouts.value.value.garden?.patch?.sources.orEmpty()
        emit((container.replies.sources() + patch).distinctBy { it.id })
    }.flowOn(Dispatchers.IO).whileWatched(viewModelScope, null)
}
