package app.sillylight.core.api

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Every model against every schema in `api/openapi.json`. */
class ContractTest {
    private class Models(val request: KSerializer<*>?, val reply: KSerializer<*>?, val failure: KSerializer<*> = Problem.serializer())

    private val endpoints = mapOf(
        "GET /healthz" to Models(null, Health.serializer(), failure = Health.serializer()),
        "GET /v1/answers" to Models(null, Answers.serializer()),
        "POST /v1/answers" to Models(AnswersRequest.serializer(), Answers.serializer()),
        "GET /v1/forecast" to Models(null, Forecast.serializer()),
        "POST /v1/installs" to Models(null, NewInstall.serializer()),
        "DELETE /v1/installs/me" to Models(null, null),
        "GET /v1/moments" to Models(null, Moments.serializer()),
        "POST /v1/moments" to Models(NewMoment.serializer(), Moment.serializer()),
        "GET /v1/moments/suggestions" to Models(null, Suggestions.serializer()),
        "GET /v1/moments/{id}" to Models(null, Moment.serializer()),
        "DELETE /v1/moments/{id}" to Models(null, null),
        "GET /v1/outlook" to Models(null, Outlook.serializer()),
        "POST /v1/patches" to Models(PatchRequest.serializer(), PatchReply.serializer()),
        "POST /v1/patches/preview" to Models(PreviewRequest.serializer(), PreviewReply.serializer()),
        "POST /v1/patches/sun" to Models(SunRequest.serializer(), GardenDay.serializer()),
        "POST /v1/places/search" to Models(PlaceSearch.serializer(), PlacesFound.serializer()),
        "GET /v1/receipts" to Models(null, Receipts.serializer()),
        "GET /v1/regions" to Models(null, Regions.serializer()),
        "POST /v1/reports" to Models(NewReport.serializer(), null),
        "GET /v1/sky" to Models(null, Sky.serializer()),
    )

    @Test fun `every endpoint has a model`() = assertEquals(OpenApi.contract.operations, endpoints.keys)

    @Test fun `every model matches its schema`() {
        assertEquals("", problemsWith(OpenApi.contract).joinToString("\n"))
        assertEquals("schemas nobody reads", emptySet<String>(), OpenApi.contract.schemaNames - OpenApi.contract.seen)
    }

    @Test fun `a change to the contract is noticed`() {
        fun changed(from: String, to: String): String {
            check(from in OpenApi.contractText) { "$from is not in the contract" }
            return problemsWith(OpenApi(OpenApi.contractText.replace(from, to))).joinToString("\n")
        }
        assertTrue("does not know \"stays_warm\"" in changed("\"stays_dry\"", "\"stays_warm\""))
        assertTrue("dry_percent: missing from the model" in changed("\"dry_pct\"", "\"dry_percent\""))
        assertTrue("does not know \"half_ready\"" in changed("\"not_covered\"\n", "\"half_ready\"\n"))
        assertTrue("(kotlin.Long, LONG)" in changed("\"int32\"", "\"int64\""))
    }

    private fun problemsWith(contract: OpenApi): List<String> = endpoints.flatMap { (operation, models) ->
        val request = compare(contract, contract.requestSchema(operation), models.request?.descriptor, "$operation request")
        request + contract.replySchemas(operation).flatMap { (status, schema) ->
            val model = if (status.startsWith("2")) models.reply else models.failure
            compare(contract, schema, model?.descriptor, "$operation $status")
        }
    }

    private fun compare(contract: OpenApi, schema: JsonObject?, model: SerialDescriptor?, at: String): List<String> = when {
        schema == null && model == null -> emptyList()
        schema == null || model == null -> listOf("$at: only one side has a body")
        else -> contract.problems(schema, model, at)
    }

    // The comparison itself, against a tiny contract with one mistake at a time.

    @Serializable private data class Right(val name: String, val high: Int? = null, val mood: Mood)
    @Serializable private data class FieldMissing(val name: String, val mood: Mood)
    @Serializable private data class ExtraField(val name: String, val high: Int? = null, val mood: Mood, val hgih: Int? = null)
    @Serializable private data class WrongType(val name: String, val high: Double? = null, val mood: Mood)
    @Serializable private data class NotNullable(val name: String, val high: Int = 0, val mood: Mood)
    @Serializable private data class HidesAbsence(val name: String = "", val high: Int? = null, val mood: Mood)
    @Serializable private data class WrongEnum(val name: String, val high: Int? = null, val mood: LicenceClass)

    private val tiny = """{"paths": {}, "components": {"schemas": {
        "Mood": {"type": "string", "enum": ["witty", "plain", "hazard"]},
        "Tiny": {"type": "object", "required": ["name", "mood"], "properties": {
          "name": {"type": "string"},
          "high": {"type": ["integer", "null"], "format": "int32"},
          "mood": {"${'$'}ref": "#/components/schemas/Mood"}}}}}}"""

    private fun problemsWith(model: KSerializer<*>, contract: String = tiny): List<String> {
        val schema = JsonObject(mapOf("\$ref" to JsonPrimitive("#/components/schemas/Tiny")))
        return OpenApi(contract).problems(schema, model.descriptor, "tiny")
    }

    @Test fun `the comparison notices each kind of mistake`() {
        assertEquals(emptyList<String>(), problemsWith(Right.serializer()))
        assertEquals("tiny.high: missing from the model", problemsWith(FieldMissing.serializer()).single())
        assertEquals("tiny.hgih: not in the contract", problemsWith(ExtraField.serializer()).single())
        assertTrue(problemsWith(WrongType.serializer()).single().startsWith("tiny.high: the contract says"))
        assertEquals("tiny.high: the contract says nullable=true, the model false", problemsWith(NotNullable.serializer()).single())
        assertEquals("tiny.name: always there, so the model must insist on it", problemsWith(HidesAbsence.serializer()).single())
        assertTrue("tiny.mood: does not know \"witty\"" in problemsWith(WrongEnum.serializer()))
        assertEquals("tiny.mood: does not know \"gloomy\"", problemsWith(Right.serializer(), tiny.replace("\"plain\"", "\"plain\", \"gloomy\"")).single())
        assertEquals("tiny.mood: \"plain\" is not in the contract", problemsWith(Right.serializer(), tiny.replace(" \"plain\",", "")).single())
    }

    @Test fun `the comparison notices a changed union`() {
        val season = """{"oneOf": [
            {"type": "object", "required": ["kind"], "properties": {"kind": {"type": "string", "enum": ["never"]}}},
            {"type": "object", "required": ["kind", "since"], "properties": {
              "kind": {"type": "string", "enum": ["all_year"]}, "since": {"type": "string", "format": "date"}}},
            {"type": "object", "required": ["kind"], "properties": {"kind": {"type": "string", "enum": ["half_year"]}}}]}"""
        val schema = ApiJson.parseToJsonElement(season).jsonObject
        val problems = OpenApi(tiny).problems(schema, Season.serializer().descriptor, "season")
        assertTrue("season(all_year).since: missing from the model" in problems)
        assertTrue("season: does not know \"half_year\"" in problems)
        assertTrue("season: \"returns\" is not in the contract" in problems)
        val renamed = JsonObject(mapOf("oneOf" to JsonArray(listOf(ApiJson.parseToJsonElement(
            """{"type": "object", "required": ["sort"], "properties": {"sort": {"type": "string", "enum": ["never"]}}}""",
        )))))
        assertEquals("season: the contract switches on sort, the model on kind", OpenApi(tiny).problems(renamed, Season.serializer().descriptor, "season").single())
    }
}
