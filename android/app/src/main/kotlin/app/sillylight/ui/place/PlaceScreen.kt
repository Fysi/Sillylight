@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.place

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.place.Finding
import app.sillylight.ui.common.Failure
import app.sillylight.ui.common.Page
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
            onType = places::type,
            onTryAgain = places::tryAgain,
            onChoose = {
                places.choose(it)
                navigator.back()
            },
            onForget = places::forget,
            onBack = navigator::back,
        )
    }
}

/** `Page` ends where the keyboard begins, so the results are always in reach. */
@Composable
fun PlaceScreen(
    state: PlaceState,
    onType: (String) -> Unit,
    onTryAgain: () -> Unit,
    onChoose: (Place) -> Unit,
    onForget: (Place) -> Unit,
    onBack: () -> Unit,
) {
    // Not saved with the screen, because it is often a home postcode.
    val text = remember { TextFieldState() }
    val phone = rememberMyLocation(onChoose)
    LaunchedEffect(text) { snapshotFlow { text.text.toString() }.collect(onType) }
    Page(stringResource(R.string.place_title), onBack = onBack) {
        item(key = "box") { SearchBox(text, state.search.busy) }
        when (val finding = state.search.finding) {
            Finding.Nothing -> {
                item(key = "here") { HereRow(phone) }
                recent(state.recent, onChoose, onForget)
            }
            is Finding.Found ->
                if (finding.places.isEmpty()) item { Say(stringResource(R.string.place_none)) }
                else item { PlaceRows(finding.places, onChoose) }
            is Finding.Unfinished -> item { Say(finding.advice ?: stringResource(R.string.place_unfinished)) }
            Finding.NoPostcodes -> item { Say(stringResource(R.string.place_no_postcodes)) }
            is Finding.Failed -> item { Failure(finding.error, onTryAgain) }
        }
    }
}

@Composable
private fun SearchBox(text: TextFieldState, busy: Boolean) {
    val focus = remember { FocusRequester() }
    val searching = stringResource(R.string.place_searching)
    LaunchedEffect(focus) { focus.requestFocus() }
    TextField(
        text, Modifier.fillMaxWidth().focusRequester(focus),
        label = { Text(stringResource(R.string.place_hint)) },
        leadingIcon = { Icon(painterResource(R.drawable.ic_place_search), contentDescription = null) },
        trailingIcon = {
            if (busy) LoadingIndicator(Modifier.size(32.dp).semantics { contentDescription = searching })
            else if (text.text.isNotEmpty()) IconButton({ text.clearText() }) { Icon(painterResource(R.drawable.ic_place_clear), stringResource(R.string.place_clear)) }
        },
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Words, autoCorrectEnabled = false, imeAction = ImeAction.Search),
        lineLimits = TextFieldLineLimits.SingleLine,
        shape = CircleShape,
        colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
    )
}

/** Advice, not an error, so it looks like neither a result nor a failure. */
@Composable
private fun Say(words: String) =
    Text(words, Modifier.padding(16.dp).semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)

@Composable
private fun HereRow(phone: MyLocation) = SegmentedListItem(
    onClick = phone.find,
    shapes = ListItemDefaults.segmentedShapes(0, 1),
    colors = rowColours(),
    enabled = !phone.looking,
    leadingContent = {
        if (phone.looking) LoadingIndicator(Modifier.size(24.dp))
        else Icon(painterResource(R.drawable.ic_place_here), contentDescription = null, tint = MaterialTheme.colorScheme.primary)
    },
    supportingContent = {
        Text(phone.problem ?: stringResource(R.string.place_use_location_about), Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    },
) {
    Text(stringResource(if (phone.looking) R.string.place_looking else R.string.place_use_location), style = MaterialTheme.typography.titleMediumEmphasized)
}

private fun LazyListScope.recent(places: List<Place>, onChoose: (Place) -> Unit, onForget: (Place) -> Unit) {
    if (places.isEmpty()) return
    item(key = "lately") {
        Text(
            stringResource(R.string.place_recent), Modifier.padding(start = 16.dp, top = 12.dp).semantics { heading() },
            style = MaterialTheme.typography.titleMediumEmphasized,
        )
    }
    item { PlaceRows(places, onChoose, onForget) }
}

@Composable
private fun PlaceRows(places: List<Place>, onChoose: (Place) -> Unit, onForget: ((Place) -> Unit)? = null) {
    Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
        places.forEachIndexed { n, place ->
            val kind = place.kind.words
            SegmentedListItem(
                onClick = { onChoose(place) },
                shapes = ListItemDefaults.segmentedShapes(n, places.size),
                colors = rowColours(),
                supportingContent = kind?.takeIf { onForget == null }?.let { { Text(stringResource(it)) } },
                trailingContent = onForget?.let {
                    {
                        IconButton({ it(place) }) {
                            Icon(painterResource(R.drawable.ic_place_clear), stringResource(R.string.place_remove, place.name))
                        }
                    }
                },
            ) { Text(place.name, style = MaterialTheme.typography.titleMedium) }
        }
    }
}

@Composable
private fun rowColours() = ListItemDefaults.segmentedColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)

private val PlaceKind.words: Int?
    get() = when (this) {
        PlaceKind.Postcode -> R.string.place_postcode
        PlaceKind.Settlement -> R.string.place_settlement
        PlaceKind.Landmark -> R.string.place_landmark
        PlaceKind.Unknown -> null
    }
