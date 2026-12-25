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

    val all: Flow<Map<NewMoment, MomentLabel>> = kept.value.map { labels -> labels.names.associate { it.moment to it.label } }

    suspend fun name(moment: NewMoment, label: MomentLabel) = kept.update { labels ->
        Labels(labels.names.filter { it.moment != moment } + Named(moment, label))
    }

    /** Drops the names of days that are over. */
    suspend fun tidy(before: Instant) = kept.update { labels -> Labels(labels.names.filter { it.moment.window.to >= before }) }

    suspend fun forget() = kept.forget()

    @Serializable
    private class Labels(val names: List<Named> = emptyList())

    @Serializable
    private class Named(val moment: NewMoment, val label: MomentLabel)
}

/** [name] is null when they did not give it one. [place] is what their place was called, because the server has only a cell. */
@Serializable
class MomentLabel(val name: String?, val place: String?) {
    override fun equals(other: Any?) = other is MomentLabel && other.name == name && other.place == place
    override fun hashCode() = 31 * name.hashCode() + place.hashCode()

    /** A place can be a postcode. */
    override fun toString() = "MomentLabel(hidden)"
}

/** What was asked for when this was made. */
val Moment.asked: NewMoment get() = NewMoment(cell, window, kind)
