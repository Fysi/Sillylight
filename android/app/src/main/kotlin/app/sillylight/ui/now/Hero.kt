@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.now

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.ChanceOf
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.HeadlineChance
import app.sillylight.core.api.Hour
import app.sillylight.core.load.Screen
import app.sillylight.core.now.stillSaid
import app.sillylight.core.time.DayLabel
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.common.SettingsButton
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.day
import app.sillylight.ui.common.words
import app.sillylight.ui.place.rememberMyLocation
import app.sillylight.ui.theme.primaryAt
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant

/** White on the bare sky, which `SkyContrastTest` keeps readable at every hour. */
@Composable
fun Hero(state: NowState, hand: DayHand?, isHazard: Boolean, doors: NowDoors, modifier: Modifier = Modifier) {
    OnSky(modifier) {
        PlaceAndSettings(state.place.name, doors)
        val forecast = state.forecast
        val official = forecast.shown?.warnings?.url?.takeIf { isHazard }
        when {
            !state.chosen -> {
                Welcome(doors)
                official?.let { WarningsButton(it) }
            }
            forecast is Screen.Shown -> SaidOrHour(forecast, official, hand, doors)
            forecast is Screen.Loading -> {
                val loading = stringResource(R.string.loading)
                LoadingIndicator(Modifier.padding(vertical = 40.dp).size(72.dp).semantics { contentDescription = loading }, color = Color.White)
            }
            else -> Fitted(stringResource(R.string.now_none), Modifier.padding(bottom = 24.dp))
        }
    }
}

/** Everything on the bare sky is white and starts at the same line. */
@Composable
fun OnSky(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalContentColor provides Color.White) {
        Column(
            modifier.fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
                .padding(start = 24.dp, end = 12.dp, bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) { content() }
    }
}

@Composable
fun PlaceAndSettings(name: String, doors: NowDoors) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            val change = stringResource(R.string.now_change_place)
            Surface(
                doors.place,
                Modifier.semantics { onClick(change) { doors.place(); true } },
                shape = MaterialTheme.shapes.small, color = Color.Transparent, contentColor = Color.White,
            ) {
                Row(Modifier.heightIn(min = 48.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Text(name, Modifier.weight(1f, fill = false).semantics { heading() }, style = MaterialTheme.typography.titleMediumEmphasized)
                    Icon(painterResource(R.drawable.ic_now_expand), contentDescription = null)
                }
            }
        }
        SettingsButton(doors.settings)
    }
}

/** What somebody sees who has never told us where they are. No permission is asked for until they tap. */
@Composable
fun Welcome(doors: NowDoors) {
    val phone = rememberMyLocation(doors.lookAt)
    Column(Modifier.padding(end = 12.dp).widthIn(max = 480.dp), Arrangement.spacedBy(12.dp)) {
        Fitted(stringResource(if (LocalPlainWords.current) R.string.now_first_line_plain else R.string.now_first_line), Modifier.padding(bottom = 4.dp))
        Button(
            doors.place, ButtonDefaults.shapes(), Modifier.fillMaxWidth().heightIn(min = 56.dp),
            colors = onSkyColours(),
        ) {
            Icon(painterResource(R.drawable.ic_place_search), contentDescription = null)
            Text(stringResource(R.string.place_hint), Modifier.padding(start = 12.dp).weight(1f), style = MaterialTheme.typography.titleMedium)
        }
        Button(
            phone.find, ButtonDefaults.shapes(), Modifier.fillMaxWidth().heightIn(min = 56.dp), enabled = !phone.looking,
            colors = ButtonDefaults.buttonColors(
                containerColor = SHADE, contentColor = Color.White, disabledContainerColor = SHADE, disabledContentColor = Color.White,
            ),
        ) {
            if (phone.looking) LoadingIndicator(Modifier.size(24.dp), color = Color.White)
            else Icon(painterResource(R.drawable.ic_place_here), contentDescription = null)
            Text(
                stringResource(if (phone.looking) R.string.place_looking else R.string.place_use_location),
                Modifier.padding(start = 12.dp).weight(1f), style = MaterialTheme.typography.titleMedium,
            )
        }
        phone.problem?.let {
            Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)
        }
    }
}

/** The sentence, or the hour that the day has been dragged to. They take the same room, so the sky below stands still. */
@Composable
private fun SaidOrHour(forecast: Screen.Shown<Forecast>, official: String?, hand: DayHand?, doors: NowDoors) {
    val away by remember(hand) { derivedStateOf { hand != null && hand.stop > 0 } }
    val swap by animateFloatAsState(if (away) 1f else 0f, MaterialTheme.motionScheme.fastEffectsSpec(), label = "swap")
    Box(Modifier.padding(end = 12.dp)) {
        Box(Modifier.graphicsLayer { alpha = 1 - swap }.then(if (away) Modifier.clearAndSetSemantics {} else Modifier)) {
            Said(forecast, official, doors, enabled = !away)
        }
        // Always there, because it decides how much room both get.
        if (hand != null) {
            Box(Modifier.graphicsLayer { alpha = swap }.then(if (away) Modifier else Modifier.clearAndSetSemantics {})) { ThatHour(hand) }
        }
    }
}

/** [official] is the page of the official warnings, when it has to be in sight. */
@Composable
private fun Said(shown: Screen.Shown<Forecast>, official: String?, doors: NowDoors, enabled: Boolean) {
    val words = if (shown.stillSaid) shown.value.headline.words else stringResource(R.string.now_too_old)
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Fitted(words, small = !shown.stillSaid)
        official?.let { WarningsButton(it, enabled) }
        if (shown.stillSaid) HowSure(shown, words, doors, enabled)
    }
}

/** Opens in place. The record comes with the forecast, and the receipts themselves are one more tap. */
@Composable
private fun HowSure(shown: Screen.Shown<Forecast>, words: String, doors: NowDoors, enabled: Boolean) {
    var open by rememberSaveable { mutableStateOf(false) }
    val forecast = shown.value
    // Most sentences say their chance themselves. One that says that it stays dry does not.
    val times = remember(forecast.timeZone) { LocalTimes(forecast.timeZone) }
    val chance = forecast.chance?.takeIf { !Regex("\\b${it.pct}%").containsMatchIn(words) }?.words(times, shown.now)
    val turned by animateFloatAsState(if (open) 180f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "arrow")
    Surface(
        { open = !open }, enabled = enabled, shape = RoundedCornerShape(24.dp), color = SHADE, contentColor = Color.White,
    ) {
        Column(Modifier.animateContentSize(MaterialTheme.motionScheme.defaultSpatialSpec()).padding(horizontal = 16.dp)) {
            Row(Modifier.heightIn(min = 48.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Text(
                    chance ?: stringResource(R.string.now_how_sure),
                    Modifier.weight(1f, fill = false).padding(vertical = 10.dp), style = MaterialTheme.typography.titleMediumEmphasized,
                )
                Icon(painterResource(R.drawable.ic_now_expand), contentDescription = null, Modifier.rotate(turned))
            }
            if (open) {
                Text(
                    forecast.trackRecord?.words ?: stringResource(R.string.now_no_record),
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge,
                )
                Button(
                    doors.receipts, ButtonDefaults.shapes(), Modifier.padding(vertical = 12.dp), enabled = enabled,
                    colors = onSkyColours(),
                ) { Text(stringResource(R.string.now_receipts)) }
            }
        }
    }
}

/** Like "10% chance of rain before 3pm tomorrow". The hours belong to it: beside "Dry until 3pm" a bare number would argue. */
@Composable
private fun HeadlineChance.words(times: LocalTimes, now: Instant): String? {
    val what = stringResource(
        when (of) {
            ChanceOf.Rain -> R.string.now_rain_chance
            ChanceOf.HeavyRain -> R.string.now_heavy_rain_chance
            ChanceOf.Snow -> R.string.now_snow_chance
            ChanceOf.Thunder -> R.string.now_lightning_chance
            ChanceOf.Ice -> R.string.now_ice_chance
            ChanceOf.Fog -> R.string.now_fog_chance
            ChanceOf.Unknown -> return null
        },
        pct,
    )
    val to = clockAndDay(window.to, times, now)
    return when {
        window.from <= now -> stringResource(R.string.now_chance_before, what, to)
        times.date(window.from) == times.date(window.to) -> stringResource(R.string.now_chance_between, what, times.clock(window.from), to)
        else -> stringResource(R.string.now_chance_between, what, clockAndDay(window.from, times, now), to)
    }
}

/** Like "5pm", "midnight", "3pm tomorrow" or "the end of Sunday". */
@Composable
private fun clockAndDay(at: Instant, times: LocalTimes, now: Instant): String {
    val isMidnight = at == times.startOfDay(times.date(at))
    val day = times.day(if (isMidnight) at - 1.minutes else at, now)
    return when (day) {
        DayLabel.Today -> if (isMidnight) stringResource(R.string.now_midnight) else times.clock(at)
        DayLabel.Tomorrow ->
            if (isMidnight) stringResource(R.string.now_end_of_tomorrow) else stringResource(R.string.now_time_tomorrow, times.clock(at))
        else -> LocalResources.current.day(day).let {
            if (isMidnight) stringResource(R.string.now_end_of, it) else stringResource(R.string.now_time_on, times.clock(at), it)
        }
    }
}

@Composable
private fun ThatHour(hand: DayHand) {
    val stop by remember(hand) { derivedStateOf { hand.stop } }
    val at = hand.line.stops[stop.coerceAtMost(hand.line.stops.lastIndex)]
    val hour = hand.line.hour(at)
    val big = LocalConfiguration.current.fontScale >= 1.5f
    Column {
        Text(dayTime(hand, at), style = MaterialTheme.typography.titleLargeEmphasized.steady)
        if (big) {
            Temperature(hour)
            HourNumbers(hour)
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(20.dp), verticalAlignment = Alignment.CenterVertically) {
                Temperature(hour)
                HourNumbers(hour)
            }
        }
    }
}

@Composable
private fun Temperature(hour: Hour?) {
    val degrees = hour?.tempC.middle
    // The word is too long for the size of a number.
    val style = MaterialTheme.typography.let { if (degrees == null) it.headlineMediumEmphasized else it.displayLargeEmphasized }
    Text(LocalResources.current.degrees(degrees), style = style.steady)
}

@Composable
private fun HourNumbers(hour: Hour?) {
    val resources = LocalResources.current
    Column {
        Text(resources.rainChance(hour?.rainPct).replaceFirstChar(Char::uppercase), style = MaterialTheme.typography.titleMediumEmphasized.steady)
        for (worse in resources.snowAndLightning(hour)) Text(worse, style = MaterialTheme.typography.titleMedium.steady)
        hour?.tempC?.let { it.p10.roundToInt() to it.p90.roundToInt() }?.takeIf { (low, high) -> low < high }?.let { (low, high) ->
            Text(
                stringResource(R.string.now_likely_range, resources.degrees(low), resources.degrees(high)),
                style = MaterialTheme.typography.bodyLarge.steady,
            )
        }
    }
}

/** As large as it can be in four lines without breaking a word, and in lines of about the same length. */
@Composable
private fun Fitted(text: String, modifier: Modifier = Modifier, small: Boolean = false) {
    val type = MaterialTheme.typography
    val measurer = rememberTextMeasurer()
    BoxWithConstraints(modifier) {
        val largest = listOf(
            type.displayMediumEmphasized, type.displaySmallEmphasized, type.headlineLargeEmphasized,
            type.headlineMediumEmphasized, type.headlineSmallEmphasized,
        ).drop(if (small) 3 else if (maxWidth < 420.dp) 1 else 0).map { it.copy(lineBreak = LineBreak.Heading) }
        val room = Constraints(maxWidth = constraints.maxWidth)
        val style = remember(text, room, largest) {
            largest.firstOrNull { style ->
                measurer.measure(text, style, constraints = room).lineCount <= 4 &&
                    text.split(' ').all { measurer.measure(it, style).size.width <= room.maxWidth }
            } ?: largest.last()
        }
        Text(text, style = style)
    }
}

/** The same pale colours in light and dark, since the sky is the same too. */
@Composable
internal fun onSkyColours(scheme: ColorScheme = MaterialTheme.colorScheme): ButtonColors {
    val (pale, deep) = scheme.primaryAt(90.0) to scheme.primaryAt(10.0)
    // Disabled ones are on their way out, and a change of colour would only be a flash.
    return ButtonDefaults.buttonColors(pale, deep, disabledContainerColor = pale, disabledContentColor = deep)
}

/** Behind white words it can only make them easier to read. */
private val SHADE = Color.Black.copy(alpha = 0.28f)
