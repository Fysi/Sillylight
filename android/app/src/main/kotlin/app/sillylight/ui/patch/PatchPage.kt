@file:OptIn(ExperimentalMaterial3Api::class)

package app.sillylight.ui.patch

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.ui.common.SettingsButton

/** Like `Page`, for screens that are mostly a picture: that wants the whole width, or half of a wide screen. */
@Composable
fun PatchPage(onSettings: () -> Unit, content: @Composable (Room) -> Unit) = Scaffold(
    contentWindowInsets = WindowInsets.safeDrawing,
    topBar = {
        TopAppBar(
            title = { Text(stringResource(R.string.tab_patch), Modifier.semantics { heading() }) },
            actions = { SettingsButton(onSettings) },
        )
    },
) { insets ->
    BoxWithConstraints(Modifier.fillMaxSize().padding(insets), Alignment.TopCenter) {
        content(Room(maxWidth, maxHeight))
    }
}

/** What there is between the title and the tabs. */
class Room(val width: Dp, val height: Dp) {
    /** Then the words go beside the picture, not under it. */
    val isWide get() = width >= 480.dp && width > height
}
