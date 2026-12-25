package app.sillylight

import android.content.Context
import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.CellPoint
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.core.api.Reply
import app.sillylight.core.install.Install
import app.sillylight.core.install.MomentLabels
import app.sillylight.core.load.Loader
import app.sillylight.core.store.FileCache
import app.sillylight.core.store.Kept
import app.sillylight.core.store.Settings
import app.sillylight.core.store.Whereabouts
import java.io.File
import kotlin.time.Clock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient

/** Where answers come from, and what time it is there. Each build type has its own `backend` that makes one. */
class Backend(val url: String, val http: OkHttpClient, val clock: Clock)

/** Everything the app shares, wired by hand. */
class AppContainer(context: Context, backend: Backend) {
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

    val loader = Loader(replies, clock)

    /**
     * Forgets everything on the phone, then asks the server to forget its part. If that fails there is a reason to show,
     * and calling this again tries the server again.
     */
    suspend fun deleteMyData(): Reply<Unit> {
        whereabouts.forget()
        labels.forget()
        withContext(Dispatchers.IO) { replies.clear() }
        val reply = install.forget()
        // Again, for an answer that was on its way when we began.
        withContext(Dispatchers.IO) { replies.clear() }
        return reply
    }

    companion object {
        /** Somewhere to look before the user has chosen a place. */
        val GREENWICH = Place("Royal Observatory, Greenwich", PlaceKind.Landmark, CellPoint(51.48, 0.0))
    }
}
