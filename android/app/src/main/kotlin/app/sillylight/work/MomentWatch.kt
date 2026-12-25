package app.sillylight.work

import android.content.Context
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Moment
import app.sillylight.core.api.Moments
import app.sillylight.core.api.NewMoment
import app.sillylight.core.api.Question
import app.sillylight.core.api.Reply
import app.sillylight.core.install.Install
import app.sillylight.core.install.MomentLabel
import app.sillylight.core.install.MomentLabels
import app.sillylight.core.install.asked
import app.sillylight.core.load.Loader
import app.sillylight.core.load.Screen
import app.sillylight.core.moments.Followed
import app.sillylight.core.moments.Following
import app.sillylight.core.moments.KEPT_AFTER
import app.sillylight.core.moments.SHORTEST_WAIT
import app.sillylight.core.moments.nextLook
import app.sillylight.core.moments.shouldAskAgain
import app.sillylight.core.moments.toTell
import app.sillylight.core.store.FileCache
import app.sillylight.core.store.Kept
import app.sillylight.core.store.Settings
import java.io.File
import kotlin.time.Clock
import kotlin.time.Duration.Companion.hours
import kotlin.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.datetime.TimeZoneContext

/**
 * Keeps an eye on the moments for as long as there are any, also while the app is closed, and tells their news once.
 * The rules are in `core.moments`. This connects them to the server, the clock and the notifications.
 */
class MomentWatch(
    context: Context,
    private val clock: Clock,
    private val install: Install,
    private val replies: FileCache,
    private val loader: Loader,
    private val labels: MomentLabels,
    private val settings: Kept<Settings>,
    file: File,
) {
    private val question = Question("moments", Moments.serializer()) { install.moments() }
    private val kept = Kept(file, Following.serializer(), Following())
    private val timetable = Timetable(context, clock)
    private val notifications = MomentNotifications(context, clock)
    private val oneAtATime = Mutex()

    /** Goes up when a list that is on its way has become useless: something was added, removed or deleted here. */
    private var changes = 0

    /** A copy from before this is wrong. It is still there when the list could not be asked for again. */
    @Volatile private var wrongBefore = Instant.DISTANT_PAST

    /** Makes open screens read the copy on the phone again. */
    private val reread = MutableStateFlow(0)

    val following: StateFlow<Following> = kept.value

    /**
     * The list, for a screen. [open] is the moment that has the screen to itself: they are looking at its news, so that
     * needs no notification, and their next visit starts from the wall they saw now.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    fun list(refresh: Channel<Unit>, open: String? = null): Flow<Screen<Moments>> {
        var last: Instant? = null
        var askedBecauseOf: Instant? = null
        return reread.flatMapLatest { loader.watch(question, refresh) }.onEach { screen ->
            if (screen is Screen.Shown && screen.at != last) {
                last = screen.at
                screen.value.moments.find { it.id == open }?.let { seen(it) }
                if (screen is Screen.Fresh) oneAtATime.withLock { follow(screen.value.moments) }
            }
            // Once for each copy. If no new one comes, the loader knows when to try again.
            val old = screen is Screen.Fresh && (screen.at < wrongBefore || shouldAskAgain(screen.value.moments, screen.at, screen.now))
            if (old && screen.at != askedBecauseOf) {
                askedBecauseOf = screen.at
                refresh.trySend(Unit)
            }
        }
    }

    suspend fun start(moment: NewMoment, label: MomentLabel): Reply<Moment> = install.watch(moment).also { reply ->
        if (reply is Reply.Ok) {
            labels.name(moment, label)
            labels.tidy(before = clock.now() - KEPT_AFTER)
            theListChanged()
        }
    }

    suspend fun stop(id: String): Reply<Unit> = install.stopWatching(id).also { if (it is Reply.Ok) theListChanged() }

    private suspend fun theListChanged() {
        oneAtATime.withLock {
            changes++
            wrongBefore = clock.now()
        }
        look()
        reread.update { it + 1 }
    }

    /** Asks the server for the list, tells what is new in it, and plans the next look. */
    suspend fun look() {
        val before = changes
        val reply = question.ask()
        oneAtATime.withLock {
            // Whoever changed it has looked again since, or has deleted everything.
            if (changes != before) return
            when (reply) {
                is Reply.Ok -> {
                    val saved = withContext(Dispatchers.IO) { replies.save(question.key, reply.text, clock.now()) }
                    if (saved) wrongBefore = Instant.DISTANT_PAST
                    follow(reply.value.moments)
                }
                is Reply.Failed -> {
                    val asked = (reply.error as? ApiError.Refused)?.retryAfter ?: SHORTEST_WAIT
                    timetable.lookAt(clock.now() + maxOf(asked, TRY_AGAIN_AFTER))
                }
            }
        }
    }

    /** News that came in the night. The list is the last one that the phone got. */
    suspend fun tellInTheMorning() = oneAtATime.withLock {
        val copy = withContext(Dispatchers.IO) { replies.load(question.key, question.serializer, clock.now()) }
        copy?.let { tell(it.value.moments) }
    }

    suspend fun answeredAboutNews() = oneAtATime.withLock { change { it.copy(answeredAboutNews = true) } }

    suspend fun forget() = oneAtATime.withLock {
        changes++
        timetable.clear()
        notifications.removeAll()
        kept.forget()
    }

    private suspend fun follow(moments: List<Moment>) {
        // The server never uses an id again, so what it no longer lists is gone for good.
        val gone = following.value.moments.keys - moments.map { it.id }.toSet()
        gone.forEach(notifications::remove)
        change { it.copy(moments = it.moments - gone) }
        tell(moments)
        // Last, because with nothing left to watch this stops the very work that is running it.
        timetable.lookAt(nextLook(moments, clock.now()))
    }

    private suspend fun seen(moment: Moment) = oneAtATime.withLock {
        notifications.remove(moment.id)
        change { all ->
            val before = all.moments[moment.id] ?: Followed()
            all.with(moment.id, Followed(maxOf(before.shown, moment.notices.size), moment.versions ?: before.seen))
        }
    }

    private suspend fun tell(moments: List<Moment>) {
        // What cannot be shown is not counted, so it is still there when they change their mind.
        if (!notifications.areAllowed()) return
        val news = toTell(moments, following.value, clock.now(), TimeZoneContext.System.currentTimeZone())
        val names = labels.all.first()
        for (item in news.now) {
            // If the app dies between showing one and counting it, it is still on show when the next look comes here.
            // If the whole phone dies, its notifications are gone, and showing it again is the one they get to see.
            if (!notifications.isOnShow(item)) {
                notifications.show(item, names[item.moment.asked]?.name, settings.value.value.plainWords, quietly = item != news.now.last())
            }
            change { it.with(item.moment.id, (it.moments[item.moment.id] ?: Followed()).copy(shown = item.number + 1)) }
        }
        timetable.tellAt(news.laterAt)
    }

    private fun Following.with(id: String, followed: Followed) = copy(moments = moments + (id to followed))

    private suspend fun change(change: (Following) -> Following) {
        if (change(kept.value.value) != kept.value.value) kept.update(change)
    }

    private companion object {
        val TRY_AGAIN_AFTER = 1.hours
    }
}
