package app.sillylight.core.store

import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer

/**
 * One value that outlives the app and that screens can watch. Read from its file once, when this is made. A change that
 * has begun reaches the file even if the screen that asked for it closes, so the two never disagree.
 */
class Kept<T : Any>(
    file: File,
    serializer: KSerializer<T>,
    private val default: T,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) {
    private val file = JsonFile(file, serializer)
    private val state = MutableStateFlow(this.file.read() ?: default)
    private val oneAtATime = Mutex()

    val value: StateFlow<T> = state.asStateFlow()

    /** False when the change could not be saved and will be lost when the app closes. */
    suspend fun update(change: (T) -> T): Boolean = oneAtATime.withLock {
        val new = state.updateAndGet(change)
        withContext(NonCancellable + io) { file.write(new) }
    }

    suspend fun forget() = oneAtATime.withLock {
        state.value = default
        withContext(NonCancellable + io) { file.delete() }
    }
}
