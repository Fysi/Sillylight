package app.sillylight.core.install

import app.sillylight.core.api.Moment
import app.sillylight.core.api.NewMoment
import app.sillylight.core.store.Kept
import java.io.File
import kotlin.time.Instant
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable

/**
 * What the user calls their moments, which never leaves the phone. Kept by place and time and not by the server's id,
 * so that a name still fits when the server has forgotten this phone and the moment is watched again.
 */
class MomentLabels(file: File) {
    private val kept = Kept(file, Labels.serializer(), Labels())

    val all: Flow<Map<NewMoment, String>> = kept.value.map { labels -> labels.names.associate { it.moment to it.name } }

    suspend fun name(moment: NewMoment, name: String) = kept.update { labels ->
        Labels(labels.names.filter { it.moment != moment } + Label(moment, name))
    }

    /** Drops the names of days that are over. */
    suspend fun tidy(before: Instant) = kept.update { labels -> Labels(labels.names.filter { it.moment.window.to >= before }) }

    suspend fun forget() = kept.forget()

    @Serializable
    private class Labels(val names: List<Label> = emptyList())

    @Serializable
    private class Label(val moment: NewMoment, val name: String)
}

/** What was asked for when this was made. */
val Moment.asked: NewMoment get() = NewMoment(cell, window, kind)
