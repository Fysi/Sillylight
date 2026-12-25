package app.sillylight.ui.receipts

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Check
import app.sillylight.core.api.MeasuredBy
import app.sillylight.core.api.Receipts
import app.sillylight.core.api.Reliability
import app.sillylight.core.load.Screen
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Credits
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import kotlinx.serialization.Serializable

@Serializable
data object ReceiptsKey : NavKey

fun EntryProviderScope<NavKey>.receiptsEntries(container: AppContainer, navigator: Navigator) {
    entry<ReceiptsKey> {
        val receipts = viewModel { ReceiptsViewModel(container) }
        val state by receipts.state.collectAsStateWithLifecycle()
        ReceiptsScreen(state, receipts::refresh, onSettings = { navigator.openMenu(SettingsKey) })
    }
}

/** For now, real data as plain text. The worst miss comes first. */
@Composable
fun ReceiptsScreen(state: Screen<Receipts>, onRefresh: () -> Unit, onSettings: () -> Unit) =
    Page(stringResource(R.string.tab_receipts), onSettings) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                ScreenState(state, onRefresh) { shown ->
                    val receipts = shown.value
                    val times = remember(receipts.timeZone) { LocalTimes(receipts.timeZone) }
                    if (times.stillToday(shown.at, shown.now)) {
                        receipts.worstMiss?.let { Text(it.words, style = MaterialTheme.typography.titleLargeEmphasized) }
                        receipts.score?.let { Text(it.words) }
                    } else {
                        Text(stringResource(R.string.yesterdays_words))
                    }
                    Heading(stringResource(R.string.receipts_here))
                    for (check in receipts.here) Text(checkText(check, LocalResources.current.day(times.day(check.date, shown.now))))
                    Heading(stringResource(R.string.receipts_region))
                    for (part in receipts.region) ReliabilityText(part)
                    Credits(receipts.sources)
                }
            }
        }
    }

@Composable
private fun checkText(check: Check, day: String): String {
    val outcome = when {
        check.pending -> stringResource(R.string.receipts_pending)
        check.happened == null -> stringResource(R.string.receipts_not_measured)
        check.happened == true -> stringResource(R.string.receipts_rained)
        else -> stringResource(R.string.receipts_stayed_dry)
    }
    val measuredBy = when (val by = check.measuredBy) {
        is MeasuredBy.Gauge -> stringResource(R.string.receipts_gauge, by.name, by.distanceKm)
        MeasuredBy.Radar -> stringResource(R.string.receipts_radar)
        MeasuredBy.Unknown, null -> null
    }
    val replayed = stringResource(R.string.receipts_replayed).takeIf { check.replayed }
    return listOfNotNull(stringResource(R.string.receipts_check, day, check.saidPct, outcome), measuredBy, replayed).joinToString(" ")
}

@Composable
private fun ReliabilityText(part: Reliability) {
    Text(
        pluralStringResource(if (part.replayed) R.plurals.receipts_region_replayed else R.plurals.receipts_region_live, part.days, part.days),
        style = MaterialTheme.typography.titleMediumEmphasized,
    )
    for (bin in part.bins) Text(pluralStringResource(R.plurals.receipts_bin, bin.of, bin.saidPct, bin.happened, bin.of))
}
