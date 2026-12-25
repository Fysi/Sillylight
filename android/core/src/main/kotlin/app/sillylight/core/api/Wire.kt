@file:OptIn(ExperimentalSerializationApi::class, InternalSerializationApi::class)

package app.sillylight.core.api

import kotlin.time.Instant
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.InternalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.descriptors.SerialKind
import kotlinx.serialization.descriptors.StructureKind
import kotlinx.serialization.descriptors.buildSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.modules.SerializersModule

/*
 * How the models in this package are read. They are written by hand and `ContractTest` compares every one of them
 * with `api/openapi.json`. Values that make no sense are refused by `require` in the model itself, so a broken reply
 * is never shown and never saved over a good one.
 */

/** The one JSON setting, for replies, requests and the copies kept on the phone. */
val ApiJson: Json = Json {
    ignoreUnknownKeys = true
    namingStrategy = JsonNamingStrategy.SnakeCase
    serializersModule = SerializersModule {
        // A tag added after this version was built.
        polymorphicDefaultDeserializer(MeasuredBy::class) { MeasuredBy.Unknown.serializer() }
        polymorphicDefaultDeserializer(PatchReply::class) { PatchReply.Unknown.serializer() }
        polymorphicDefaultDeserializer(PreviewReply::class) { PreviewReply.Unknown.serializer() }
        polymorphicDefaultDeserializer(Season::class) { Season.Unknown.serializer() }
    }
}

/** Null when [text] is not what the contract promises. The reason is dropped, because it would quote the text. */
fun <T : Any> decodeOrNull(serializer: KSerializer<T>, text: String): T? =
    try {
        ApiJson.decodeFromString(serializer, text)
    } catch (_: IllegalArgumentException) { // Which includes every SerializationException.
        null
    }

/** Written on the wire as the constant's name in snake_case. A value this version does not know reads as [unknown]. */
abstract class OpenEnum<E : Enum<E>>(name: String, values: List<E>, private val unknown: E) : KSerializer<E> {
    private val byWireName = values.associateBy(::wireName)

    override val descriptor: SerialDescriptor = buildSerialDescriptor(name, SerialKind.ENUM) {
        for (value in byWireName.keys) element(value, buildSerialDescriptor("$name.$value", StructureKind.OBJECT))
    }

    override fun serialize(encoder: Encoder, value: E) = encoder.encodeString(wireName(value))

    override fun deserialize(decoder: Decoder): E = byWireName[decoder.decodeString()] ?: unknown

    private fun wireName(value: E) = value.name.replace(Regex("(?<=[a-z])[A-Z]"), "_$0").lowercase()
}

/** A list without the items this version does not know, which the contract tells clients to ignore. */
abstract class KnownOnly<T>(item: KSerializer<T>, private val isKnown: (T) -> Boolean) : KSerializer<List<T>> {
    private val everything = ListSerializer(item)

    override val descriptor: SerialDescriptor = everything.descriptor

    override fun serialize(encoder: Encoder, value: List<T>) = everything.serialize(encoder, value)

    override fun deserialize(decoder: Decoder): List<T> = everything.deserialize(decoder).filter(isKnown)
}

/** Whole seconds in UTC, the only spelling the server takes. */
object UtcSerializer : KSerializer<Instant> {
    override val descriptor: SerialDescriptor = PrimitiveSerialDescriptor("Utc", PrimitiveKind.STRING)

    override fun serialize(encoder: Encoder, value: Instant) =
        encoder.encodeString(Instant.fromEpochSeconds(value.epochSeconds).toString())

    /** Years far from ours are refused: turning them into local time throws. */
    override fun deserialize(decoder: Decoder): Instant =
        Instant.parseOrNull(decoder.decodeString())?.takeIf { it in EARLIEST..LATEST }
            ?: throw SerializationException("not a time")

    private val EARLIEST = Instant.parse("2000-01-01T00:00:00Z")
    private val LATEST = Instant.parse("2200-01-01T00:00:00Z")
}
