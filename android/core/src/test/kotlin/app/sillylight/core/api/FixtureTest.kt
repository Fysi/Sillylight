package app.sillylight.core.api

import app.sillylight.core.FIXTURE_NOW
import app.sillylight.core.fixture
import java.io.File
import java.util.Base64
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The replies that the app is tested, photographed and developed on. All invented, apart from the four of Greenwich. */
class FixtureTest {
    /** What each file answers. */
    private val answers = mapOf(
        "answers" to "GET /v1/answers",
        "answers-patch" to "POST /v1/answers",
        "forecast" to "GET /v1/forecast",
        "garden-day" to "POST /v1/patches/sun",
        "greenwich-december" to "POST /v1/patches/sun",
        "greenwich-march" to "POST /v1/patches/sun",
        "greenwich-patch" to "POST /v1/patches",
        "greenwich-preview" to "POST /v1/patches/preview",
        "install" to "POST /v1/installs",
        "moment" to "POST /v1/moments",
        "moments" to "GET /v1/moments",
        "outlook" to "GET /v1/outlook",
        "patch" to "POST /v1/patches",
        "places" to "POST /v1/places/search",
        "preview" to "POST /v1/patches/preview",
        "receipts" to "GET /v1/receipts",
        "regions" to "GET /v1/regions",
        "sky" to "GET /v1/sky",
        "suggestions" to "GET /v1/moments/suggestions",
    )

    @Test fun `every fixture is what the contract promises`() {
        val files = File(System.getProperty("fixtures")).list()!!.map { it.removeSuffix(".json") }.toSet()
        assertEquals(answers.keys, files)
        val faults = answers.flatMap { (name, operation) ->
            val schema = OpenApi.contract.replySchemas(operation).filterKeys { it.startsWith("2") }.values.first()
            OpenApi.contract.faults(schema, ApiJson.parseToJsonElement(fixture(name)), name)
        }
        assertEquals("", faults.joinToString("\n"))
    }

    @Test fun `the check notices each kind of fault`() {
        val schema = OpenApi.contract.replySchemas("GET /v1/forecast").getValue("200")
        val good = ApiJson.parseToJsonElement(fixture("forecast")).jsonObject
        fun faults(vararg changes: Pair<String, JsonElement?>): List<String> {
            val changed = good.toMutableMap()
            for ((name, value) in changes) if (value == null) changed -= name else changed[name] = value
            return OpenApi.contract.faults(schema, JsonObject(changed), "f")
        }
        assertEquals(emptyList<String>(), faults())
        assertEquals(listOf("f.mood: is missing"), faults("mood" to null))
        assertEquals(listOf("f.region: is null"), faults("region" to JsonNull))
        assertEquals(listOf("f.extra: not in the contract"), faults("extra" to JsonPrimitive(1)))
        val tooSure = JsonObject(good.getValue("chance").jsonObject + ("pct" to JsonPrimitive(96)))
        assertEquals(listOf("f.chance.pct: 96.0 is too big"), faults("chance" to tooSure))
        assertEquals(listOf("f.issued_at: yesterday is not a date-time"), faults("issued_at" to JsonPrimitive("yesterday")))
        assertEquals(1, faults("mood" to JsonPrimitive("gloomy")).size)
        assertEquals(1, faults("missing" to JsonArray(listOf(JsonPrimitive("sprouts")))).size)
    }

    @Test fun `the app can read every fixture`() {
        val models = mapOf(
            "answers" to Answers.serializer(), "answers-patch" to Answers.serializer(), "forecast" to Forecast.serializer(),
            "garden-day" to GardenDay.serializer(), "greenwich-december" to GardenDay.serializer(),
            "greenwich-march" to GardenDay.serializer(), "greenwich-patch" to PatchReply.serializer(),
            "greenwich-preview" to PreviewReply.serializer(), "install" to NewInstall.serializer(), "moment" to Moment.serializer(),
            "moments" to Moments.serializer(), "outlook" to Outlook.serializer(), "patch" to PatchReply.serializer(),
            "places" to PlacesFound.serializer(), "preview" to PreviewReply.serializer(), "receipts" to Receipts.serializer(),
            "regions" to Regions.serializer(), "sky" to Sky.serializer(), "suggestions" to Suggestions.serializer(),
        )
        assertEquals(answers.keys, models.keys)
        for ((name, model) in models) assertNotNull(name, decodeOrNull(model, fixture(name)))
    }

    @Test fun `the invented numbers fit together`() {
        val forecast = decodeOrNull(Forecast.serializer(), fixture("forecast"))!!
        assertTrue(forecast.hours.first().at <= FIXTURE_NOW && FIXTURE_NOW < forecast.validUntil)
        val patch = (decodeOrNull(PatchReply.serializer(), fixture("patch")) as PatchReply.Ready).patch
        assertEquals(0.0 to 0.0, patch.points.first().let { it.eastM to it.northM })
        for (point in patch.points) assertEquals(720 * 2, Base64.getDecoder().decode(point.skyline).size)
        val preview = (decodeOrNull(PreviewReply.serializer(), fixture("preview")) as PreviewReply.Ready).preview
        for (grid in listOf(preview.heightsCm, preview.groundCm)) {
            assertEquals(preview.width * preview.height * 2, Base64.getDecoder().decode(grid).size)
        }
        val moment = decodeOrNull(Moment.serializer(), fixture("moment"))!!
        assertEquals(moment.versions!!.of, moment.versions.skies.size)
        assertEquals(moment.versions.dry, moment.versions.skies.count { row -> row.all { it == SkyStep.Dry } })
        val receipts = decodeOrNull(Receipts.serializer(), fixture("receipts"))!!
        val live = receipts.here.filter { !it.replayed && it.happened != null }
        assertEquals(live.size, receipts.region.single { !it.replayed }.days)
        assertEquals(live.count { it.happened == true }, receipts.region.single { !it.replayed }.bins.sumOf { it.happened })
    }
}
