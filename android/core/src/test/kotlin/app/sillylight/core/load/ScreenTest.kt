package app.sillylight.core.load

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.api.WarningStatus.Active
import app.sillylight.core.api.WarningStatus.Clear
import app.sillylight.core.api.WarningStatus.NotConfigured
import app.sillylight.core.api.WarningStatus.Stale
import app.sillylight.core.api.WarningStatus.Unknown
import app.sillylight.core.api.Warnings
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenTest {
    @Test fun `an old copy cannot say that there are no warnings now`() {
        fun warnings(status: WarningStatus) = Warnings(status, active = emptyList(), url = "https://example.com")
        val fresh = Screen.Fresh("", FIXTURE_NOW, FIXTURE_NOW)
        val old = Screen.Stale("", FIXTURE_NOW, FIXTURE_NOW + 1.hours, error = null)
        for (status in WarningStatus.entries) assertEquals(status, warnings(status).statusIn(fresh))
        val inOld = mapOf(Clear to Stale, Active to Stale, Stale to Stale, NotConfigured to NotConfigured, Unknown to Unknown)
        assertEquals(inOld, WarningStatus.entries.associateWith { warnings(it).statusIn(old) })
    }

    @Test fun `a copy is not old while it is being replaced on time`() {
        fun copy(age: Duration, error: ApiError?) = Screen.Stale("", FIXTURE_NOW, FIXTURE_NOW + age, error)
        assertFalse(copy(15.minutes, error = null).isOld)
        assertTrue(copy(15.minutes, ApiError.Offline).isOld)
        assertTrue(copy(3.hours, error = null).isOld)
    }
}
