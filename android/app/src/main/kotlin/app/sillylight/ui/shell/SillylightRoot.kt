package app.sillylight.ui.shell

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Scaffold
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.Text
import androidx.compose.material3.WideNavigationRail
import androidx.compose.material3.WideNavigationRailItem
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberDecoratedNavEntries
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import app.sillylight.AppContainer
import app.sillylight.core.sky.skyPalette
import app.sillylight.ui.common.LocalPlainWords
import app.sillylight.ui.moments.momentsEntries
import app.sillylight.ui.moments.openMoment
import app.sillylight.ui.now.NowKey
import app.sillylight.ui.now.nowEntries
import app.sillylight.ui.patch.patchEntries
import app.sillylight.ui.place.placeEntries
import app.sillylight.ui.receipts.receiptsEntries
import app.sillylight.ui.settings.settingsEntries
import app.sillylight.ui.theme.SillylightTheme
import app.sillylight.ui.theme.severeColours
import app.sillylight.ui.theme.skyColours
import app.sillylight.ui.theme.wallpaperColours
import kotlinx.coroutines.channels.ReceiveChannel

@Composable
fun SillylightRoot(container: AppContainer, tappedMoments: ReceiveChannel<String>) {
    val shell = viewModel { ShellViewModel(container) }
    val settings by shell.settings.collectAsStateWithLifecycle()
    val sky by shell.skyState.collectAsStateWithLifecycle()
    val navigator = rememberNavigator()
    LaunchedEffect(navigator, tappedMoments) { for (id in tappedMoments) navigator.openMoment(id) }

    val colours = when {
        shell.isSevere && navigator.top == NowKey -> severeColours()
        settings.wallpaperColours -> wallpaperColours()
        else -> skyColours(remember(sky) { skyPalette(sky).seed.toArgb() })
    }
    SillylightTheme(colours) {
        SystemBarIcons(white = isSystemInDarkTheme() || navigator.top == NowKey)
        CompositionLocalProvider(LocalPlainWords provides settings.plainWords) {
            WithTabs(navigator) { Screens(container, shell, navigator) }
        }
    }
}

/** Each screen's own package says what its keys show, so that a new screen does not touch this file. */
@Composable
private fun Screens(container: AppContainer, shell: ShellViewModel, navigator: Navigator) {
    val screens = remember(container, shell, navigator) {
        entryProvider<NavKey> {
            nowEntries(container, shell, navigator)
            patchEntries(container, navigator)
            momentsEntries(container, navigator)
            receiptsEntries(container, navigator)
            placeEntries(container, navigator)
            settingsEntries(container, navigator)
        }
    }
    @Composable
    fun decorated(stack: List<NavKey>) = rememberDecoratedNavEntries(
        backStack = stack,
        entryDecorators = listOf(rememberSaveableStateHolderNavEntryDecorator(), rememberViewModelStoreNavEntryDecorator()),
        entryProvider = screens,
    )
    // Every stack, also those out of sight, or a tab would forget its scroll position when you leave it.
    val tabs = Tab.entries.associateWith { decorated(navigator.tabs.getValue(it)) }
    val menu = decorated(navigator.menu)
    NavDisplay(entries = navigator.open.flatMap(tabs::getValue) + menu, onBack = navigator::back)
}

/** A bar along the bottom, or a rail down the side when there is room for one. */
@Composable
private fun WithTabs(navigator: Navigator, content: @Composable () -> Unit) {
    val wide = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() } >= 600.dp
    if (wide) {
        Row(Modifier.fillMaxSize()) {
            WideNavigationRail(arrangement = Arrangement.Center) {
                for (tab in Tab.entries) {
                    WideNavigationRailItem(
                        selected = tab == navigator.tab,
                        onClick = { navigator.show(tab) },
                        icon = { TabIcon(tab, navigator.tab) },
                        label = { TabName(tab) },
                        railExpanded = false,
                    )
                }
            }
            Box(Modifier.weight(1f).consumeWindowInsets(WindowInsets.safeDrawing.only(WindowInsetsSides.Start))) { content() }
        }
    } else {
        Scaffold(
            contentWindowInsets = WindowInsets(0),
            bottomBar = {
                ShortNavigationBar {
                    for (tab in Tab.entries) {
                        ShortNavigationBarItem(
                            selected = tab == navigator.tab,
                            onClick = { navigator.show(tab) },
                            icon = { TabIcon(tab, navigator.tab) },
                            label = { TabName(tab) },
                        )
                    }
                }
            },
        ) { bar ->
            // Only what the bar covers. The keyboard is taller, and a screen has to know about the rest of it.
            Box(Modifier.padding(bar).consumeWindowInsets(bar)) { content() }
        }
    }
}

/** Filled when selected, so that the choice does not depend on colour. The label beside it is what TalkBack reads. */
@Composable
private fun TabIcon(tab: Tab, selected: Tab) =
    Icon(painterResource(if (tab == selected) tab.selectedIcon else tab.icon), contentDescription = null)

/** One word on one line. At double text on a small phone it grows only as far as there is room. */
@Composable
private fun TabName(tab: Tab) {
    val size = LocalTextStyle.current.fontSize
    Text(
        stringResource(tab.label), Modifier.padding(horizontal = 2.dp),
        autoSize = TextAutoSize.StepBased(size / 2, size, 0.5.sp), maxLines = 1,
    )
}

/** The upper sky is always deep enough for white icons, whatever the system theme. */
@Composable
private fun SystemBarIcons(white: Boolean) {
    val window = LocalActivity.current?.window ?: return
    SideEffect { WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars = !white }
}
