package app.sillylight.core.install

import app.sillylight.core.api.ApiClient
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewInstall
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.NewReport
import app.sillylight.core.api.ProblemCode
import app.sillylight.core.api.Reply
import app.sillylight.core.store.JsonFile
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * What the server keeps for this phone, and the random secret that proves it is ours. There is no account, and no
 * secret either until a moment or a report needs one.
 *
 * The server deletes an install that has owned nothing for a while, and then answers 401. Something new is then saved
 * under a new secret. What the user calls their moments lives in another file and is not touched.
 */
class Install(private val api: ApiClient, file: File, private val io: CoroutineDispatcher = Dispatchers.IO) {
    private val file = JsonFile(file, NewInstall.serializer())
    private val oneAtATime = Mutex()
    private var secret: NewInstall? = null

    /** A save that the server gets to after a deletion is refused, and would then make a new install. So they take turns. */
    private val savingOrForgetting = Mutex()

    suspend fun watch(moment: NewMoment): Reply<Moment> = saving { api.watch(it, moment) }

    suspend fun report(report: NewReport): Reply<Unit> = saving { api.report(it, report) }

    /** Looking never makes an install: a phone without one has no moments. */
    suspend fun moments(): Reply<Moments> = existing(NO_MOMENTS) { api.moments(it) }

    /** Gone already counts as done. */
    suspend fun stopWatching(id: String): Reply<Unit> {
        val reply = existing(DONE) { api.stopWatching(it, id) }
        return if (reply.wasRefusedWith(ProblemCode.NotFound)) DONE else reply
    }

    /** Deletes everything the server has for this phone. The secret is kept if that fails, to be able to try again. */
    suspend fun forget(): Reply<Unit> = savingOrForgetting.withLock {
        existing(DONE) { token -> api.forgetInstall(token).also { if (it is Reply.Ok) drop(token) } }
    }

    private suspend fun <T> saving(ask: suspend (String) -> Reply<T>): Reply<T> = savingOrForgetting.withLock {
        val first = when (val made = current(insteadOf = null)) {
            is Reply.Ok -> made.value.token
            is Reply.Failed -> return made
        }
        val reply = ask(first)
        if (!reply.wasRefusedWith(ProblemCode.Unauthorized)) return reply
        // Once only. If a brand new secret is refused as well, the fault is not the secret's.
        when (val made = current(insteadOf = first)) {
            is Reply.Ok -> ask(made.value.token)
            is Reply.Failed -> made
        }
    }

    private suspend fun <T> existing(nothing: Reply<T>, ask: suspend (String) -> Reply<T>): Reply<T> {
        val token = oneAtATime.withLock { saved() }?.token ?: return nothing
        val reply = ask(token)
        if (!reply.wasRefusedWith(ProblemCode.Unauthorized)) return reply
        drop(token)
        return nothing
    }

    /** The secret in use, made now if there is none or it is the refused one in [insteadOf]. */
    private suspend fun current(insteadOf: String?): Reply<NewInstall> = oneAtATime.withLock {
        saved()?.takeIf { it.token != insteadOf }?.let { return Reply.Ok(it, "") }
        api.newInstall().also { made ->
            if (made is Reply.Ok) {
                secret = made.value
                // Even if the screen that asked has closed, or what belongs to it could never be deleted.
                withContext(NonCancellable + io) { file.write(made.value) }
            }
        }
    }

    private suspend fun saved(): NewInstall? = secret ?: withContext(io) { file.read() }.also { secret = it }

    private suspend fun drop(token: String) = oneAtATime.withLock {
        if (saved()?.token != token) return@withLock
        secret = null
        withContext(NonCancellable + io) { file.delete() }
    }

    private fun Reply<*>.wasRefusedWith(code: ProblemCode) =
        ((this as? Reply.Failed)?.error as? ApiError.Refused)?.code == code

    private companion object {
        val DONE = Reply.Ok(Unit, "")

        /** Spelled as the server would, because screens keep a copy of it. */
        val NO_MOMENTS = Reply.Ok(Moments(emptyList()), """{"moments": []}""")
    }
}
