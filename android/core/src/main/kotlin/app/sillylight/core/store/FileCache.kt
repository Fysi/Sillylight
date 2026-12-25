@file:UseSerializers(UtcSerializer::class)

package app.sillylight.core.store

import app.sillylight.core.api.Source
import app.sillylight.core.api.UtcSerializer
import app.sillylight.core.api.decodeOrNull
import java.io.File
import java.security.MessageDigest
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Instant
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.UseSerializers
import kotlinx.serialization.json.JsonElement

/** Something the server said, and when the phone got it. */
data class Copy<out T>(val value: T, val at: Instant)

/**
 * The last reply to each question, one file each, so the app has something to show without a signal. Blocking.
 *
 * Replies are kept as they came, not as this version understood them, so the next version can read the parts that
 * this one ignored.
 */
class FileCache(private val directory: File) {

    /** False when it could not be saved. The caller still has the reply, so that is no reason to fail. */
    fun save(key: String, reply: String, at: Instant): Boolean {
        val tree = decodeOrNull(JsonElement.serializer(), reply) ?: return false
        directory.listFiles()?.filter { it.lastModified() < (at - LONGEST_KEPT).toEpochMilliseconds() }?.forEach(File::delete)
        val file = fileFor(key)
        return JsonFile(file, Kept.serializer()).write(Kept(key, at, tree)) &&
            file.setLastModified(at.toEpochMilliseconds())
    }

    /** Null when there is no copy, when it cannot be read, or when it claims to come from the future. */
    fun <T : Any> load(key: String, serializer: KSerializer<T>, now: Instant): Copy<T>? {
        val kept = JsonFile(fileFor(key), Kept.serializer()).read() ?: return null
        // The phone's clock was wrong then or is wrong now. Its age would be a guess.
        if (kept.key != key || kept.at > now + CLOCK_SLIP) return null
        return decodeOrNull(serializer, kept.reply.toString())?.let { Copy(it, kept.at) }
    }

    /** The credits of every reply on the phone, each once. */
    fun sources(): List<Source> = directory.listFiles().orEmpty().sorted()
        .mapNotNull { JsonFile(it, Kept.serializer()).read() }
        .flatMap { decodeOrNull(Credited.serializer(), it.reply.toString())?.sources.orEmpty() }
        .distinctBy { it.id }

    fun delete(key: String) {
        fileFor(key).delete()
    }

    fun clear() {
        directory.listFiles()?.forEach(File::delete)
    }

    /** A hash, so a key of any length or spelling makes one safe file name. */
    private fun fileFor(key: String): File {
        val hash = MessageDigest.getInstance("SHA-256").digest(key.encodeToByteArray())
        return File(directory, hash.toHexString() + ".json")
    }

    @Serializable
    private class Kept(val key: String, val at: Instant, val reply: JsonElement)

    @Serializable
    private class Credited(val sources: List<Source> = emptyList())

    companion object {
        val CLOCK_SLIP = 5.minutes
        private val LONGEST_KEPT = 14.days
    }
}
