package app.sillylight.ui.patch

import app.sillylight.app
import app.sillylight.container
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.StandingOn
import app.sillylight.core.load.Screen
import app.sillylight.core.patch.Spot
import app.sillylight.core.store.Garden
import app.sillylight.ui.await
import app.sillylight.ui.fixture
import java.io.File
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.runBlocking
import kotlinx.datetime.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLog

/** From a pin to a patch and away again, with everything real but the network. */
@RunWith(RobolectricTestRunner::class)
class PatchViewModelTest {
    private val whereabouts get() = app.container.whereabouts
    /** Without the ones that are being written. */
    private fun files(folder: String) = File(app.noBackupFilesDir, "private/$folder").list().orEmpty().count { it.endsWith(".json") }
    private fun keep(garden: Garden) = runBlocking { whereabouts.update { it.copy(garden = garden) } }

    private inline fun <reified T : PatchState> PatchViewModel.awaitA(what: String, crossinline wanted: (T) -> Boolean = { true }): T =
        state.await(what) { it is T && wanted(it) } as T

    private fun PatchViewModel.awaitThePicture() = awaitA<PatchState.Made>("a patch with its picture and its day") {
        it.picture is PatchState.Picture.Ready && it.day is Screen.Fresh && it.sun != null
    }

    @Test fun `a pin, a look around, and a patch that stays on the phone with its picture`() {
        val model = PatchViewModel(app.container)
        model.awaitA<PatchState.Start>("the beginning")
        model.lookAround(OBSERVATORY, withinM = 6f)
        val placing = model.awaitA<PatchState.Placing>("the picture")
        assertEquals(6f, placing.withinM)
        assertNull("nothing is worked out before the user says where", whereabouts.value.value.garden?.standingOn)

        val scan = placing.around.scan
        model.moveCross(scan.pinAt(scan.spotOf(OBSERVATORY).moved(3.0, 1.0)))
        model.settle()
        model.confirm()
        val made = model.awaitThePicture()
        assertEquals(fixture(GardenDay.serializer(), "garden-day"), (made.today as Screen.Fresh).value)
        val moved = scan.spotOf(whereabouts.value.value.garden!!.pin)
        assertEquals("the patch is where the cross was", scan.spotOf(OBSERVATORY).rightM + 3.0, moved.rightM, 0.01)
        assertEquals("nothing is asked twice", listOf("POST /v1/patches/preview", "POST /v1/patches", "POST /v1/patches/sun"), app.fixtures.asked)
        assertEquals(1, files("relief"))

        // Without a signal, next time.
        app.fixtures.brokenWith = 0
        val next = PatchViewModel(app.container).awaitThePicture()
        assertEquals(made.sun!!.lit.litPct, next.sun!!.lit.litPct)
    }

    @Test fun `the server says when to ask again, and coming back early does not ask early`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "preparing", "retry_after_secs": 45}"""
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        val waiting = model.awaitA<PatchState.Waiting>("a wait") { it.wait != null }
        assertEquals(PatchState.Step.Scan to false, waiting.step to waiting.busy)
        assertTrue("${waiting.wait}", waiting.wait!! in 40.seconds..45.seconds)
        // `await` stops watching each time, as when somebody looks at another tab.
        model.awaitA<PatchState.Waiting>("still the same wait") { it.wait != null }
        assertEquals(listOf("POST /v1/patches/preview"), app.fixtures.asked)
        assertEquals("the pin is kept for next time", OBSERVATORY, whereabouts.value.value.garden?.pin)

        app.fixtures.instead.clear()
        PatchViewModel(app.container).awaitA<PatchState.Placing>("the picture, for an app that was closed in between")
    }

    @Test fun `it asks again by itself when the time has come`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "preparing", "retry_after_secs": 0}"""
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        assertTrue("never straight away", model.awaitA<PatchState.Waiting>("a wait") { it.wait != null }.wait!! > 4.seconds)
        app.fixtures.instead.clear()
        model.awaitA<PatchState.Placing>("the picture")
        assertEquals(2, app.fixtures.asked.size)
    }

    @Test fun `a source that is busy is said to be busy`() {
        app.fixtures.instead["POST /v1/patches"] = """{"status": "source_busy", "retry_after_secs": 99999}"""
        keep(Garden(OBSERVATORY, StandingOn.Ground))
        val waiting = PatchViewModel(app.container).awaitA<PatchState.Waiting>("a wait") { it.wait != null }
        assertEquals(PatchState.Step.Patch to true, waiting.step to waiting.busy)
        assertTrue("never for hours: ${waiting.wait}", waiting.wait!! <= 600.seconds)
    }

    @Test fun `no scan here, and one beginning later there is`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "not_covered"}"""
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        model.awaitA<PatchState.NotCovered>("no scan")
        app.fixtures.instead.clear()
        model.forget()
        model.awaitA<PatchState.Start>("the beginning")
        model.lookAround(OBSERVATORY)
        model.awaitA<PatchState.Placing>("the picture")
    }

    @Test fun `a word from a newer server is not an answer, and not a crash`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "flying_right_now"}"""
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        assertTrue(model.awaitA<PatchState.Failed>("a failure").error is ApiError.Unreadable)
    }

    @Test fun `a pin without its patch is asked for again next time, or straight away`() {
        app.fixtures.brokenWith = 0
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        assertEquals(ApiError.Offline, model.awaitA<PatchState.Failed>("a failure").error)
        app.fixtures.brokenWith = null
        model.retry()
        model.awaitA<PatchState.Placing>("the picture")
    }

    @Test fun `near the edge the next piece comes, and the cross stays on its spot`() {
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        val first = model.awaitA<PatchState.Placing>("the picture").around
        val edge = first.scan.pinAt(Spot(5.0, 50.0))
        model.moveCross(edge)
        assertEquals("not while the finger is down", 1, app.fixtures.asked.size)
        model.settle()
        val second = model.awaitA<PatchState.Placing>("the next piece") { it.around !== first }
        assertNotSame(first, second.around)
        assertSame(edge, model.cross.value)
        // The invented scan is always the same one, so the spot is still at its edge. That is no reason to ask forever.
        model.awaitA<PatchState.Placing>("quiet") { it.more == PatchState.More.NotNeeded }
        assertEquals(2, app.fixtures.asked.size)
    }

    @Test fun `where the scan ends the picture stays and says so`() {
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        val scan = model.awaitA<PatchState.Placing>("the picture").around.scan
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "not_covered"}"""
        model.moveCross(scan.pinAt(Spot(5.0, 50.0)))
        model.settle()
        assertSame(scan, model.awaitA<PatchState.Placing>("the end") { it.more == PatchState.More.NotThere }.around.scan)
        model.confirm()
        model.awaitA<PatchState.Made>("a patch all the same")
    }

    @Test fun `moving the pin keeps the old patch until there is a new one`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        model.move()
        val placing = model.awaitA<PatchState.Placing>("the picture")
        assertTrue(placing.replaces)
        assertSame(Greenwich.patch, whereabouts.value.value.garden?.patch)
        model.keepOld()
        model.awaitA<PatchState.Made>("the old patch") { it.patch === Greenwich.patch }

        model.move()
        model.awaitA<PatchState.Placing>("the picture")
        app.fixtures.brokenWith = 500
        model.confirm()
        assertTrue(model.awaitA<PatchState.Failed>("a failure").replaces)
        assertSame(Greenwich.patch, whereabouts.value.value.garden?.patch)
        app.fixtures.brokenWith = null
        model.retry()
        model.awaitA<PatchState.Made>("the new patch") { it.patch !== Greenwich.patch }
    }

    @Test fun `on top of the roof is another patch at the same pin`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitA<PatchState.Made>("a patch")
        model.standOn(StandingOn.Roof)
        model.awaitA<PatchState.Made>("another patch") { it.garden.standingOn == StandingOn.Roof }
        assertSame(OBSERVATORY, whereabouts.value.value.garden?.pin)
    }

    @Test fun `another day is there before the server has answered about it`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        app.fixtures.brokenWith = 0
        val june = LocalDate.parse("2027-06-21")
        model.show(june)
        val failed = model.awaitA<PatchState.Made>("June without the server") { it.sun?.lit?.day?.date == june && it.day is Screen.Failed }
        assertTrue(failed.sun!!.lit.litMinutes > 0)
        assertTrue("today is still there", failed.today is Screen.Shown)
        val kept = files("replies")
        app.fixtures.brokenWith = null
        model.retry()
        model.awaitA<PatchState.Made>("June with it") { it.sun?.lit?.day?.date == june && it.day is Screen.Fresh }
        assertEquals("only today is kept on the phone", kept, files("replies"))
        model.show(null)
        model.awaitA<PatchState.Made>("today") { it.sun?.lit?.day?.date == LocalDate.parse("2026-12-25") }
    }

    @Test fun `a patch whose picture does not come still answers`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "flying_right_now"}"""
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        val made = model.awaitA<PatchState.Made>("a patch without its picture") { it.picture is PatchState.Picture.Missing && it.today is Screen.Fresh }
        assertTrue(made.sun != null)
        app.fixtures.instead.clear()
        model.retry()
        model.awaitThePicture()
    }

    @Test fun `a picture that the server says there is no scan for is a picture that did not come`() {
        app.fixtures.instead["POST /v1/patches/preview"] = """{"status": "not_covered"}"""
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        PatchViewModel(app.container).awaitA<PatchState.Made>("no picture") { it.picture is PatchState.Picture.Missing }
    }

    @Test fun `the kept picture is not used for a pin somewhere else`() {
        fun asked() = app.fixtures.asked.count { it == "POST /v1/patches/preview" }
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        model.state.await("a copy") { files("relief") == 1 }
        assertEquals(1, asked())
        // By the river, a kilometre away. The app was closed before the picture of that came.
        keep(Garden(Pin(51.4826, -0.0077), StandingOn.Ground, Greenwich.patch))
        PatchViewModel(app.container).awaitThePicture()
        assertTrue("asked again", asked() > 1)
    }

    @Test fun `a new patch takes what was said about the old one with it`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        model.state.await("a copy") { files("replies") == 1 }
        model.standOn(StandingOn.Roof)
        model.awaitA<PatchState.Made>("another patch") { it.garden.standingOn == StandingOn.Roof && it.day is Screen.Fresh }
        model.state.await("only the new one") { files("replies") == 1 }
    }

    @Test fun `deleting the patch forgets the pin, the picture and what was said about it`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        model.state.await("copies") { files("relief") == 1 && files("replies") == 1 }
        model.forget()
        model.state.await("nothing") { it is PatchState.Start && files("relief") == 0 && files("replies") == 0 }
        assertNull(whereabouts.value.value.garden)
        assertNull(model.cross.value)
    }

    @Test fun `nothing outside the private files says where the patch is`() {
        val model = PatchViewModel(app.container)
        model.lookAround(OBSERVATORY)
        model.awaitA<PatchState.Placing>("the picture")
        model.confirm()
        model.awaitThePicture()
        model.state.await("a copy") { files("relief") == 1 }
        val pin = Regex("51\\.47\\d|0\\.0015")
        val private = File(app.noBackupFilesDir, "private")
        for (file in app.dataDir.walk().filter(File::isFile)) {
            assertFalse(file.path, pin.containsMatchIn(file.path))
            if (!file.startsWith(private)) assertFalse(file.path, pin.containsMatchIn(file.readText(Charsets.ISO_8859_1)))
        }
        for (line in ShadowLog.getLogs()) assertFalse("${line.tag}: ${line.msg}", pin.containsMatchIn("${line.tag} ${line.msg}"))
        for (route in app.fixtures.asked) assertFalse(route, pin.containsMatchIn(route))
    }

    @Test fun `delete my data takes the picture too`() {
        keep(Garden(OBSERVATORY, StandingOn.Ground, Greenwich.patch))
        val model = PatchViewModel(app.container)
        model.awaitThePicture()
        model.state.await("a copy") { files("relief") == 1 }
        app.container.deleteMyData()
        model.state.await("nothing") { it is PatchState.Start && files("relief") == 0 }
    }

    @Test fun `the place that was chosen elsewhere is where to start`() {
        val place = Place("SE10 8XJ", PlaceKind.Postcode, OBSERVATORY.cell, OBSERVATORY)
        runBlocking { whereabouts.update { it.copy(place = place) } }
        assertEquals(place, PatchViewModel(app.container).awaitA<PatchState.Start>("the place") { it.place != null }.place)
    }
}
