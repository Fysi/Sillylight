package app.sillylight.ui.shell

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.navigation3.runtime.NavBackStack
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.rememberNavBackStack
import app.sillylight.R
import app.sillylight.ui.moments.MomentsKey
import app.sillylight.ui.now.NowKey
import app.sillylight.ui.patch.PatchKey
import app.sillylight.ui.receipts.ReceiptsKey

/** The four places in the navigation bar. */
enum class Tab(
    val key: NavKey,
    @StringRes val label: Int,
    @DrawableRes val icon: Int,
    @DrawableRes val selectedIcon: Int,
) {
    Now(NowKey, R.string.tab_now, R.drawable.ic_now, R.drawable.ic_now_selected),
    Patch(PatchKey, R.string.tab_patch, R.drawable.ic_patch, R.drawable.ic_patch_selected),
    Moments(MomentsKey, R.string.tab_moments, R.drawable.ic_moments, R.drawable.ic_moments_selected),
    Receipts(ReceiptsKey, R.string.tab_receipts, R.drawable.ic_receipts, R.drawable.ic_receipts_selected),
}

/**
 * Where the user is. Each tab remembers how deep they went in it. Settings and its pages lie on top of whichever tab
 * they were opened from.
 */
class Navigator(
    selected: MutableState<Tab>,
    val tabs: Map<Tab, NavBackStack<NavKey>>,
    val menu: NavBackStack<NavKey>,
) {
    var tab: Tab by selected
        private set

    /** The tabs that lie on top of each other, under the menu. Going back from any tab leads to Now, then out. */
    val open: List<Tab> get() = listOf(Tab.Now, tab).distinct()

    /** The screen on show. */
    val top: NavKey get() = menu.lastOrNull() ?: tabs.getValue(tab).last()

    /** Tapping the tab you are in goes back to its first screen. */
    fun show(tab: Tab) {
        if (tab == this.tab && menu.isEmpty()) tabs.getValue(tab).apply { while (size > 1) removeLastOrNull() }
        menu.clear()
        this.tab = tab
    }

    /** Opens a further screen in the current tab. */
    fun open(key: NavKey) = tabs.getValue(tab).addOnce(key)

    /** Opens settings, or a page of it. */
    fun openMenu(key: NavKey) = menu.addOnce(key)

    fun back() {
        val current = tabs.getValue(tab)
        when {
            menu.isNotEmpty() -> menu.removeLastOrNull()
            current.size > 1 -> current.removeLastOrNull()
            else -> tab = Tab.Now
        }
    }

    /** A double tap opens one screen, not two. */
    private fun NavBackStack<NavKey>.addOnce(key: NavKey) {
        if (lastOrNull() != key) add(key)
    }
}

@Composable
fun rememberNavigator(): Navigator {
    val selected = rememberSaveable { mutableStateOf(Tab.Now) }
    val tabs = Tab.entries.associateWith { rememberNavBackStack(it.key) }
    val menu = rememberNavBackStack()
    return remember { Navigator(selected, tabs, menu) }
}
