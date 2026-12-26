package app.sillylight

import android.content.Context
import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Reply
import app.sillylight.core.install.Install
import app.sillylight.core.install.MomentLabels
import app.sillylight.core.load.Loader
import app.sillylight.core.receipts.Answered
import app.sillylight.core.store.FileCache
import app.sillylight.core.store.Kept
import app.sillylight.core.store.Settings
import app.sillylight.core.store.Whereabouts
import app.sillylight.wallpaper.redrawSkyWallpaper
import app.sillylight.widget.redrawWidgets
import app.sillylight.work.MomentWatch
import java.io.File
import kotlin.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient

/** Where answers come from, and what time it is there. Each build type has its own `backend` that makes one. */
class Backend(val url: String, val http: OkHttpClient, val clock: Clock)

/** How far "delete my data" got. The phone's part always works, so only the server's can fail. */
sealed interface Deletion {
    data object NotAsked : Deletion
    data object Running : Deletion
    data object Done : Deletion
    data class ServerFailed(val error: ApiError) : Deletion
}

/** Everything the app shares, wired by hand. */
class AppContainer(private val context: Context, backend: Backend) {
    val clock: Clock = backend.clock
    val api = ApiClient(backend.url, backend.http, backend.clock)

    /** The only file that may be backed up. The rules in res/xml name it. */
    val settings = Kept(File(context.filesDir, "settings.json"), Settings.serializer(), Settings())

    /** Android leaves this folder out of backups and transfers whatever the rules say. */
    private val private = File(context.noBackupFilesDir, "private")
    val whereabouts = Kept(File(private, "whereabouts.json"), Whereabouts.serializer(), Whereabouts())
    val labels = MomentLabels(File(private, "moment-labels.json"))
    val install = Install(api, File(private, "install.json"))
    val replies = FileCache(File(private, "replies"))

    /** The laser scan around the user's pin, as it came, for as long as there is a patch. It shows where they live. */
    val relief = FileCache(File(private, "relief"))

    val loader = Loader(replies, clock)
    val watch = MomentWatch(context, clock, install, api::forecast, replies, loader, labels, settings, File(private, "following.json"))
    val answered = Kept(File(private, "answered.json"), Answered.serializer(), Answered())

    /** Here and not in the settings, because on a slow line people leave those before the server has answered. */
    val deletion = MutableStateFlow<Deletion>(Deletion.NotAsked)

    /** For what must not stop when the screen that asked for it closes. */
    private val toTheEnd = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /**
     * Forgets everything on the phone, then asks the server to forget its part. If that fails there is a reason to show,
     * and calling this again tries the server again.
     */
    fun deleteMyData() {
        deletion.value = Deletion.Running
        toTheEnd.launch {
            whereabouts.forget()
            labels.forget()
            watch.forget()
            answered.forget()
            withContext(Dispatchers.IO) {
                replies.clear()
                relief.clear()
            }
            context.redrawWidgets()
            redrawSkyWallpaper()
            val reply = install.forget()
            // Again, for open screens and for answers that were on their way when we began.
            labels.forget()
            answered.forget()
            watch.forget()
            loader.forgetAll()
            deletion.value = when (reply) {
                is Reply.Ok -> Deletion.Done
                is Reply.Failed -> Deletion.ServerFailed(reply.error)
            }
        }
    }

    companion object {
        /** The only country so far. The server lists what it has at `/v1/regions`. */
        const val REGION = "gb"

        /** Somewhere to look before the user has chosen a place. */
        val GREENWICH = Place("Royal Observatory, Greenwich", PlaceKind.Landmark, CellPoint(51.48, 0.0))
    }
}
