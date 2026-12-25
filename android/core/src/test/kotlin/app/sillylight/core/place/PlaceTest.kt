@file:OptIn(ExperimentalCoroutinesApi::class)

package app.sillylight.core.place

import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.PlacesFound
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Reply
import app.sillylight.core.store.Whereabouts
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaceTest {
    private fun town(name: String, lat: Double = 51.48) = Place(name, PlaceKind.Settlement, CellPoint(lat, 0.0))

    private val typed = MutableStateFlow("")
    private val again = MutableSharedFlow<Unit>()
    private val asked = mutableListOf<String>()
    private var answer: suspend (String) -> Reply<PlacesFound> = { Reply.Ok(PlacesFound(listOf(town(it)), emptyList()), "") }
    private var shown = Search(Finding.Nothing, busy = false)

    private fun searching(test: suspend TestScope.() -> Unit) = runTest {
        backgroundScope.launch {
            search(typed, again) {
                asked += it
                answer(it)
            }.collect { shown = it }
        }
        runCurrent()
        test()
    }

    private fun refused(code: ProblemCode, detail: String? = null) = Reply.Failed(ApiError.Refused(code, detail, null, "a1"))
    private val names get() = (shown.finding as Finding.Found).places.map { it.name }

    @Test fun `it asks after three letters and a pause, and only for the last ones`() = searching {
        for (text in listOf("G", "Gr", " Gr ")) {
            typed.value = text
            advanceTimeBy(1000)
            assertEquals(Finding.Nothing, shown.finding)
        }
        for (text in listOf("Gre", "Gree", "Green")) {
            typed.value = text
            advanceTimeBy(200)
        }
        assertEquals(emptyList<String>(), asked)
        assertTrue(shown.busy)
        advanceTimeBy(200)
        assertEquals(listOf("Green"), asked)
        assertEquals(listOf("Green"), names)
        assertFalse(shown.busy)
        typed.value = "Green "
        advanceTimeBy(1000)
        assertEquals("a space asks nothing new", 1, asked.size)
    }

    @Test fun `new letters cancel the old question, and its answer stays until there is a newer one`() = searching {
        typed.value = "Oban"
        advanceTimeBy(400)
        var cancelled = false
        answer = {
            try {
                awaitCancellation()
            } finally {
                cancelled = true
            }
        }
        typed.value = "Oba"
        advanceTimeBy(400)
        assertEquals(listOf("Oban"), names)
        assertTrue(shown.busy)
        answer = { delay(50); Reply.Ok(PlacesFound(emptyList(), emptyList()), "") }
        typed.value = "Obaz"
        advanceTimeBy(400)
        assertTrue(cancelled)
        assertEquals("no such place", emptyList<String>(), names)
        typed.value = "Ob"
        runCurrent()
        assertEquals(Finding.Nothing, shown.finding)
    }

    @Test fun `half a postcode gets advice and is no failure`() = searching {
        answer = { refused(ProblemCode.InvalidRequest, "Type the whole postcode") }
        typed.value = "SE10"
        advanceTimeBy(400)
        assertEquals(Finding.Unfinished("Type the whole postcode"), shown.finding)
    }

    @Test fun `without the postcode service it says that names still work`() = searching {
        answer = { refused(ProblemCode.TryAgain) }
        typed.value = "SE10 8XJ"
        advanceTimeBy(400)
        assertEquals(Finding.NoPostcodes, shown.finding)
    }

    @Test fun `a failure can be tried again`() = searching {
        answer = { Reply.Failed(ApiError.Offline) }
        typed.value = "Oban"
        advanceTimeBy(400)
        assertEquals(Finding.Failed(ApiError.Offline), shown.finding)
        answer = { Reply.Ok(PlacesFound(listOf(town(it)), emptyList()), "") }
        again.emit(Unit)
        advanceTimeBy(400)
        assertEquals(listOf("Oban"), names)
    }

    @Test fun `the last places are kept, each once, newest first`() {
        val all = ('A'..'H').map { town("$it") } + town("C") + town("C", lat = 52.0)
        val whereabouts = all.fold(Whereabouts()) { w, place -> w.lookingAt(place) }
        assertEquals(listOf("C", "C", "H", "G", "F", "E"), whereabouts.recent.map { it.name })
        assertEquals(52.0, whereabouts.place!!.cell.lat, 0.0)
        assertEquals(listOf("C", "H", "G", "F", "E"), whereabouts.forgetting(town("C")).recent.map { it.name })
        assertEquals("the place on show stays", "C", whereabouts.forgetting(whereabouts.recent[0]).place?.name)
    }

    @Test fun `where the phone was is one place, and rounded`() {
        val home = wherePhoneWas(Pin(51.4779, -0.0015), "Your last location")
        assertEquals(CellPoint(51.48, 0.0), home.cell)
        assertEquals(null, home.centre)
        val moved = Whereabouts().lookingAt(home).lookingAt(town("Oban")).lookingAt(wherePhoneWas(Pin(56.41, -5.47), "Your last location"))
        assertEquals(listOf("Your last location", "Oban"), moved.recent.map { it.name })
    }
}
