package app.sillylight.ui.common

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.location.Location
import android.location.LocationManager
import android.location.LocationRequest
import android.os.CancellationSignal
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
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
