@file:OptIn(ExperimentalSerializationApi::class)

package app.sillylight.core.api

import java.io.File
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.descriptors.PolymorphicKind
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.descriptors.SerialKind
import kotlinx.serialization.descriptors.StructureKind
import kotlinx.serialization.descriptors.elementNames
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** Reads `openapi.json` and says how a model or an example differs from it. Only knows the words that file uses. */
class OpenApi(text: String) {
    private val root = ApiJson.parseToJsonElement(text).jsonObject
    private val schemas = root.at("components").at("schemas")

    val schemaNames: Set<String> get() = schemas.keys

    /** Names of the schemas looked at so far. */
    val seen = mutableSetOf<String>()

    /** Like "GET /v1/forecast". */
    val operations: Set<String> = root.at("paths").flatMap { (path, methods) ->
        methods.jsonObject.keys.map { "${it.uppercase()} $path" }
    }.toSet()

    fun requestSchema(operation: String): JsonObject? =
        operation(operation)["requestBody"]?.jsonObject?.let(::schemaOf)

    /** One for each status that has a body. */
    fun replySchemas(operation: String): Map<String, JsonObject> =
        operation(operation).at("responses").mapNotNull { (status, reply) ->
            schemaOf(reply.jsonObject)?.let { status to it }
        }.toMap()

    /** What is wrong with [model] as a reader or writer of [schema]. Empty when they agree. */
    fun problems(schema: JsonObject, model: SerialDescriptor, at: String): List<String> {
        val (type, nullable) = resolve(schema)
        val wrong = { what: String -> listOf("$at: $what") }
        if (nullable != model.isNullable) return wrong("the contract says nullable=$nullable, the model ${model.isNullable}")
        val variants = type["oneOf"]?.jsonArray?.map { it.jsonObject }
        val words = type["enum"]?.jsonArray?.map { it.jsonPrimitive.content }
        return when {
            variants != null -> unionProblems(variants, model, at)
            words != null -> {
                if (model.kind != SerialKind.ENUM) return wrong("is not an enum")
                (words - model.elementNames.toSet()).map { "$at: does not know \"$it\"" } +
                    (model.elementNames.toSet() - words.toSet() - "unknown").map { "$at: \"$it\" is not in the contract" }
            }
            else -> when (val name = type.word("type")) {
                "object" -> fieldProblems(type, model, at)
                "array" ->
                    if (model.kind != StructureKind.LIST) wrong("is not a list")
                    else problems(type.at("items"), model.getElementDescriptor(0), "$at[]")
                else -> {
                    val wanted = primitiveFor(name, type.word("format"))
                    val actual = model.serialName.removeSuffix("?") to model.kind
                    if (actual == wanted) emptyList() else wrong("the contract says $wanted, the model $actual")
                }
            }
        }
    }

    /** What is wrong with [example] as an instance of [schema]. A field the contract does not have is wrong too. */
    fun faults(schema: JsonObject, example: JsonElement, at: String): List<String> {
        val (type, nullable) = resolve(schema)
        val wrong = { what: String -> listOf("$at: $what") }
        if (example is JsonNull) return if (nullable) emptyList() else wrong("is null")
        type["oneOf"]?.jsonArray?.map { it.jsonObject }?.let { variants ->
            val tag = tagOf(variants)
            val word = example.jsonObject[tag]?.jsonPrimitive?.contentOrNull
            val variant = variants.find { tagWord(it, tag) == word } ?: return wrong("$tag is $word")
            return faults(variant, example, at)
        }
        type["enum"]?.jsonArray?.let { return if (example in it) emptyList() else wrong("$example is not one of $it") }
        val number = (example as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull
        return when (type.word("type")) {
            "object" -> {
                val fields = type["properties"]?.jsonObject.orEmpty()
                val here = example as? JsonObject ?: return wrong("is not an object")
                (required(type) - here.keys).map { "$at.$it: is missing" } + here.flatMap { (name, value) ->
                    fields[name]?.let { faults(it.jsonObject, value, "$at.$name") } ?: listOf("$at.$name: not in the contract")
                }
            }
            "array" -> (example as? JsonArray ?: return wrong("is not a list"))
                .flatMapIndexed { i, item -> faults(type.at("items"), item, "$at[$i]") }
            "string" -> {
                val text = (example as? JsonPrimitive)?.takeIf { it.isString }?.content ?: return wrong("is not text")
                val pattern = PATTERNS[type.word("format")]
                if (pattern == null || pattern.matches(text)) emptyList() else wrong("$text is not a ${type.word("format")}")
            }
            "boolean" -> if ((example as? JsonPrimitive)?.booleanOrNull == null) wrong("is not true or false") else emptyList()
            "integer", "number" -> when {
                number == null -> wrong("is not a number")
                type.word("type") == "integer" && number % 1.0 != 0.0 -> wrong("$number is not whole")
                number < (type["minimum"]?.jsonPrimitive?.doubleOrNull ?: number) -> wrong("$number is too small")
                number > (type["maximum"]?.jsonPrimitive?.doubleOrNull ?: number) -> wrong("$number is too big")
                else -> emptyList()
            }
            else -> wrong("cannot check ${type.word("type")}")
        }
    }

    private fun fieldProblems(type: JsonObject, model: SerialDescriptor, at: String): List<String> {
        if (model.kind != StructureKind.CLASS && model.kind != StructureKind.OBJECT) return listOf("$at: is not an object")
        val names = (0 until model.elementsCount).associateBy {
            JsonNamingStrategy.SnakeCase.serialNameForJson(model, it, model.getElementName(it))
        }
        val fields = type["properties"]?.jsonObject.orEmpty()
        val required = required(type)
        return (names.keys - fields.keys).map { "$at.$it: not in the contract" } + fields.flatMap { (name, field) ->
            val index = names[name] ?: return@flatMap listOf("$at.$name: missing from the model")
            val here = "$at.$name"
            val mayBeAbsent = model.isElementOptional(index)
            when {
                name in required && mayBeAbsent -> listOf("$here: always there, so the model must insist on it")
                name !in required && !mayBeAbsent -> listOf("$here: may be left out, so the model needs a default")
                name in required || resolve(field.jsonObject).second ->
                    problems(field.jsonObject, model.getElementDescriptor(index), here)
                // Only requests have these: null here means "leave it out", which is why it is never written.
                else -> problems(nullable(field.jsonObject), model.getElementDescriptor(index), here)
            }
        }
    }

    private fun unionProblems(variants: List<JsonObject>, model: SerialDescriptor, at: String): List<String> {
        if (model.kind != PolymorphicKind.SEALED) return listOf("$at: is not a union")
        val tag = tagOf(variants)
        val modelTag = model.annotations.filterIsInstance<JsonClassDiscriminator>().singleOrNull()?.discriminator
        if (modelTag != tag) return listOf("$at: the contract switches on $tag, the model on $modelTag")
        val members = model.getElementDescriptor(1).let { all -> all.elementNames.zip(List(all.elementsCount, all::getElementDescriptor)).toMap() }
        val words = variants.associateBy { tagWord(it, tag) }
        return (members.keys - words.keys - UNKNOWN_TAG).map { "$at: \"$it\" is not in the contract" } + words.flatMap { (word, variant) ->
            val member = members[word] ?: return@flatMap listOf("$at: does not know \"$word\"")
            val rest = JsonObject(variant + ("properties" to JsonObject(variant.at("properties") - tag)) + ("required" to JsonArray((required(variant) - tag).map(::JsonPrimitive))))
            fieldProblems(rest, member, "$at($word)")
        }
    }

    /** The schema behind references and "or null", and whether null is allowed. */
    private fun resolve(schema: JsonObject): Pair<JsonObject, Boolean> {
        schema.word("\$ref")?.substringAfterLast('/')?.let { name ->
            seen += name
            return resolve(schemas.at(name))
        }
        val choices = schema["oneOf"]?.jsonArray?.map { it.jsonObject }
        if (choices != null && choices.any(::isNull)) return resolve(choices.single { !isNull(it) }).first to true
        val types = schema["type"] as? JsonArray ?: return schema to false
        val type = types.map { it.jsonPrimitive.content }.single { it != "null" }
        return JsonObject(schema + ("type" to JsonPrimitive(type))) to ("null" in types.map { it.jsonPrimitive.content })
    }

    private fun isNull(schema: JsonObject) = schema.word("type") == "null"
    private fun nullable(schema: JsonObject) = JsonObject(mapOf("oneOf" to JsonArray(listOf(NULL_SCHEMA, schema))))
    private fun required(type: JsonObject) = type["required"]?.jsonArray?.map { it.jsonPrimitive.content }.orEmpty().toSet()

    /** The one field that every variant has with a single allowed word. */
    private fun tagOf(variants: List<JsonObject>) = variants.map { variant ->
        variant.at("properties").filterValues { (it.jsonObject["enum"] as? JsonArray)?.size == 1 }.keys
    }.reduce(Set<String>::intersect).single()

    private fun tagWord(variant: JsonObject, tag: String) =
        variant.at("properties").at(tag)["enum"]!!.jsonArray.single().jsonPrimitive.content

    private fun operation(name: String): JsonObject {
        val (method, path) = name.split(' ')
        return root.at("paths").at(path).at(method.lowercase())
    }

    private fun schemaOf(body: JsonObject): JsonObject? =
        body["content"]?.jsonObject?.values?.single()?.jsonObject?.at("schema")

    private fun primitiveFor(type: String?, format: String?): Pair<String, SerialKind> = when (type to format) {
        "string" to null -> "kotlin.String" to PrimitiveKind.STRING
        "string" to "date-time" -> "Utc" to PrimitiveKind.STRING
        "string" to "date" -> "kotlinx.datetime.LocalDate" to PrimitiveKind.STRING
        "boolean" to null -> "kotlin.Boolean" to PrimitiveKind.BOOLEAN
        "integer" to "int32" -> "kotlin.Int" to PrimitiveKind.INT
        "integer" to "int64" -> "kotlin.Long" to PrimitiveKind.LONG
        "number" to "double" -> "kotlin.Double" to PrimitiveKind.DOUBLE
        else -> error("the contract uses $type $format, which this test does not know")
    }

    companion object {
        val contractText = File(System.getProperty("contract")).readText()
        val contract = OpenApi(contractText)

        private val NULL_SCHEMA = JsonObject(mapOf("type" to JsonPrimitive("null")))
        private val PATTERNS = mapOf(
            "date-time" to Regex("""\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ"""),
            "date" to Regex("""\d{4}-\d\d-\d\d"""),
        )

        private fun JsonObject.at(name: String) = getValue(name).jsonObject
        private fun JsonObject.word(name: String) = (get(name) as? JsonPrimitive)?.contentOrNull
    }
}
