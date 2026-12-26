package app.sillylight.ui.settings

import android.content.res.Resources
import androidx.annotation.RawRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation3.runtime.EntryProviderScope
import androidx.navigation3.runtime.NavKey
import app.sillylight.AppContainer
import app.sillylight.BuildConfig
import app.sillylight.Deletion
import app.sillylight.R
import app.sillylight.core.api.RequestNote
import app.sillylight.core.api.Source
import app.sillylight.core.store.Settings
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.common.Heading
import app.sillylight.ui.common.Page
import app.sillylight.ui.common.Waiting
import app.sillylight.ui.common.clock
import app.sillylight.ui.common.error
import app.sillylight.ui.shell.Navigator
import app.sillylight.wallpaper.offerSkyWallpaper
import kotlinx.serialization.Serializable

@Serializable
data object SettingsKey : NavKey

@Serializable
data object SourcesKey : NavKey

@Serializable
data object PrivacyKey : NavKey

@Serializable
data object AboutKey : NavKey

fun EntryProviderScope<NavKey>.settingsEntries(container: AppContainer, navigator: Navigator) {
    entry<SettingsKey> {
        val model = viewModel { SettingsViewModel(container) }
        val settings by model.settings.collectAsStateWithLifecycle()
        val deletion by model.deletion.collectAsStateWithLifecycle()
        val context = LocalContext.current
        val onSkyWallpaper = remember(context) { context.offerSkyWallpaper() }
        SettingsScreen(settings, deletion, model::change, model::deleteMyData, navigator::openMenu, navigator::back, onSkyWallpaper)
    }
    entry<SourcesKey> {
        val model = viewModel { SourcesViewModel(container) }
        val sources by model.sources.collectAsStateWithLifecycle()
        SourcesScreen(sources, navigator::back)
    }
    entry<PrivacyKey> { PrivacyScreen(navigator::back) }
    entry<AboutKey> { AboutScreen(remember { container.api.recentRequests() }, navigator::back) }
}

@Composable
fun SettingsScreen(
    settings: Settings,
    deletion: Deletion,
    onChange: (Settings) -> Unit,
    onDelete: () -> Unit,
    onOpen: (NavKey) -> Unit,
    onBack: () -> Unit,
    onSkyWallpaper: (() -> Unit)?,
) {
    var asking by rememberSaveable { mutableStateOf(false) }
    Page(stringResource(R.string.settings), onBack = onBack) {
        item {
            Choice(stringResource(R.string.plain_words), stringResource(R.string.plain_words_about), settings.plainWords) {
                onChange(settings.copy(plainWords = it))
            }
        }
        item {
            Choice(stringResource(R.string.wallpaper), stringResource(R.string.wallpaper_about), settings.wallpaperColours) {
                onChange(settings.copy(wallpaperColours = it))
            }
        }
        onSkyWallpaper?.let { open -> item { Way(stringResource(R.string.sky_wallpaper), stringResource(R.string.sky_wallpaper_about), open) } }
        item { Way(stringResource(R.string.sources)) { onOpen(SourcesKey) } }
        item { Way(stringResource(R.string.privacy)) { onOpen(PrivacyKey) } }
        item { Way(stringResource(R.string.about)) { onOpen(AboutKey) } }
        item { Way(stringResource(R.string.delete_my_data), stringResource(R.string.delete_about)) { asking = true } }
        item { DeletionNote(deletion) }
    }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text(stringResource(R.string.delete_question)) },
            text = { Text(stringResource(R.string.delete_about)) },
            confirmButton = {
                TextButton({
                    asking = false
                    onDelete()
                }) { Text(stringResource(R.string.delete_confirm)) }
            },
            dismissButton = { TextButton({ asking = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun DeletionNote(deletion: Deletion) = when (deletion) {
    Deletion.NotAsked -> Unit
    Deletion.Running -> Waiting(stringResource(R.string.delete_running))
    Deletion.Done -> Announced(stringResource(R.string.delete_done))
    is Deletion.ServerFailed ->
        Announced(stringResource(R.string.delete_server_failed) + " " + LocalResources.current.error(deletion.error))
}

@Composable
private fun Announced(text: String) =
    Text(text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)

@Composable
private fun Choice(title: String, about: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(on, role = Role.Switch, onValueChange = onChange).padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TitleAndAbout(title, about, Modifier.weight(1f))
        Switch(on, onCheckedChange = null)
    }
}

@Composable
private fun Way(title: String, about: String? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(role = Role.Button, onClick = onClick).padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) { TitleAndAbout(title, about) }
}

@Composable
private fun TitleAndAbout(title: String, about: String?, modifier: Modifier = Modifier) {
    Column(modifier) {
        Text(title, style = MaterialTheme.typography.titleMediumEmphasized)
        about?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}

/** [sources] are those of everything on the phone at the moment. Null while we look. */
@Composable
fun SourcesScreen(sources: List<Source>?, onBack: () -> Unit) = Page(stringResource(R.string.sources), onBack = onBack) {
    item { Text(stringResource(R.string.sources_intro)) }
    if (sources != null && sources.isEmpty()) item { Text(stringResource(R.string.sources_none)) }
    items(sources.orEmpty()) { source ->
        Linked(source.url) {
            Text(source.name, style = MaterialTheme.typography.titleMediumEmphasized)
            Text(source.credit)
            Text(source.licence, style = MaterialTheme.typography.bodySmall)
            if (source.modified) Text(stringResource(R.string.sources_modified), style = MaterialTheme.typography.bodySmall)
        }
    }
    item { Heading(stringResource(R.string.software)) }
    items(SOFTWARE) { software ->
        Linked(software.url) {
            Text(software.name, style = MaterialTheme.typography.titleMediumEmphasized)
            Text(software.licence, style = MaterialTheme.typography.bodySmall)
        }
    }
    for (text in listOf(R.raw.licence_apache, R.raw.licence_material_kolor)) item { Licence(text) }
}

@Composable
private fun Linked(url: String, content: @Composable () -> Unit) {
    val browser = LocalUriHandler.current
    val open = stringResource(R.string.open_website)
    Card(
        Modifier.fillMaxWidth().clickable(onClickLabel = open, role = Role.Button) {
            // Compose throws when no app can open a link.
            try { browser.openUri(url) } catch (_: IllegalArgumentException) { }
        },
        shape = MaterialTheme.shapes.large,
    ) {
        Row(Modifier.padding(20.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) { content() }
            Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = null) // The click label says it.
        }
    }
}

@Composable
private fun Licence(@RawRes text: Int) {
    val resources: Resources = LocalResources.current
    // The files are laid out for a screen 80 letters wide. Only the paragraphs matter here.
    val paragraphs = remember(text) {
        resources.openRawResource(text).use { it.readBytes().decodeToString() }.trim().split(Regex("\\n\\s*\\n"))
            .map { it.trim().replace(Regex("\\s+"), " ") }
    }
    Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (paragraph in paragraphs) Text(paragraph, style = MaterialTheme.typography.bodySmall)
    }
}

private class Software(val name: String, val licence: String, val url: String)

/** What the release contains that we did not write. */
private val SOFTWARE = listOf(
    Software("Android Jetpack and Jetpack Compose", "Apache License 2.0", "https://developer.android.com/jetpack"),
    Software("Kotlin and the Kotlin libraries", "Apache License 2.0", "https://kotlinlang.org"),
    Software("OkHttp and Okio", "Apache License 2.0", "https://square.github.io/okhttp"),
    Software("Public Suffix List, inside OkHttp", "Mozilla Public License 2.0", "https://publicsuffix.org"),
    Software("Material Symbols, for the icons", "Apache License 2.0", "https://fonts.google.com/icons"),
    Software("Material Color Utilities", "Apache License 2.0. Kotlin version by MaterialKolor, MIT License", "https://github.com/jordond/materialkolor"),
)

@Composable
fun PrivacyScreen(onBack: () -> Unit) = Page(stringResource(R.string.privacy), onBack = onBack) {
    for (paragraph in listOf(
        R.string.privacy_place, R.string.privacy_pin, R.string.privacy_postcode, R.string.privacy_squares, R.string.privacy_address,
        R.string.privacy_moments, R.string.privacy_delete, R.string.privacy_backup, R.string.privacy_wallpaper,
        R.string.privacy_tracking,
    )) item { Text(stringResource(paragraph)) }
}

@Composable
fun AboutScreen(requests: List<RequestNote>, onBack: () -> Unit) = Page(stringResource(R.string.about), onBack = onBack) {
    item { Text(stringResource(R.string.about_app)) }
    item { Text(stringResource(R.string.about_version, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)) }
    item { Heading(stringResource(R.string.about_requests)) }
    item { Text(stringResource(R.string.about_requests_intro)) }
    items(requests) { note ->
        val time = UTC.clock(note.at)
        Text(stringResource(R.string.about_request, time, note.route, note.status, note.id ?: stringResource(R.string.unknown)))
    }
}

/** As in the server's log. */
private val UTC = LocalTimes("UTC")
