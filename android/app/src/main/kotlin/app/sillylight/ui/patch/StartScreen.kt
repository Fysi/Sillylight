package app.sillylight.ui.patch

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.StandingOn
import app.sillylight.core.patch.SunDay
import app.sillylight.core.patch.Terrain
import app.sillylight.core.patch.exampleGarden
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.AndroidsLocationButton
import app.sillylight.ui.common.Located
import app.sillylight.ui.common.rememberLocate
import kotlin.time.Duration.Companion.hours
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.datetime.LocalDate

/** Before there is a pin: what this is, on a garden that nobody has, and four ways to begin. */
@Composable
fun StartScreen(place: Place?, doors: PatchDoors) =
    PatchPage(doors.settings) { room ->
        val beginnings = @Composable { Beginnings(place, doors.lookAround, doors.search) }
        if (room.isWide) {
            Row(horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).fillMaxHeight().padding(start = 16.dp, bottom = 16.dp), Arrangement.Center) {
                    ExampleModel(room.height - 64.dp)
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(end = 24.dp, bottom = 24.dp), Arrangement.spacedBy(16.dp)) {
                    Title()
                    About()
                    beginnings()
                }
            }
        } else {
            Column(
                Modifier.widthIn(max = 640.dp).verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
                Arrangement.spacedBy(16.dp),
            ) {
                Title()
                ExampleModel(room.height * 0.4f)
                About()
                beginnings()
            }
        }
    }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Title() =
    Text(stringResource(R.string.patch_title), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmallEmphasized)

@Composable
private fun About() = Text(stringResource(R.string.patch_about), style = MaterialTheme.typography.bodyLarge)

/** Runs its day once when the page opens, and then belongs to the finger. */
@Composable
private fun ExampleModel(maxHeight: Dp) {
    val example by produceState<Surroundings?>(null) {
        value = withContext(Dispatchers.Default) { exampleGarden().let { Surroundings(it, Terrain(it)) } }
    }
    val day = remember { SunDay(CellPoint(51.48, 0.0), LocalDate(2027, 3, 20), LocalTimes("Europe/London")) }
    val hour = remember { Animatable(FIRST_HOUR) }
    LaunchedEffect(example != null) {
        // Until the middle of the afternoon, when the shade is long enough to show the shapes and short enough to see past.
        if (example != null) hour.animateTo(LAST_HOUR, tween(5_000, easing = FastOutSlowInEasing))
    }
    val scope = rememberCoroutineScope()
    val rise = rememberRise()
    val size = Modifier.fillMaxWidth().modelHeight(maxHeight)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        example?.let { garden ->
            val image = rememberReliefImage(
                garden, remember(garden) { PatchView(garden.scan.pin, EXAMPLE_SIDE_M, skylines = null, StandingOn.Ground) },
                sun = { day.sun(day.dawn + hour.value.toDouble().hours) }, rise = rise,
            )
            Model(
                image, stringResource(R.string.patch_invented_described),
                onDrag = { scope.launch { hour.snapTo((hour.value + it * HOURS).coerceIn(0f, HOURS)) } }, size,
            )
        } ?: Spacer(size)
        Text(
            stringResource(R.string.patch_invented), Modifier.fillMaxWidth(), textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Beginnings(place: Place?, onLookAround: (Pin, Float?) -> Unit, onSearch: () -> Unit) {
    var looking by remember { mutableStateOf(false) }
    var located by remember { mutableStateOf<Located?>(null) }
    var noButton by remember { mutableStateOf(false) }
    val locate = rememberLocate(exactly = true) {
        looking = false
        located = it
        if (it is Located.At) onLookAround(it.pin, it.accuracyM)
    }
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        val centre = place?.centre
        if (place != null && centre != null) {
            Big(stringResource(R.string.patch_start_from, place.name), R.drawable.ic_patch, isFirst = true) { onLookAround(centre, null) }
            Big(stringResource(R.string.patch_find_other), R.drawable.ic_patch_search, onClick = onSearch)
        } else {
            Big(stringResource(R.string.patch_find), R.drawable.ic_patch_search, isFirst = true, onClick = onSearch)
        }
        if (looking) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
                Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
            ) {
                LoadingIndicator(Modifier.size(32.dp))
                Text(stringResource(R.string.patch_locating))
            }
        } else if (noButton) {
            Text(stringResource(R.string.patch_no_button), Modifier.padding(8.dp).semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyMedium)
        } else {
            val look = {
                if (!looking) { // A double tap.
                    looking = true
                    located = null
                    locate()
                }
            }
            val words = stringResource(R.string.patch_locate)
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.CINNAMON_BUN) Big(words, R.drawable.ic_patch_locate, onClick = look)
            else AndroidsLocationButton(
                words, ButtonDefaults.MediumContainerHeight,
                onAnswer = { allowed -> if (allowed) look() else located = Located.NotAllowed }, onBroken = { noButton = true },
            )
        }
        located?.let { NotLocated(it) }
        TextButton({ onLookAround(OBSERVATORY, null) }, Modifier.align(Alignment.CenterHorizontally)) { Text(stringResource(R.string.patch_example)) }
    }
    Text(
        stringResource(R.string.patch_private),
        style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Big(text: String, icon: Int, isFirst: Boolean = false, onClick: () -> Unit) {
    val size = ButtonDefaults.MediumContainerHeight
    val content = @Composable {
        Icon(painterResource(icon), contentDescription = null, Modifier.size(ButtonDefaults.iconSizeFor(size)))
        Text(text, Modifier.padding(start = ButtonDefaults.iconSpacingFor(size)), style = MaterialTheme.typography.titleMediumEmphasized)
    }
    val modifier = Modifier.fillMaxWidth().heightIn(min = size)
    if (isFirst) Button(onClick, shapes = ButtonDefaults.shapesFor(size), modifier = modifier) { content() }
    else FilledTonalButton(onClick, shapes = ButtonDefaults.shapesFor(size), modifier = modifier) { content() }
}

/** Why the phone could not say where it is, with the way to change that. */
@Composable
private fun NotLocated(located: Located) {
    val context = LocalContext.current
    val (why, settings) = when (located) {
        is Located.At -> return
        Located.NotAllowed ->
            // The settings have nothing to allow where Android's own button asks each time.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.CINNAMON_BUN) R.string.patch_not_shared to null
            else R.string.patch_not_allowed to
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
        Located.SwitchedOff -> R.string.patch_switched_off to Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)
        Located.NotFound -> R.string.patch_not_found to null
    }
    Column(Modifier.padding(horizontal = 8.dp)) {
        Text(stringResource(why), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyMedium)
        settings?.let { TextButton({ context.startActivity(it) }) { Text(stringResource(R.string.patch_open_settings)) } }
    }
}

/** A public landmark: the courtyard of the Royal Observatory in Greenwich. */
val OBSERVATORY = Pin(51.4779, -0.0015)

private const val EXAMPLE_SIDE_M = 48.0
private const val HOURS = 12.5f
private const val FIRST_HOUR = 0.8f
private const val LAST_HOUR = 8.5f
