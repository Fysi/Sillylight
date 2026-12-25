@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sillylight.ui.patch

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import app.sillylight.R
import app.sillylight.core.api.GardenDay
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.Compass
import app.sillylight.core.patch.LitDay
import app.sillylight.core.patch.Skylines
import app.sillylight.core.patch.Spot
import app.sillylight.core.patch.Way
import app.sillylight.ui.common.Failure
import app.sillylight.ui.common.Waiting
import app.sillylight.ui.common.clock
import app.sillylight.ui.sky.toColor
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.hours

/** The garden on a table, with the sun in your hand. */
@Composable
fun MadeScreen(state: PatchState.Made, doors: PatchDoors) = PatchPage(doors.settings) { room ->
    val sunlit = rememberSunTime(state.sun)?.let { Sunlit(it, checkNotNull(state.sun), checkNotNull(state.skylines)) }
    val garden = sunlit?.let { rememberGarden(state, it) }
    val said = said(state)
    if (room.isWide) {
        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            // As large as it can stand there. What is left goes to the words.
            val picture = min(room.width * 0.56f, (room.height - 24.dp) * MODEL_ASPECT)
            Column(Modifier.fillMaxHeight().padding(start = 16.dp, bottom = 12.dp).width(picture), Arrangement.Center) {
                if (sunlit != null) GardenPicture(state, sunlit, garden, said, room.height - 24.dp, doors)
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(end = 24.dp, bottom = 24.dp), Arrangement.spacedBy(16.dp)) {
                if (sunlit != null) {
                    Readout(sunlit, said, garden)
                    Dial(sunlit)
                }
                MadeWords(state, said, doors)
            }
        }
    } else {
        Column(Modifier.widthIn(max = 640.dp).verticalScroll(rememberScrollState()).padding(bottom = 24.dp), Arrangement.spacedBy(12.dp)) {
            val inside = Modifier.padding(horizontal = 20.dp)
            if (sunlit != null) {
                Readout(sunlit, said, garden, inside)
                GardenPicture(state, sunlit, garden, said, room.height * 0.56f, doors)
                Dial(sunlit, inside)
            }
            Column(inside, Arrangement.spacedBy(16.dp)) { MadeWords(state, said, doors) }
        }
    }
}

/** The moment on show, the day that it is in, and what stands around the patch. */
private class Sunlit(val time: SunTime, val sun: PatchState.Sun, val skylines: Skylines)

/** The picture of it, and where the pin is on the scan. */
private class GardenImage(val middle: Spot, val gridNorthDeg: Double, val image: State<ReliefImage?>)

@Composable
private fun rememberGarden(state: PatchState.Made, sunlit: Sunlit): GardenImage? {
    val around = (state.picture as? PatchState.Picture.Ready)?.around ?: return null
    val view = remember(state.garden, around) {
        PatchView(around.scan.spotOf(state.garden.pin), SIDE_M, sunlit.skylines, state.patch.standingOn)
    }
    return GardenImage(view.middle, around.scan.gridNorthDeg, rememberReliefImage(around, view, { sunlit.time.sun }, rememberRise()))
}

/** Starts now, or at noon when it is dark. A new day opens at the hour that the last one was left at. */
@Composable
private fun rememberSunTime(sun: PatchState.Sun?): SunTime? {
    val shown = remember { Shown() }
    if (sun == null) return null
    shown.last?.takeIf { it.lit === sun.lit }?.let { return it }
    val day = sun.lit.day
    val start = shown.last?.let { day.midnight + (it.at - it.day.midnight) } ?: sun.now
    return SunTime(sun.lit, if (start in day.dawn..day.dusk) start else day.noon).also { shown.last = it }
}

private class Shown(var last: SunTime? = null)

/** What the server said about the day on show. Null while it has not, or when what we have is about another day. */
private fun said(state: PatchState.Made): GardenDay? {
    val day = (state.day as? Screen.Shown)?.value ?: return null
    val sun = state.sun ?: return null
    return day.takeIf { sun.times.date(it.from) == sun.lit.day.date }
}

/** The time and what the sun is doing then. It changes under the finger, so it is the largest thing here. */
@Composable
private fun Readout(sunlit: Sunlit, said: GardenDay?, garden: GardenImage?, modifier: Modifier = Modifier) {
    val (time, sun) = sunlit.time to sunlit.sun
    val today = sun.times.date(sun.now)
    val isLit = LitDay.isMost(time.litPct)
    Column(modifier) {
        if (time.day.date != today) Text(longDate(time.day.date, today), style = MaterialTheme.typography.titleMediumEmphasized)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                sun.times.clock(time.shownAt), Modifier.weight(1f), maxLines = 1,
                style = MaterialTheme.typography.displayMediumEmphasized.copy(fontFeatureSettings = "tnum"),
            )
            if (!animationsAreOff()) Play(time)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(
                painterResource(if (isLit) R.drawable.ic_patch_sun else R.drawable.ic_patch_shade), contentDescription = null,
                tint = if (isLit) reliefPaint().sunlit.toColor() else MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(LocalResources.current.light(time.sun, time.litPct), style = MaterialTheme.typography.titleLargeEmphasized)
        }
        Details(time, said, garden?.image?.value)
    }
}

/**
 * How high the sun is, and then what stands in its way or else what the clouds may do. It keeps its size, or the dial
 * would move away from the finger that is on it.
 */
@Composable
private fun Details(time: SunTime, said: GardenDay?, image: ReliefImage?) {
    val isUp = time.sun.altitude > 0
    val fromOutside = isUp && !LitDay.isMost(time.litPct) && image != null && image.fromOutside > 0.5
    val chance = said?.hours?.lastOrNull { it.at <= time.at && time.at < it.at + 1.hours }?.clearPct?.takeIf { isUp }
    val details = listOfNotNull(
        LocalResources.current.height(time.sun),
        if (fromOutside) stringResource(R.string.patch_outside) else chance?.let { stringResource(R.string.patch_clear_chance, it) },
    )
    Text(
        details.joinToString("\n"), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        minLines = if (LocalDensity.current.fontScale > 1.3f) 3 else 2,
    )
}

@Composable
private fun Play(time: SunTime) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    FilledIconButton(
        { time.play(scope, haptics) },
        shapes = IconButtonDefaults.shapes(), modifier = Modifier.size(IconButtonDefaults.mediumContainerSize()),
    ) {
        Icon(
            painterResource(if (time.playing) R.drawable.ic_patch_stop else R.drawable.ic_patch_play),
            stringResource(if (time.playing) R.string.patch_stop else R.string.patch_play), Modifier.size(32.dp),
        )
    }
}

@Composable
private fun Dial(sunlit: Sunlit, modifier: Modifier = Modifier) {
    val resources = LocalResources.current
    val (time, times) = sunlit.time to sunlit.sun.times
    val state = listOfNotNull(times.clock(time.shownAt), resources.light(time.sun, time.litPct), resources.height(time.sun)).joinToString(". ")
    DayDial(time, times, LocalHapticFeedback.current, stringResource(R.string.patch_dial), state, modifier)
}

@Composable
private fun GardenPicture(state: PatchState.Made, sunlit: Sunlit, garden: GardenImage?, said: GardenDay?, maxHeight: Dp, doors: PatchDoors) {
    val picture = state.picture
    if (picture is PatchState.Picture.Missing) {
        return Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.patch_picture_missing))
            Failure(picture.error, doors.retry)
        }
    }
    val room = Modifier.fillMaxWidth().modelHeight(maxHeight)
    if (garden == null) return Box(room, Alignment.Center) { Waiting(stringResource(R.string.patch_picture_asking)) }

    val seat = said?.bestSeat
    val chair = painterResource(R.drawable.ic_patch_chair)
    val (disc, ink) = MaterialTheme.colorScheme.primary to MaterialTheme.colorScheme.onPrimary
    val haptics = LocalHapticFeedback.current
    val way = seat?.let { Way.to(it.eastM, it.northM, garden.gridNorthDeg) }
    Model(garden.image, described(sunlit.skylines, way), { sunlit.time.drag(it, haptics) }, room) { placed ->
        patchRing(placed, garden.middle)
        if (seat != null) chair(placed, garden.middle.moved(seat.eastM, seat.northM), seat.northM >= 0, chair, disc, ink)
    }
    if (state.patch.coveragePct < ENOUGH_PCT) {
        Row(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_patch_gap), contentDescription = null, tint = MaterialTheme.colorScheme.error)
            Text(stringResource(R.string.patch_gaps, state.patch.coveragePct.roundToInt()), style = MaterialTheme.typography.titleSmall)
        }
    }
}

/** What the picture shows, for people who cannot see it. The time and the light are in the dial's own words. */
@Composable
private fun described(skylines: Skylines, seat: Way?): String {
    val resources = LocalResources.current
    val highest = remember(skylines) { (0 until 360).map(Int::toDouble).maxBy(skylines::height) }
    return listOfNotNull(
        stringResource(R.string.patch_model_described),
        seat?.let { stringResource(R.string.patch_model_seat, resources.way(it)) },
        stringResource(R.string.patch_skyline, resources.compass(Compass.of(highest)), skylines.height(highest).roundToInt()),
    ).joinToString(" ")
}

/** How wide the block is that stands on the page: a garden and what is around it, not the whole street. */
private const val SIDE_M = 48.0

/** The server gives no best seat below this either, because gaps count as open sky. */
private const val ENOUGH_PCT = 90.0
