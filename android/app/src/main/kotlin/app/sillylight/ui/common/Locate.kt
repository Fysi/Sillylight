package app.sillylight.ui.common

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.location.Location
import android.location.LocationManager
import android.location.LocationRequest
import android.os.Build
import android.os.CancellationSignal
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions
import androidx.annotation.RequiresApi
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.locationbutton.compose.LocationButton
import androidx.core.locationbutton.compose.LocationButtonTextType
import app.sillylight.core.api.Pin
import kotlin.coroutines.resume
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine

/** What came of asking the phone where it is. Nothing here writes the position down. */
sealed interface Located {
    /** Probably within [accuracyM] metres. */
    class At(val pin: Pin, val accuracyM: Float) : Located

    /** Refused, or only a rough position was allowed where an exact one was asked for. */
    data object NotAllowed : Located

    /** Location is off for the whole phone. */
    data object SwitchedOff : Located

    /** Nothing arrived within half a minute, which is normal indoors. */
    data object NotFound : Located
}

/**
 * Asks for permission if it has to, then for the position, once. Call what this returns from a tap and never by itself.
 * From Android 17 no question brings the exact position, only [AndroidsLocationButton], so call this after its answer.
 *
 * A place for the forecast is rounded to about a kilometre, so ask [exactly] only for a pin in a garden.
 */
@Composable
fun rememberLocate(exactly: Boolean, onResult: (Located) -> Unit): () -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val currentOnResult by rememberUpdatedState(onResult)
    fun look() {
        scope.launch { currentOnResult(context.locate(exactly)) }
    }
    val permission = rememberLauncherForActivityResult(RequestMultiplePermissions()) { look() }
    return {
        if (context.mayLocate(exactly)) look()
        // Android ignores a request for the exact position that does not also ask for the rough one.
        else permission.launch(if (exactly) arrayOf(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION) else arrayOf(ACCESS_COARSE_LOCATION))
    }
}

/**
 * Android's own button for the exact position, for this visit only. It says nothing when somebody refuses.
 *
 * Android draws it above everything else in the window, bars included, so it is there only while all of it is in sight.
 * Until then an empty button keeps its place.
 */
@RequiresApi(Build.VERSION_CODES.CINNAMON_BUN)
@Composable
fun AndroidsLocationButton(described: String, height: Dp, onAnswer: (allowed: Boolean) -> Unit, onBroken: () -> Unit) {
    var isInSight by remember { mutableStateOf(false) }
    val colours = MaterialTheme.colorScheme
    Box(
        Modifier.fillMaxWidth().height(height)
            .onGloballyPositioned { isInSight = it.boundsInWindow().height >= it.size.height - 1 }
            .background(colours.secondaryContainer, CircleShape)
            .then(if (isInSight) Modifier else Modifier.semantics { contentDescription = described }),
    ) {
        if (isInSight) LocationButton(
            // Android insists on a margin around what it draws. It goes outside, so that the button lines up with others.
            Modifier.layout { button, room ->
                val margin = MARGIN.roundToPx()
                val drawn = button.measure(Constraints.fixed(room.maxWidth + 2 * margin, room.maxHeight + 2 * margin))
                layout(room.maxWidth, room.maxHeight) { drawn.place(-margin, -margin) }
            },
            backgroundColor = colours.secondaryContainer,
            iconTint = colours.onSecondaryContainer,
            textColor = colours.onSecondaryContainer,
            cornerRadius = height / 2,
            // It has one line for its words, whatever the size of the text.
            textType = if (LocalDensity.current.fontScale > 1.3f) LocationButtonTextType.PreciseLocation else LocationButtonTextType.UsePreciseLocation,
            clickablePadding = PaddingValues(MARGIN),
            onError = { onBroken() },
            onPermissionResult = onAnswer,
        )
    }
}

private val MARGIN = 4.dp

private fun Context.mayLocate(exactly: Boolean) =
    checkSelfPermission(if (exactly) ACCESS_FINE_LOCATION else ACCESS_COARSE_LOCATION) == PERMISSION_GRANTED

@SuppressLint("MissingPermission") // Checked on the first line, which lint does not see through.
internal suspend fun Context.locate(exactly: Boolean): Located {
    if (!mayLocate(exactly)) return Located.NotAllowed
    val manager = getSystemService(LocationManager::class.java)
    // Best first. Not every phone has the first, and one without Google's services may have only the second.
    val provider = listOf(LocationManager.FUSED_PROVIDER, LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)
        .firstOrNull { manager.isLocationEnabled && manager.hasProvider(it) && manager.isProviderEnabled(it) }
        ?: return Located.SwitchedOff
    val quality = if (exactly) LocationRequest.QUALITY_HIGH_ACCURACY else LocationRequest.QUALITY_BALANCED_POWER_ACCURACY
    val request = LocationRequest.Builder(0).setQuality(quality).setDurationMillis(30_000).build()
    val found: Location? = suspendCancellableCoroutine { waiting ->
        val stop = CancellationSignal()
        waiting.invokeOnCancellation { stop.cancel() }
        manager.getCurrentLocation(provider, request, stop, mainExecutor) { waiting.resume(it) }
    }
    return found?.let { Located.At(Pin(it.latitude, it.longitude), it.accuracy) } ?: Located.NotFound
}
