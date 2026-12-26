package app.sillylight.ui.patch

import androidx.compose.ui.test.junit4.v2.createComposeRule
import app.sillylight.Fixtures
import app.sillylight.core.api.ApiError
import app.sillylight.core.api.Place
import app.sillylight.core.api.PlaceKind
import app.sillylight.ui.Dressed
import app.sillylight.ui.PHONE
import app.sillylight.ui.SMALL_PHONE
import app.sillylight.ui.SMALL_PHONE_ON_ITS_SIDE
import app.sillylight.ui.TABLET
import app.sillylight.ui.assertUsable
import app.sillylight.ui.moments.Offer
import app.sillylight.ui.photograph
import app.sillylight.ui.stale
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.seconds
import kotlinx.datetime.LocalDate
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Royal Observatory in Greenwich, as our own server answered about it, on the screens of this tab. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class PatchPicturesTest {
    @get:Rule val compose = createComposeRule()

    private val postcode = Place("SE10 8XJ", PlaceKind.Postcode, OBSERVATORY.cell, OBSERVATORY)

    @Test fun start() = picture("patch-start-light", PatchState.Start(postcode))
    @Test @Config(qualifiers = "+night") fun `start dark`() = picture("patch-start-dark", PatchState.Start(null))
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f) fun `start small`() = picture("patch-start-small-2x", PatchState.Start(postcode))
    @Test @Config(qualifiers = SMALL_PHONE_ON_ITS_SIDE) fun `start on its side`() = picture("patch-start-side", PatchState.Start(postcode))
    @Test @Config(qualifiers = TABLET) fun `start tablet`() = picture("patch-start-tablet", PatchState.Start(postcode))

    private val preparing = PatchState.Waiting(PatchState.Step.Scan, 40.seconds, busy = false, replaces = false)

    @Test fun waiting() = picture("patch-waiting-light", preparing, after = 4_000)
    @Test @Config(qualifiers = "+night") fun `waiting dark`() = picture("patch-waiting-dark", preparing.copy(wait = null), after = 3_000)
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f) fun `waiting small`() = picture("patch-waiting-small-2x", preparing, after = 4_000)
    @Test fun making() = picture("patch-making", preparing.copy(step = PatchState.Step.Patch, wait = null, replaces = true), after = 4_500)
    @Test fun `not covered`() = picture("patch-not-covered", PatchState.NotCovered(replaces = false))
    @Test fun failed() = picture("patch-failed", PatchState.Failed(ApiError.Offline, replaces = false))

    private val placing get() = PatchState.Placing(Greenwich.around, PatchState.More.NotNeeded, withinM = 6f, replaces = false)

    @Test fun placing() = picture("patch-placing-light", placing)
    @Test @Config(qualifiers = "+night") fun `placing dark`() = picture("patch-placing-dark", placing)
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f) fun `placing small`() = picture("patch-placing-small-2x", placing)
    @Test @Config(qualifiers = SMALL_PHONE_ON_ITS_SIDE) fun `placing on its side`() = picture("patch-placing-side", placing)
    @Test @Config(qualifiers = TABLET) fun `placing tablet`() = picture("patch-placing-tablet", placing)

    @Test fun december() = picture("patch-made-december", Greenwich.made())
    @Test fun march() = picture("patch-made-light", Greenwich.march())
    @Test @Config(qualifiers = "+night") fun `march dark`() = picture("patch-made-dark", Greenwich.march())
    @Test @Config(qualifiers = SMALL_PHONE, fontScale = 2f) fun `march small`() = picture("patch-made-small-2x", Greenwich.march())
    @Test @Config(qualifiers = SMALL_PHONE_ON_ITS_SIDE) fun `march on its side`() = picture("patch-made-side", Greenwich.march())
    @Test @Config(qualifiers = TABLET) fun `march tablet`() = picture("patch-made-tablet", Greenwich.march())
    @Test @Config(qualifiers = "w411dp-h2400dp-xhdpi") fun `all of it`() = picture("patch-made-whole", Greenwich.march())
    @Test @Config(qualifiers = "w411dp-h2400dp-xhdpi") fun `just made`() =
        picture("patch-made-just-now", Greenwich.made().copy(next = Offer("New Year's Day", LocalDate(2027, 1, 1))))
    @Test @Config(qualifiers = "w411dp-h2400dp-xhdpi") fun `the invented garden`() = picture("patch-made-invented", Greenwich.invented())
    @Test @Config(qualifiers = "w411dp-h2400dp-xhdpi") fun `overhead and gaps`() = picture("patch-made-overhead", Greenwich.overhead())
    @Test fun offline() = Greenwich.made().let { picture("patch-made-offline", it.copy(day = stale(Greenwich.december, 9.hours), sun = Greenwich.sun("2026-12-25", Fixtures.NOW + 9.hours))) }

    // The oldest Android that this app runs on.
    @Test @Config(sdk = [31]) fun `start on Android 12`() = picture("patch-start-31", PatchState.Start(null))
    @Test @Config(sdk = [31]) fun `placing on Android 12`() =
        picture("patch-placing-31", PatchState.Placing(Greenwich.around, PatchState.More.Asking, withinM = null, replaces = true))
    @Test @Config(sdk = [31]) fun `march on Android 12`() = picture("patch-made-31", Greenwich.march())

    private fun picture(name: String, state: PatchState, after: Long = 7_000) {
        compose.mainClock.autoAdvance = false
        compose.setContent { Dressed { PatchScreen(state, OBSERVATORY, PatchDoors()) } }
        // The pictures are made and painted on other threads, which this clock knows nothing about.
        fun letThemPaint() = repeat(12) {
            Thread.sleep(40)
            compose.mainClock.advanceTimeByFrame()
        }
        letThemPaint()
        compose.mainClock.advanceTimeBy(after)
        letThemPaint()
        compose.photograph(name)
        compose.assertUsable()
    }
}
