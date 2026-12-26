package app.sillylight.core.store

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Patch
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.Pin
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Regions
import app.sillylight.core.api.decodeOrNull
import app.sillylight.core.fixture
import java.io.File
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonElement
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class StoreTest {
    @get:Rule val folder = TemporaryFolder()
    private val directory get() = File(folder.root, "replies")
    private val cache get() = FileCache(directory)
    private val now = FIXTURE_NOW
    private val key = "forecast 51.48 0.00"

    private fun load(key: String = this.key) = cache.load(key, Forecast.serializer(), now)

    // Copies of replies.

    @Test fun `a copy comes back with the time it was made`() {
        assertTrue(cache.save(key, fixture("forecast"), now - 3.hours))
        val copy = load()!!
        assertEquals(now - 3.hours, copy.at)
        assertEquals(decodeOrNull(Forecast.serializer(), fixture("forecast")), copy.value)
    }

    /** The reply says which cell it is for, but it may spell that differently from the question. */
    @Test fun `a copy is kept under what was asked for`() {
        cache.save(key, fixture("forecast").replace("\"lat\": 51.48", "\"lat\": 51.49"), now)
        assertNotNull(load())
        assertNull(load("forecast 51.49 0.00"))
    }

    @Test fun `the next version can read parts that this one ignored`() {
        cache.save(key, fixture("forecast").replaceFirst("{", "{\"pollen\": [1, 2],"), now)
        val kept = directory.listFiles()!!.single().readText()
        assertTrue("\"pollen\":[1,2]" in kept)
        assertNotNull(load())
    }

    @Test fun `a broken copy is no copy`() {
        cache.save(key, fixture("forecast"), now)
        val file = directory.listFiles()!!.single()
        val whole = file.readText()
        for (broken in listOf("", "{", whole.dropLast(1), whole.replace("\"hours\"", "\"minutes\""), whole.replace(key, "other"), "\u0000")) {
            file.writeText(broken)
            assertNull(load())
        }
        file.delete()
        file.mkdir()
        assertNull("a folder", load())
        assertNull(load("nothing was ever saved under this"))
    }

    @Test fun `a copy from the future is no copy`() {
        cache.save(key, fixture("forecast"), now + 1.hours)
        assertNull(load())
        cache.save(key, fixture("forecast"), now + 1.minutes)
        assertNotNull("clocks are never quite right", load())
    }

    @Test fun `a full or broken disk is reported and not thrown`() {
        File(folder.root, "replies").writeText("in the way")
        assertFalse(cache.save(key, fixture("forecast"), now))
        assertFalse("not a reply", cache.save(key, "", now))
        assertNull(load())
        assertEquals(emptyList<Any>(), cache.sources())
    }

    @Test fun `old copies are thrown out and nothing half written stays`() {
        cache.save("old", fixture("regions"), now - 15.days)
        cache.save("recent", fixture("regions"), now - 13.days)
        cache.save(key, fixture("forecast"), now)
        assertNull(cache.load("old", Regions.serializer(), now))
        assertNotNull(cache.load("recent", Regions.serializer(), now))
        assertEquals(2, directory.list()!!.size)
        cache.clear()
        assertEquals(0, directory.list()!!.size)
    }

    @Test fun `every credit in the copies is listed once`() {
        for (name in listOf("forecast", "sky", "regions", "outlook")) cache.save(name, fixture(name), now)
        assertEquals(setOf("example-forecast", "example-radar", "example-models"), cache.sources().map { it.id }.toSet())
        assertEquals(3, cache.sources().size)
    }

    @Test fun `saving and reading at once never gives half a file`() = runBlocking<Unit> {
        val small = fixture("forecast").replace("\"hours\": [", "\"hours\": [], \"later\": [")
        cache.save(key, small, now)
        val read = List(200) { n ->
            async(Dispatchers.IO) {
                if (n % 2 == 0) cache.save(key, if (n % 4 == 0) small else fixture("forecast"), now) else load() != null
            }
        }.awaitAll()
        assertTrue(read.all { it })
        assertEquals(1, directory.list()!!.size)
    }

    // Values that outlive the app.

    private val settings get() = Kept(File(folder.root, "settings.json"), Settings.serializer(), Settings())

    @Test fun `a changed setting is there next time`() = runBlocking<Unit> {
        assertEquals(Settings(), settings.value.value)
        assertTrue(settings.update { it.copy(plainWords = true) })
        assertEquals(Settings(plainWords = true), settings.value.value)
        settings.forget()
        assertEquals(Settings(), settings.value.value)
    }

    @Test fun `a setting from another version is read as far as it goes`() {
        File(folder.root, "settings.json").writeText("""{"plain_words": true, "sound": "ukulele"}""")
        assertEquals(Settings(plainWords = true), settings.value.value)
        File(folder.root, "settings.json").writeText("nonsense")
        assertEquals(Settings(), settings.value.value)
    }

    @Test fun `changes made at once all count`() = runBlocking<Unit> {
        val file = File(folder.root, "whereabouts.json")
        val kept = Kept(file, Whereabouts.serializer(), Whereabouts())
        val pin = Pin(51.4779, -0.0015)
        listOf(
            async(Dispatchers.IO) { kept.update { it.copy(place = Place("Greenwich", PlaceKind.Landmark, pin.cell)) } },
            async(Dispatchers.IO) { kept.update { it.copy(garden = Garden(pin)) } },
        ).awaitAll()
        val next = Kept(file, Whereabouts.serializer(), Whereabouts()).value.value
        assertEquals("Greenwich", next.place?.name)
        assertEquals(pin, next.garden?.pin)
    }

    /** Closing a screen stops what it was doing. The file would then bring back a pin that is gone from the screen. */
    @Test fun `a change that has begun is finished even when the screen that asked is gone`() = runTest {
        val file = File(folder.root, "whereabouts.json")
        val garden = Whereabouts(garden = Garden(Pin(51.4779, -0.0015)))
        val kept = Kept(file, Whereabouts.serializer(), Whereabouts(), StandardTestDispatcher(testScheduler))
        fun next() = Kept(file, Whereabouts.serializer(), Whereabouts()).value.value
        suspend fun closeDuring(change: suspend () -> Unit) {
            launch(start = CoroutineStart.UNDISPATCHED) { change() }.cancelAndJoin()
        }
        closeDuring { kept.update { garden } }
        assertEquals(kept.value.value.garden?.pin, next().garden?.pin)
        closeDuring { kept.forget() }
        assertEquals(kept.value.value.garden?.pin, next().garden?.pin)
    }

    @Test fun `a patch comes back from the file exactly as the server sent it`() = runBlocking<Unit> {
        val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
        val file = File(folder.root, "whereabouts.json")
        Kept(file, Whereabouts.serializer(), Whereabouts()).update {
            it.copy(garden = Garden(Pin(51.4779, -0.0015), patch = patch), recent = listOf(Place("Greenwich", PlaceKind.Settlement, CellPoint(51.48, 0.0))))
        }
        val next = Kept(file, Whereabouts.serializer(), Whereabouts()).value.value
        assertEquals(patch, next.garden?.patch)
        val sent: JsonElement = ApiJson.encodeToJsonElement(Patch.serializer(), next.garden!!.patch!!)
        assertTrue(sent in ApiJson.parseToJsonElement(fixture("patch")).let { it as Map<*, *> }.values)
        assertEquals("Whereabouts(place=null, garden=Garden(hidden), recent=[Place(hidden)], welcomed=false)", next.toString())
    }

    @Test fun `colours come from the wallpaper, unless somebody has chosen the sky's`() {
        val file = File(folder.root, "settings.json")
        assertTrue(Settings().wallpaperColours)
        file.writeText("""{"plain_words":true}""")
        assertEquals("from before there was a choice", Settings(plainWords = true, wallpaperColours = true), JsonFile(file, Settings.serializer()).read())
        JsonFile(file, Settings.serializer()).write(Settings(wallpaperColours = false))
        assertTrue("written down, although it is false", "false" in file.readText())
        assertFalse(JsonFile(file, Settings.serializer()).read()!!.wallpaperColours)
    }

    @Test fun `a file is replaced whole`() {
        val file = JsonFile(File(folder.root, "deep/er/settings.json"), Settings.serializer())
        assertTrue(file.write(Settings(plainWords = true)))
        assertTrue(file.write(Settings(wallpaperColours = false)))
        assertEquals(Settings(wallpaperColours = false), file.read())
        assertArrayEquals(arrayOf("settings.json"), File(folder.root, "deep/er").list())
    }
}
