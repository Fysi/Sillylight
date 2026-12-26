package app.sillylight.ui.patch

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.app.Activity
import android.app.permissionui.LocationButtonClient
import android.app.permissionui.LocationButtonProvider
import android.app.permissionui.LocationButtonRequest
import android.location.Location
import android.location.LocationManager
import android.os.Binder
import android.os.IBinder
import android.os.SystemClock
import android.view.SurfaceView
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.locationbutton.compose.LocalLocationButtonProvider
import app.sillylight.app
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.assertUsable
import app.sillylight.ui.photograph
import java.util.concurrent.Executor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowSurfaceView

/** From Android 17 Android draws the button for an exact position and asks the question. Here a test answers for it. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [37], qualifiers = PHONE, shadows = [SurfaceInAWindow::class])
class LocationButtonTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val manager = app.getSystemService(LocationManager::class.java)
    private val heard = mutableListOf<String>()

    private class Android : LocationButtonProvider {
        var asked: LocationButtonRequest? = null
        lateinit var app: LocationButtonClient

        override fun openSession(activity: Activity, host: IBinder, display: Int, request: LocationButtonRequest, executor: Executor, client: LocationButtonClient) {
            asked = request
            app = client
        }
    }
    private val android = Android()
    private var container = 0

    @Before fun aPhoneWithGps() = shadowOf(manager).setProviderEnabled(LocationManager.GPS_PROVIDER, true)

    private fun open(height: Dp = 914.dp) = compose.setContent {
        Dressed {
            container = MaterialTheme.colorScheme.secondaryContainer.toArgb()
            CompositionLocalProvider(LocalLocationButtonProvider provides android) {
                Box(Modifier.height(height)) {
                    PatchScreen(PatchState.Start(null), null, PatchDoors(lookAround = { pin, withinM -> heard += "$pin $withinM" }))
                }
            }
        }
    }

    private fun answer(allowed: Boolean) {
        if (allowed) shadowOf(app).grantPermissions(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
        compose.runOnIdle { android.app.onPermissionResult(allowed) }
    }

    private fun says(what: String) {
        compose.onNodeWithText(what, substring = true).performScrollTo().assertIsDisplayed()
        compose.assertUsable()
    }

    @Test fun `one tap on it, and the position goes to the picture`() {
        open()
        compose.waitForIdle()
        assertEquals("in the colours of the app", container, android.asked!!.backgroundColor)
        assertEquals("never without a tap", 0, shadowOf(manager).getLocationRequests(LocationManager.GPS_PROVIDER).size)
        answer(allowed = true)
        says("Looking for this phone")
        assertNull("the app itself asks nothing", shadowOf(compose.activity).lastRequestedPermission)
        shadowOf(manager).simulateLocation(
            Location(LocationManager.GPS_PROVIDER).apply {
                latitude = OBSERVATORY.lat
                longitude = OBSERVATORY.lon
                accuracy = 6f
                time = System.currentTimeMillis()
                elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
            },
        )
        compose.waitForIdle()
        assertEquals(listOf("$OBSERVATORY 6.0"), heard)
    }

    @Test fun `two quick taps look once`() {
        open()
        compose.waitForIdle()
        shadowOf(app).grantPermissions(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
        compose.runOnUiThread { repeat(2) { android.app.onPermissionResult(true) } }
        compose.waitForIdle()
        assertEquals(1, shadowOf(manager).getLocationRequests(LocationManager.GPS_PROVIDER).size)
    }

    @Test fun `refused, with no settings to send anybody to`() {
        open()
        answer(allowed = false)
        says("Your phone did not give the app its exact position.")
        compose.onNodeWithText("Open settings").assertDoesNotExist()
        compose.onNodeWithText("Find it by postcode").assertExists()
    }

    @Test fun `switched off for the whole phone`() {
        shadowOf(manager).setLocationEnabled(false)
        open()
        answer(allowed = true)
        says("Location is switched off on this phone.")
        compose.onNodeWithText("Open settings").assertExists()
    }

    @Test fun `Android cannot show it`() {
        open()
        compose.runOnIdle { android.app.onSessionError(IllegalStateException()) }
        says("The phone could not show its button for your exact position.")
        compose.photograph("patch-start-no-button")
        compose.onNodeWithText("Find it by postcode").assertExists()
    }

    @Test fun `it is never drawn over the bars, and a screen reader still finds it`() {
        open(height = 400.dp)
        compose.waitForIdle()
        assertNull("it is below the edge", android.asked)
        compose.onNodeWithContentDescription("Use my exact position").assertExists()
        compose.onNodeWithText("Try it on the Royal Observatory").performScrollTo()
        compose.waitForIdle()
        assertEquals(container, android.asked!!.backgroundColor)
    }
}

/** Robolectric's windows have no token, and without one nobody asks for the button. */
@Implements(SurfaceView::class)
class SurfaceInAWindow : ShadowSurfaceView() {
    @Implementation fun getHostToken(): IBinder = Binder()
}
