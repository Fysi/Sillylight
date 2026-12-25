package app.sillylight.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.load.Screen
import kotlin.time.Instant

/**
 * The part that is the same on every screen: waiting, failing with a way out, how old a copy is, and no jokes in an old
 * one. [content] is only called with something to show.
 */
@Composable
fun <T> ScreenState(screen: Screen<T>, onRefresh: () -> Unit, content: @Composable (Screen.Shown<T>) -> Unit) {
    when (screen) {
        Screen.Loading -> Waiting(stringResource(R.string.loading))
        is Screen.Failed -> Failure(screen.error, onRefresh)
        is Screen.Shown -> {
            Age(screen, onRefresh)
            CompositionLocalProvider(LocalPlainWords provides (LocalPlainWords.current || screen.isOld)) { content(screen) }
        }
    }
}

@Composable
fun Waiting(what: String, modifier: Modifier = Modifier) {
    Row(
        modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CircularProgressIndicator(Modifier.size(24.dp).clearAndSetSemantics {}, strokeWidth = 3.dp)
        Text(what, style = MaterialTheme.typography.bodyLarge)
    }
}

/**
 * How old the oldest number behind a reply is, which is not when the phone got it, and whether a rougher forecast stands
 * in. Null is for a reply that was made without a forecast.
 */
@Composable
fun MadeFrom(oldestAt: Instant?, calibrated: Boolean?, now: Instant) {
    oldestAt?.let { Text(LocalResources.current.oldest(now - it)) }
    if (calibrated == false) Text(stringResource(R.string.not_calibrated))
}

/** There is nothing to show, and this is why. */
@Composable
fun Failure(error: ApiError, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    Card(modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }) {
                Text(LocalResources.current.error(error), style = MaterialTheme.typography.bodyLarge)
                Reference(error)
            }
            // The same place is not covered a minute later either.
            if ((error as? ApiError.Refused)?.code != ProblemCode.NotCovered) Button(onRetry) { Text(stringResource(R.string.try_again)) }
        }
    }
}

/** Quiet when all is well, and a card that says why when it is not. */
@Composable
private fun Age(screen: Screen.Shown<*>, onRefresh: () -> Unit) {
    val resources = LocalResources.current
    val error = (screen as? Screen.Stale)?.error
    if (error == null) {
        Text(
            listOfNotNull(
                resources.updated(screen.age),
                stringResource(R.string.looking_for_newer).takeIf { screen is Screen.Stale },
            ).joinToString(" "),
            style = MaterialTheme.typography.bodyMedium,
        )
    } else {
        Card(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large) {
            Column(Modifier.padding(start = 20.dp, top = 16.dp, end = 20.dp, bottom = 4.dp)) {
                Column(Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }) {
                    Text(resources.updated(screen.age), style = MaterialTheme.typography.titleMediumEmphasized)
                    Text(resources.error(error), style = MaterialTheme.typography.bodyMedium)
                    Reference(error)
                }
                TextButton(onRefresh) { Text(stringResource(R.string.try_again)) }
            }
        }
    }
}

/** For a bug report. */
@Composable
private fun Reference(error: ApiError) {
    error.requestId?.let { Text(stringResource(R.string.error_reference, it), style = MaterialTheme.typography.bodySmall) }
}
