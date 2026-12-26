package app.sillylight.ui.moments

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.sillylight.R
import app.sillylight.work.HAS_LIVE_UPDATES
import app.sillylight.work.makeMomentsChannel
import app.sillylight.work.mayNotifyAboutMoments

/** Once, and before Android 13 there is nothing to ask for: they switched it off themselves. */
fun mayAskAboutNews(answered: Boolean) = !answered && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

/**
 * Nothing at all when notifications are on. When [asking], whether they want them, with the reason before Android asks
 * its own question. Otherwise a quiet line and the way to the phone's settings.
 */
@SuppressLint("InlinedApi") // They are asked from Android 13 on, which `mayAskAboutNews` sees to.
@Composable
fun News(asking: Boolean, onAnswered: () -> Unit) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(context.mayNotifyAboutMoments()) }
    // They may be coming back from the settings.
    LifecycleResumeEffect(Unit) {
        allowed = context.mayNotifyAboutMoments()
        onPauseOrDispose {}
    }
    val ask = rememberLauncherForActivityResult(RequestPermission()) {
        allowed = context.mayNotifyAboutMoments()
        onAnswered()
    }
    if (allowed) return
    if (asking) {
        Card(
            Modifier.fillMaxWidth(),
            shape = MaterialTheme.shapes.extraLarge,
            colors = CardDefaults.cardColors(MaterialTheme.colorScheme.secondaryContainer, MaterialTheme.colorScheme.onSecondaryContainer),
        ) {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Icon(painterResource(R.drawable.ic_moments_notifications), contentDescription = null)
                Text(stringResource(R.string.moments_news), style = MaterialTheme.typography.titleLargeEmphasized)
                Text(stringResource(R.string.moments_news_about), style = MaterialTheme.typography.bodyLarge)
                if (HAS_LIVE_UPDATES) Text(stringResource(R.string.moments_news_live), style = MaterialTheme.typography.bodyLarge)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button({ ask.launch(Manifest.permission.POST_NOTIFICATIONS) }, ButtonDefaults.shapes()) {
                        Text(stringResource(R.string.moments_news_yes))
                    }
                    TextButton(onAnswered, ButtonDefaults.shapes()) { Text(stringResource(R.string.moments_news_no)) }
                }
            }
        }
    } else {
        Column {
            Text(stringResource(R.string.moments_news_off), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            TextButton({
                // Without it that page has no switch for our notifications.
                context.makeMomentsChannel()
                context.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
            }) { Text(stringResource(R.string.moments_news_settings)) }
        }
    }
}
