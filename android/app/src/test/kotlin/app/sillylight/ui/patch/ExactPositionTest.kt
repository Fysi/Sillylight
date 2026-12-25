package app.sillylight.ui.patch

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.content.pm.PackageManager.PERMISSION_DENIED
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.location.Location
import android.location.LocationManager
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.sillylight.app
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.assertUsable
import app.sillylight.ui.photograph
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "Use my exact position", and a good answer for each way in which that can fail. Before Android 17 the app asks by itself. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = PHONE)
class ExactPositionTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val manager = app.getSystemService(LocationManager::class.java)
    private val heard = mutableListOf<String>()

    @Before fun aPhoneWithGps() = shadowOf(manager).setProviderEnabled(LocationManager.GPS_PROVIDER, true)

    private fun ask(vararg allowed: String) {
        shadowOf(app).grantPermissions(*allowed)
        compose.setContent {
            Dressed { PatchScreen(PatchState.Start(null), null, PatchDoors(lookAround = { pin, withinM -> heard += "$pin $withinM" })) }
        }
        assertEquals("never without a tap", 0, shadowOf(manager).getLocationRequests(LocationManager.GPS_PROVIDER).size)
        compose.onNodeWithText("Use my exact position").performScrollTo().performClick()
    }

    private fun says(what: String) {
        compose.waitForIdle()
        compose.onNodeWithText(what, substring = true).performScrollTo().assertIsDisplayed()
        compose.assertUsable()
    }

    @Test fun `the position goes to the picture, with how good it is`() {
        ask(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
        says("Looking for this phone")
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

    @Suppress("DEPRECATION") // Only for apps. It is still how Android brings the answer.
    @Test fun `only a rough position is allowed, which will not do for a garden`() {
        ask(ACCESS_COARSE_LOCATION)
        val asked = shadowOf(compose.activity).lastRequestedPermission
        assertEquals(listOf(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION), asked.requestedPermissions.toList())
        compose.runOnUiThread {
            compose.activity.onRequestPermissionsResult(asked.requestCode, asked.requestedPermissions, intArrayOf(PERMISSION_GRANTED, PERMISSION_DENIED))
        }
        says("This app may not use your exact position.")
        compose.onNodeWithText("Open settings").performScrollTo().performClick()
        assertEquals(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, shadowOf(app).nextStartedActivity.action)
    }

    @Test fun `switched off for the whole phone`() {
        shadowOf(manager).setLocationEnabled(false)
        ask(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
        says("Location is switched off on this phone.")
        compose.photograph("patch-start-switched-off")
        compose.onNodeWithText("Open settings").performScrollTo().performClick()
        assertEquals(Settings.ACTION_LOCATION_SOURCE_SETTINGS, shadowOf(app).nextStartedActivity.action)
    }

    @Test fun `nothing found, as indoors`() {
        ask(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION)
        says("Looking for this phone")
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(31))
        says("The phone could not tell where it is, which is normal indoors.")
        compose.onNodeWithText("Use my exact position").assertExists()
        assertEquals(emptyList<String>(), heard)
    }
}
