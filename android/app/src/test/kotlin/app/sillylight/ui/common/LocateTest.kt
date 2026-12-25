package app.sillylight.ui.common

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.location.Location
import android.location.LocationManager
import android.os.Looper
import android.os.SystemClock
import app.sillylight.app
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

@RunWith(RobolectricTestRunner::class)
class LocateTest {
    private val manager = app.getSystemService(LocationManager::class.java)

    @Before fun aPhoneWithGps() {
        shadowOf(manager).setProviderEnabled(LocationManager.GPS_PROVIDER, true)
        shadowOf(app).grantPermissions(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
    }

    /** Asks, then runs [meanwhile] while the phone is still looking. Fails if there is no answer after that. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun locate(exactly: Boolean, meanwhile: () -> Unit = {}): Located {
        val asked = CoroutineScope(Dispatchers.Main).async { app.locate(exactly) }
        shadowOf(Looper.getMainLooper()).idle()
        meanwhile()
        shadowOf(Looper.getMainLooper()).idle()
        return asked.getCompleted()
    }

    /** The Royal Observatory in Greenwich. */
    private fun arrive() = shadowOf(manager).simulateLocation(
        Location(LocationManager.GPS_PROVIDER).apply {
            latitude = 51.4779
            longitude = -0.0015
            accuracy = 4f
            time = System.currentTimeMillis()
            elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
        },
    )

    @Test fun `the position that arrives, and how good it is`() {
        val found = locate(exactly = true, ::arrive) as Located.At
        assertEquals(listOf(51.4779, -0.0015, 4f), listOf(found.pin.lat, found.pin.lon, found.accuracyM))
    }

    @Test fun `a rough position will not do for a garden`() {
        shadowOf(app).denyPermissions(ACCESS_FINE_LOCATION)
        assertEquals(Located.NotAllowed, locate(exactly = true))
        assertEquals(true, locate(exactly = false, ::arrive) is Located.At)
        shadowOf(app).denyPermissions(ACCESS_COARSE_LOCATION)
        assertEquals(Located.NotAllowed, locate(exactly = false))
    }

    @Test fun `location switched off is a different problem`() {
        shadowOf(manager).setLocationEnabled(false)
        assertEquals(Located.SwitchedOff, locate(exactly = true))
    }
}
