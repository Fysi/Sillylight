package app.sillylight.ui.now

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxWithConstraintsScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.add
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.R
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Place
import app.sillylight.core.api.Sky
import app.sillylight.core.load.Screen
import app.sillylight.core.now.mostSerious
import app.sillylight.core.now.officialFirst
import app.sillylight.core.now.stillSaid
import app.sillylight.core.sky.SkyState
import app.sillylight.core.sky.TEXT_BAND
import app.sillylight.core.sky.skyPalette
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.common.ScreenState
import app.sillylight.ui.common.words
import app.sillylight.ui.place.PlaceKey
import app.sillylight.ui.settings.SettingsKey
import app.sillylight.ui.shell.Navigator
import app.sillylight.ui.shell.ShellViewModel
import app.sillylight.ui.shell.Tab
import app.sillylight.ui.sky.SkyBackground
import app.sillylight.ui.sky.toColor
import app.sillylight.ui.theme.SillylightTheme
import app.sillylight.ui.theme.severeColours
import app.sillylight.ui.theme.skyColours
import kotlinx.serialization.Serializable

@Serializable
data object NowKey : NavKey

/** Everything that a tap on Now can do outside it. */
class NowDoors(
    val refresh: () -> Unit,
    val settings: () -> Unit,
    /** Search for a place. */
    val place: () -> Unit,
    val lookAt: (Place) -> Unit,
    val receipts: () -> Unit,
    val garden: () -> Unit,
    /** Somebody new has seen what there is to see. */
    val welcomed: () -> Unit,
)

fun EntryProviderScope<NavKey>.nowEntries(container: AppContainer, shell: ShellViewModel, navigator: Navigator) {
    entry<NowKey> {
        val now = viewModel { NowViewModel(container) }
        val state by now.state.collectAsStateWithLifecycle()
        val sky by shell.sky.collectAsStateWithLifecycle()
        val drawn by shell.skyState.collectAsStateWithLifecycle()
        val settings by shell.settings.collectAsStateWithLifecycle()
        val doors = remember(now, shell, navigator) {
            NowDoors(
                refresh = {
                    now.refresh()
                    shell.refresh()
                },
                settings = { navigator.openMenu(SettingsKey) },
                place = { navigator.open(PlaceKey) },
                lookAt = now::lookAt,
                receipts = { navigator.show(Tab.Receipts) },
                garden = {
                    now.welcomed()
                    navigator.show(Tab.Patch)
                },
                welcomed = now::welcomed,
            )
        }
        SideEffect { shell.isSevere = state.forecast.officialFirst(mostSerious(state, sky)) }
        NowScreen(state, sky, drawn, settings.wallpaperColours, doors)
    }
}

/** The replies come one by one, so one of them can know about a hazard while the others still joke. */
private fun mostSerious(state: NowState, sky: Screen<Sky>): Mood =
    mostSerious(listOfNotNull(state.forecast.shown?.mood, state.outlook.shown?.mood, state.answers.shown?.mood, sky.shown?.mood))

@Composable
fun NowScreen(state: NowState, sky: Screen<Sky>, drawn: SkyState, wallpaperColours: Boolean, doors: NowDoors) {
    val mood = mostSerious(state, sky)
    val serious = mood != Mood.Witty || (state.forecast as? Screen.Shown)?.isOld == true
    CompositionLocalProvider(LocalPlainWords provides (LocalPlainWords.current || serious)) {
        if (state.forecast.officialFirst(mood)) SillylightTheme(severeColours()) { HazardScreen(state, sky, doors) }
        else SkyScreen(state, sky, drawn, wallpaperColours, isHazard = mood == Mood.Hazard, doors)
    }
}

internal val <T> Screen<T>.shown: T? get() = (this as? Screen.Shown)?.value

/** The day as a sky that can be dragged. */
@Composable
private fun SkyScreen(state: NowState, sky: Screen<Sky>, drawn: SkyState, wallpaperColours: Boolean, isHazard: Boolean, doors: NowDoors) {
    val hand = rememberDayHand(state.forecast, sky)
    fun skyNow() = hand?.sky ?: drawn
    // Not the sky itself but the colour that grows from it, which changes a few times a day.
    val seed by remember(hand, drawn) { derivedStateOf { skyPalette(skyNow()).seed.toArgb() } }
    SillylightTheme(if (wallpaperColours) MaterialTheme.colorScheme else skyColours(seed)) {
        BoxWithConstraints(Modifier.fillMaxSize().behindTheClock { skyPalette(skyNow()).zenith.toColor() }) {
            if (maxWidth >= 800.dp && maxHeight >= 480.dp) {
                // Behind both, so that the clock and the battery lie on the sky across the whole width.
                Row(Modifier.fillMaxSize().drawBehind { drawRect(skyPalette(skyNow()).zenith.toColor()) }) {
                    BoxWithConstraints(Modifier.weight(1f).fillMaxHeight()) {
                        SkyAndSheet(state, hand, ::skyNow, isHazard, doors) { Hours(state.forecast, hand, doors, readsAloud = false) }
                    }
                    Surface(
                        Modifier.weight(1f).fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                            .padding(top = 8.dp),
                        shape = SHEET, color = MaterialTheme.colorScheme.surfaceContainerLow,
                    ) {
                        LazyColumn(contentPadding = sheetPadding()) {
                            item { state.fortnight?.let { Fortnight(it, doors) } }
                            item { Rest(state, sky, hand, doors) }
                        }
                    }
                }
            } else {
                SkyAndSheet(state, hand, ::skyNow, isHazard, doors) { heroGone ->
                    // First, or somebody who has just arrived does not see that there is more.
                    state.fortnight?.let { Fortnight(it, doors) }
                    Hours(state.forecast, hand, doors, readsAloud = heroGone)
                    Rest(state, sky, hand, doors)
                }
            }
        }
    }
}

/**
 * The clock and the battery are white on this screen. On a wide one the clock lies on the shell's rail, to the left of
 * where this screen begins, and has to be readable there too.
 */
@Composable
internal fun Modifier.behindTheClock(colour: () -> Color): Modifier {
    val clock = WindowInsets.safeDrawing.getTop(LocalDensity.current).toFloat()
    return drawBehind { drawRect(colour(), Offset(-size.width, 0f), Size(2 * size.width, clock)) }
}

private val SHEET = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)

/** The words on the sky, and a sheet that begins at the horizon and scrolls up over it. */
@Composable
private fun BoxWithConstraintsScope.SkyAndSheet(
    state: NowState, hand: DayHand?, sky: () -> SkyState, isHazard: Boolean, doors: NowDoors, sheet: @Composable (heroGone: Boolean) -> Unit,
) {
    val screenHeight = constraints.maxHeight
    val density = LocalDensity.current
    // The clock and battery are white here, so a light sheet must never slide under them.
    val clock = WindowInsets.safeDrawing.getTop(density)
    var textHeight by remember { mutableIntStateOf(0) }
    val textBottom = clock + textHeight
    val list = rememberLazyListState()
    val corner = with(density) { 28.dp.toPx() }
    val heroGone by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > textHeight / 2 } }
    SkyBackground(
        sky, { textBottom.toFloat() / screenHeight },
        visible = { (clock + list.sheetTop(screenHeight) + corner) / screenHeight },
        // With the sheet at the top only the strip behind the clock is left.
        moving = { list.sheetTop(screenHeight) > 0 },
    )
    LazyColumn(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)), list) {
        item { Hero(state, hand, isHazard, doors, Modifier.onSizeChanged { textHeight = it.height }) }
        // The strip where the sun lives: from the end of the text down to the horizon.
        item { Spacer(Modifier.height(with(density) { (textBottom * (1 / TEXT_BAND - 1)).toInt().toDp() })) }
        item {
            val rest = with(density) { (screenHeight - textBottom / TEXT_BAND).toInt().coerceAtLeast(0).toDp() }
            Surface(Modifier.fillParentMaxWidth().heightIn(min = rest), shape = SHEET, color = MaterialTheme.colorScheme.surfaceContainerLow) {
                Box(contentAlignment = Alignment.TopCenter) {
                    Column(Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(sheetPadding())) { sheet(heroGone) }
                }
            }
        }
    }
}

/** Clear of a cutout at the side, and of the bar at the bottom where the shell has no bar of its own. */
@Composable
internal fun sheetPadding(): PaddingValues {
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
    return sides.add(WindowInsets(20.dp, 20.dp, 20.dp, 20.dp)).asPaddingValues()
}

/** How far down the list the sheet begins. It is the third item. */
private fun LazyListState.sheetTop(otherwise: Int): Int = layoutInfo.visibleItemsInfo.find { it.index == 2 }?.offset?.coerceAtLeast(0) ?: otherwise

/** The ribbon, and what else the forecast says beside its headline. */
@Composable
private fun Hours(forecast: Screen<Forecast>, hand: DayHand?, doors: NowDoors, readsAloud: Boolean) {
    // The sky says so already.
    if (forecast == Screen.Loading) return
    ScreenState(forecast, doors.refresh) { shown ->
        if (hand == null) return@ScreenState Text(stringResource(R.string.now_no_hours), Modifier.padding(top = 12.dp))
        val stop by remember(hand) { derivedStateOf { hand.stop } }
        Ribbon(hand, Modifier.padding(top = 12.dp))
        RibbonButtons(hand, Modifier.padding(top = 8.dp)) {
            Text(stringResource(R.string.now_ribbon_hint), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        // The big numbers have scrolled away.
        if (readsAloud && stop > 0) Text(spoken(hand, stop), Modifier.padding(top = 4.dp), style = MaterialTheme.typography.titleMediumEmphasized.steady)
        if (shown.stillSaid) Beside(shown.value, Modifier.padding(top = 12.dp))
    }
}

/** Worst first, as the server sends them. */
@Composable
internal fun Beside(forecast: Forecast, modifier: Modifier = Modifier) {
    Column(modifier, Arrangement.spacedBy(8.dp)) {
        for (line in forecast.beside) Text(line.words, style = MaterialTheme.typography.bodyLarge)
        if (!forecast.calibrated) Text(stringResource(R.string.not_calibrated), style = MaterialTheme.typography.bodyLarge)
    }
}
