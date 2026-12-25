package app.sillylight.ui.receipts

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.receipts.HomeQuestion
import app.sillylight.core.receipts.SmallPrint
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.error
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import kotlinx.serialization.Serializable

@Serializable
data object ReceiptsKey : NavKey

fun EntryProviderScope<NavKey>.receiptsEntries(container: AppContainer, navigator: Navigator) {
    entry<ReceiptsKey> {
        val receipts = viewModel { ReceiptsViewModel(container) }
        val state by receipts.state.collectAsStateWithLifecycle()
        ReceiptsScreen(state, receipts::refresh, receipts::answer, onSettings = { navigator.openMenu(SettingsKey) })
    }
}

/** How we did: the bill for the last fortnight here, and under it whether our percentages mean what they say. */
@Composable
fun ReceiptsScreen(
    state: ReceiptsState,
    onRefresh: () -> Unit,
    onAnswer: (HomeQuestion, yes: Boolean) -> Unit,
    onSettings: () -> Unit,
) = Page(stringResource(R.string.tab_receipts), onSettings) {
    item {
        Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
            ScreenState(state.receipts, onRefresh) { shown ->
                val receipts = shown.value
                val times = remember(receipts.timeZone) { LocalTimes(receipts.timeZone) }
                Bill(shown, state.place.name, times)
                Ask(state.asking, state.place.name, onAnswer)
                Everywhere(receipts.region, saidAlready = SmallPrint(receipts.here, times).rain)
                Credits(receipts.sources)
            }
        }
    }
}

/** One tap about something no instrument of ours can see. */
@Composable
private fun Ask(asking: Asking, place: String, onAnswer: (HomeQuestion, Boolean) -> Unit) {
    if (asking == Asking.Nothing) return
    Card(
        Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.extraLarge,
        colors = CardDefaults.cardColors(MaterialTheme.colorScheme.secondaryContainer, MaterialTheme.colorScheme.onSecondaryContainer),
    ) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (asking !is Asking.About) {
                Text(
                    stringResource(R.string.receipts_answered), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.titleLargeEmphasized,
                )
                return@Column
            }
            val question = when (asking.question) {
                HomeQuestion.Frost -> R.string.receipts_ask_frost
                HomeQuestion.Washing -> R.string.receipts_ask_washing
            }
            Text(stringResource(question), style = MaterialTheme.typography.titleLargeEmphasized)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((words, yes) in listOf(R.string.receipts_yes to true, R.string.receipts_no to false)) {
                    Button(
                        { onAnswer(asking.question, yes) }, ButtonDefaults.shapes(), enabled = !asking.sending,
                    ) { Text(stringResource(words)) }
                }
            }
            asking.error?.let { Text(LocalResources.current.error(it), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, color = MaterialTheme.colorScheme.error) }
            Text(stringResource(R.string.receipts_ask_about, place), style = MaterialTheme.typography.bodyMedium)
        }
    }
}
