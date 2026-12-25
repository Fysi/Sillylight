package app.sillylight.core.now

import app.sillylight.core.TestClock
import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Patch
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.Pin
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.api.httpClient
import app.sillylight.core.fixture
import app.sillylight.core.store.Garden
import app.sillylight.core.store.Whereabouts
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GardenAnswersTest {
    private val patch: Patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
    private val pin = Pin(51.4779, -0.0015)

    @Test fun `a garden counts only for the place it lies in`() {
        val home = Whereabouts(garden = Garden(pin, patch = patch))
        assertEquals(patch, home.patchAt(CellPoint(51.48, 0.0)))
        assertNull(home.patchAt(CellPoint(51.49, 0.0)))
        assertNull("still being made", Whereabouts(garden = Garden(pin)).patchAt(pin.cell))
    }

    @Test fun `the copy of the answers has a name that says nothing about the patch, and is not the one for everybody`() {
        val api = ApiClient("https://example.invalid", httpClient(), TestClock())
        assertEquals("garden answers 51.48 0.00", api.answersFor(patch, pin.cell).key)
        assertEquals("answers 51.48 0.00", api.answers(pin.cell).key)
    }
}
