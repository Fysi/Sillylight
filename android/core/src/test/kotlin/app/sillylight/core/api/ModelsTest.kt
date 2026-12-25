package app.sillylight.core.api

import app.sillylight.core.fixture
import kotlin.time.Instant
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** What happens to words a newer server might send, and to replies that make no sense. */
class ModelsTest {
    private fun tree(name: String) = ApiJson.parseToJsonElement(fixture(name)).jsonObject

    private fun JsonObject.with(name: String, value: JsonElement) = JsonObject(this + (name to value))

    private fun <T : Any> read(model: KSerializer<T>, reply: JsonElement) = decodeOrNull(model, reply.toString())

    private fun forecastWithHours(change: (List<JsonObject>) -> List<JsonObject>): Forecast? {
        val forecast = tree("forecast")
        val hours = forecast.getValue("hours").jsonArray.map { it.jsonObject }
        return read(Forecast.serializer(), forecast.with("hours", JsonArray(change(hours))))
    }

    private fun forecastWithFirstHour(name: String, value: JsonElement) =
        forecastWithHours { listOf(it.first().with(name, value)) + it.drop(1) }

    private fun range(vararg values: Double) =
        JsonObject(listOf("p10", "p25", "p50", "p75", "p90").zip(values.map(::JsonPrimitive)).toMap())

    // A newer server.

    @Test fun `an unknown word reads as unknown`() {
        assertEquals(Mood.Unknown, read(Forecast.serializer(), tree("forecast").with("mood", JsonPrimitive("gleeful")))?.mood)
    }

    @Test fun `unknown words are left out of a list of what is missing`() {
        val missing = JsonArray(listOf("wind", "pollen", "uv").map(::JsonPrimitive))
        assertEquals(listOf(Input.Wind, Input.Uv), read(Forecast.serializer(), tree("forecast").with("missing", missing))?.missing)
    }

    @Test fun `an answer of an unknown kind is left out`() {
        val answers = tree("answers")
        val list = answers.getValue("answers").jsonArray.map { it.jsonObject }
        val newer = answers.with("answers", JsonArray(listOf(list[0].with("kind", JsonPrimitive("barbecue"))) + list.drop(1)))
        assertEquals(listOf(AnswerKind.Windscreen, AnswerKind.DriestHour), read(Answers.serializer(), newer)?.answers?.map { it.kind })
    }

    @Test fun `something unknown to look up for is left out`() {
        val sky = tree("sky")
        val one = sky.getValue("moments").jsonArray.single().jsonObject
        val newer = sky.with("moments", JsonArray(listOf(one.with("kind", JsonPrimitive("aurora")), one)))
        assertEquals(listOf(SkyMomentKind.Sunset), read(Sky.serializer(), newer)?.moments?.map { it.kind })
    }

    /** Dropping it would slide the rest of the row to the wrong time of day. */
    @Test fun `an unknown step stays where it is in its row`() {
        val moment = tree("moment")
        val versions = moment.getValue("versions").jsonObject
        val rows = JsonArray(listOf(JsonArray(listOf("dry", "hail", "wet").map(::JsonPrimitive))))
        val read = read(Moment.serializer(), moment.with("versions", versions.with("skies", rows)))
        assertEquals(listOf(SkyStep.Dry, SkyStep.Unknown, SkyStep.Wet), read?.versions?.skies?.single())
    }

    /** Phones count notices, so a shorter list would show one of them twice. */
    @Test fun `a notice of an unknown kind stays in the list`() {
        val notice = """[{"kind": "postponed", "at": "2026-12-25T09:00:00Z", "line": {"text": "a", "plain": "b"}}]"""
        val read = read(Moment.serializer(), tree("moment").with("notices", ApiJson.parseToJsonElement(notice)))
        assertEquals(listOf(NoticeKind.Unknown), read?.notices?.map { it.kind })
    }

    @Test fun `an unknown tag reads as unknown in every union`() {
        assertEquals(PatchReply.Unknown, decodeOrNull(PatchReply.serializer(), """{"status": "queued", "place": 4}"""))
        assertEquals(PreviewReply.Unknown, decodeOrNull(PreviewReply.serializer(), """{"status": "queued"}"""))
        assertEquals(MeasuredBy.Unknown, decodeOrNull(MeasuredBy.serializer(), """{"kind": "frog"}"""))
        assertEquals(Season.Unknown, decodeOrNull(Season.serializer(), """{"kind": "leap_years"}"""))
        assertEquals(Season.TooManyGaps, decodeOrNull(Season.serializer(), """{"kind": "unknown"}"""))
    }

    @Test fun `a new field is ignored`() {
        assertNotNull(read(Forecast.serializer(), tree("forecast").with("pollen", JsonPrimitive(3))))
    }

    // Nothing is filled in.

    @Test fun `a missing number stays missing`() {
        for (nothing in listOf<(JsonObject) -> JsonObject>({ JsonObject(mapOf("at" to it.getValue("at"))) }, { hour ->
            JsonObject(hour.mapValues { (name, value) -> if (name == "at") value else JsonNull })
        })) {
            val hour = forecastWithHours { it.map(nothing) }!!.hours.first()
            assertEquals(Hour(hour.at), hour)
            assertNull(hour.rainPct)
        }
    }

    @Test fun `a reply without something it promised is refused`() {
        for (name in listOf("hours", "oldest_at", "missing", "sources", "calibrated")) {
            assertNull(name, read(Forecast.serializer(), JsonObject(tree("forecast") - name)))
        }
    }

    // Replies that make no sense.

    @Test fun `hours that repeat or go backwards are refused`() {
        assertNull(forecastWithHours { listOf(it[0]) + it })
        assertNull(forecastWithHours { it.reversed() })
        assertNotNull(forecastWithHours { it - it[3] })
    }

    @Test fun `endless hours are refused`() {
        val start = Instant.parse("2026-12-25T00:00:00Z")
        fun hours(count: Int) = forecastWithHours { hours ->
            List(count) { hours[0].with("at", JsonPrimitive(Instant.fromEpochSeconds(start.epochSeconds + it * 3600L).toString())) }
        }
        assertNotNull(hours(240))
        assertNull(hours(5000))
    }

    @Test fun `impossible weather is refused`() {
        assertNotNull(forecastWithFirstHour("temp_c", range(-3.0, -2.0, -1.0, 0.0, 1.0)))
        assertNull("nobody measured it", forecastWithFirstHour("temp_c", range(-9999.0, -9999.0, -9999.0, -9999.0, -9999.0)))
        assertNull("kelvin", forecastWithFirstHour("temp_c", range(281.0, 282.0, 283.0, 284.0, 285.0)))
        assertNull(forecastWithFirstHour("wind_ms", range(-1.0, 0.0, 1.0, 2.0, 3.0)))
        assertNull(forecastWithFirstHour("cloud_pct", range(0.0, 10.0, 50.0, 90.0, 9000.0)))
        assertNull(forecastWithFirstHour("rain_pct", JsonPrimitive(-1)))
        val part = tree("outlook").let { outlook ->
            outlook.with("parts", JsonArray(listOf(outlook.getValue("parts").jsonArray[0].jsonObject.with("high_c", JsonPrimitive(283)))))
        }
        assertNull(read(Outlook.serializer(), part))
        val day = tree("forecast").let { forecast ->
            forecast.with("days", JsonArray(listOf(forecast.getValue("days").jsonArray[0].jsonObject.with("low_c", JsonPrimitive(-9999)))))
        }
        assertNull(read(Forecast.serializer(), day))
    }

    /** The phone keeps a patch, so one that crashes a screen would crash it every time. */
    @Test fun `a patch without a single point is refused`() {
        assertNull(read(PatchReply.serializer(), tree("patch").let { it.with("patch", it.getValue("patch").jsonObject.with("points", JsonArray(emptyList()))) }))
    }

    @Test fun `times that would crash a clock are refused`() {
        for (time in listOf("+1000000000-12-31T23:59:59Z", "0001-01-01T00:00:00Z", "noon", "")) {
            assertNull(time, read(Forecast.serializer(), tree("forecast").with("issued_at", JsonPrimitive(time))))
        }
    }

    @Test fun `a window that ends before it starts is refused`() {
        assertNull(decodeOrNull(Window.serializer(), """{"from": "2026-12-25T10:00:00Z", "to": "2026-12-25T09:00:00Z"}"""))
    }

    // Privacy.

    @Test fun `an exact position cannot be used as a rounded one`() {
        assertThrows(IllegalArgumentException::class.java) { CellPoint(51.4779, 0.0) }
        assertEquals(CellPoint(51.48, 0.0), Pin(51.4779, -0.0015).cell)
        assertEquals("""{"lat":51.48,"lon":0.0}""", ApiJson.encodeToString(CellPoint.serializer(), Pin(51.4779, -0.0015).cell))
        for (hundredths in -18000..18000) CellPoint(0.0, hundredths / 100.0)
    }

    @Test fun `private things do not print themselves`() {
        val pin = Pin(51.4779, -0.0015)
        val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready)
        val places = decodeOrNull(PlacesFound.serializer(), fixture("places"))!!
        val all = listOf(
            pin, PatchRequest(pin), PreviewRequest(pin), patch, patch.patch, patch.patch.points, PlaceSearch("gb", "SE10 8XJ"),
            NewInstall("made-up"), places, SunRequest(pin.cell, patch.patch), AnswersRequest(pin.cell, patch.patch),
        ).joinToString("\n")
        for (secret in listOf("51.4779", "0.0015", patch.patch.points.first().skyline.take(12), "SE10", "made-up")) {
            assertTrue("$secret is in\n$all", secret !in all)
        }
    }

    // A patch goes back exactly as it came.

    @Test fun `a patch keeps what this version does not understand`() {
        val patch = tree("patch").getValue("patch").jsonObject
            .with("wind_shelter", JsonPrimitive(0.4))
            .with("standing_on", JsonPrimitive("balcony"))
        val read = read(Patch.serializer(), patch)!!
        assertEquals(StandingOn.Unknown, read.standingOn)
        assertEquals(patch, ApiJson.encodeToJsonElement(Patch.serializer(), read))
        val request = ApiJson.encodeToJsonElement(SunRequest.serializer(), SunRequest(CellPoint(51.48, 0.0), read)).jsonObject
        assertEquals(patch, request["patch"])
        assertEquals("nothing is sent as null", setOf("cell", "patch"), request.keys)
    }
}
