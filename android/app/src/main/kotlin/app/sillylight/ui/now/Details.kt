package app.sillylight.ui.now

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Hour
import app.sillylight.core.now.isNews
import app.sillylight.ui.common.Heading
import kotlin.math.roundToInt

private class Fact(val name: String, val value: String, val small: String? = null, val arrow: Float? = null)

/** Everything else about the hour that the hand is at. */
@Composable
internal fun HourDetails(hand: DayHand) {
    val stop by remember(hand) { derivedStateOf { hand.stop } }
    val at = hand.line.stops[stop.coerceAtMost(hand.line.stops.lastIndex)]
    val hour = hand.line.hour(at) ?: return
    val facts = facts(hour)
    Heading(if (stop == 0) stringResource(R.string.now_details) else dayTime(hand, at))
    BoxWithConstraints {
        val columns = (maxWidth / (136.dp * LocalConfiguration.current.fontScale)).toInt().coerceIn(1, 3)
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (row in facts.chunked(columns)) {
                Row(Modifier.height(IntrinsicSize.Min), Arrangement.spacedBy(8.dp)) {
                    for (fact in row) Tile(fact, Modifier.weight(1f).fillMaxHeight())
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun facts(hour: Hour): List<Fact> {
    val resources = LocalResources.current
    val unknown = stringResource(R.string.unknown)
    return listOfNotNull(
        Fact(stringResource(R.string.now_feels_like), resources.degrees(hour.feelsC.middle)),
        Fact(
            stringResource(R.string.now_wind), resources.speed(hour.windMs),
            hour.windFromDeg?.let { stringResource(R.string.now_wind_from, resources.compass(it)) },
            // The way it blows, and the icon points up.
            hour.windFromDeg?.let { (it + 180).toFloat() },
        ),
        Fact(stringResource(R.string.now_gusts), resources.speed(hour.gustMs)),
        hour.snowPct?.takeIf(::isNews)?.let { Fact(stringResource(R.string.now_snow), resources.percent(it)) },
        hour.lightningPct?.takeIf(::isNews)?.let { Fact(stringResource(R.string.now_lightning), resources.percent(it)) },
        Fact(stringResource(R.string.now_cloud), resources.percent(hour.cloudPct.middle)),
        Fact(stringResource(R.string.now_visibility), resources.distance(hour.visibilityM?.p50)),
        Fact(stringResource(R.string.now_uv), hour.uv?.roundToInt()?.toString() ?: unknown),
        Fact(stringResource(R.string.now_humidity), resources.percent(hour.humidityPct.middle)),
        Fact(stringResource(R.string.now_pressure), hour.pressureHpa?.let { stringResource(R.string.now_hectopascals, it.roundToInt()) } ?: unknown),
    )
}

@Composable
private fun Tile(fact: Fact, modifier: Modifier) {
    Surface(modifier.semantics(mergeDescendants = true) {}, shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceBright) {
        Column(Modifier.padding(16.dp).fillMaxWidth()) {
            Text(fact.name, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(fact.value, style = MaterialTheme.typography.titleLargeEmphasized.steady)
                fact.arrow?.let { Icon(painterResource(R.drawable.ic_now_wind), contentDescription = null, Modifier.rotate(it), MaterialTheme.colorScheme.primary) }
            }
            fact.small?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        }
    }
}
