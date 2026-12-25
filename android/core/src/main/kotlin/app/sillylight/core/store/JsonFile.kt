package app.sillylight.core.store

import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.decodeOrNull
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import kotlinx.serialization.KSerializer

/** One value in one file, replaced whole. A file that cannot be read counts as no file. Blocking. */
class JsonFile<T : Any>(private val file: File, private val serializer: KSerializer<T>) {

    fun read(): T? {
        val text = try {
            file.readText()
        } catch (_: IOException) {
            return null
        }
        return decodeOrNull(serializer, text)
    }

    /** False when it could not be saved, for example because the phone is full. The old value is then still there. */
    fun write(value: T): Boolean =
        try {
            val directory = file.absoluteFile.parentFile.toPath()
            Files.createDirectories(directory)
            // Written beside the target and then renamed, so a crash never leaves half a file.
            val partial = Files.createTempFile(directory, file.name, ".partial").toFile()
            try {
                FileOutputStream(partial).use {
                    it.write(ApiJson.encodeToString(serializer, value).encodeToByteArray())
                    it.fd.sync()
                }
                Files.move(partial.toPath(), file.toPath(), ATOMIC_MOVE, REPLACE_EXISTING)
            } finally {
                partial.delete()
            }
            true
        } catch (_: IOException) {
            false
        }

    fun delete() {
        file.delete()
    }
}
