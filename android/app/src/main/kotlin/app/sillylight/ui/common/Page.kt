package app.sillylight.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.sillylight.R
import app.sillylight.core.api.Input
import app.sillylight.core.api.Source

/** A title over a list. Pass [onSettings] on the first screen of a tab and [onBack] on every other. */
@Composable
fun Page(title: String, onSettings: (() -> Unit)? = null, onBack: (() -> Unit)? = null, content: LazyListScope.() -> Unit) {
    Scaffold(
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            TopAppBar(
                title = { Text(title, Modifier.semantics { heading() }) },
                navigationIcon = {
                    onBack?.let {
                        IconButton(it) { Icon(painterResource(R.drawable.ic_arrow_back), stringResource(R.string.back)) }
                    }
                },
                actions = { onSettings?.let { SettingsButton(it) } },
            )
        },
    ) { insets ->
        Box(Modifier.fillMaxSize().padding(insets), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 640.dp).fillMaxWidth(),
                contentPadding = PaddingValues(start = 20.dp, top = 8.dp, end = 20.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                content = content,
            )
        }
    }
}

@Composable
fun SettingsButton(onClick: () -> Unit) {
    IconButton(onClick) { Icon(painterResource(R.drawable.ic_settings), stringResource(R.string.settings)) }
}

@Composable
fun Heading(text: String) {
    Text(text, Modifier.padding(top = 12.dp).semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
}

/** What should have been there, under what is. Nothing at all when nothing is missing. */
@Composable
fun Missing(inputs: List<Input>) {
    LocalResources.current.missing(inputs)?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
}

/** The lines that the licences ask us to show with the numbers. */
@Composable
fun Credits(sources: List<Source>) {
    Text(
        sources.joinToString("\n") { it.credit },
        Modifier.padding(top = 12.dp),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}
