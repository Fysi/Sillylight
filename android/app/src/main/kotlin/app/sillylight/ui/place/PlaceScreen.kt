package app.sillylight.ui.place

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Place
import app.sillylight.ui.common.Failure
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.Waiting
import app.sillylight.ui.shell.Navigator
import kotlinx.serialization.Serializable

/** Choose where to look. It saves the choice in `whereabouts` and goes back to the screen that opened it. */
@Serializable
data object PlaceKey : NavKey

fun EntryProviderScope<NavKey>.placeEntries(container: AppContainer, navigator: Navigator) {
    entry<PlaceKey> {
        val places = viewModel { PlaceViewModel(container) }
        val state by places.state.collectAsStateWithLifecycle()
        PlaceScreen(
            state = state,
            onSearch = places::search,
            onChoose = {
                places.choose(it)
                navigator.back()
            },
            onBack = navigator::back,
        )
    }
}

@Composable
fun PlaceScreen(state: PlaceState, onSearch: (String) -> Unit, onChoose: (Place) -> Unit, onBack: () -> Unit) {
    // Not saved with the screen, because it is often a home postcode.
    val text = remember { TextFieldState() }
    Page(stringResource(R.string.place_title), onBack = onBack) {
        item {
            OutlinedTextField(text, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.place_hint)) })
        }
        item { Button({ onSearch(text.text.toString()) }) { Text(stringResource(R.string.place_search)) } }
        when (state) {
            PlaceState.Nothing -> Unit
            PlaceState.Searching -> item { Waiting(stringResource(R.string.place_searching)) }
            is PlaceState.Failed -> item { Failure(state.error, { onSearch(text.text.toString()) }) }
            is PlaceState.Found -> items(state.places) { OutlinedButton({ onChoose(it) }) { Text(it.name) } }
        }
    }
}
