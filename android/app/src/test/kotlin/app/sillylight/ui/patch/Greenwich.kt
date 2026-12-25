package app.sillylight.ui.patch

import app.sillylight.Fixtures
import app.sillylight.app
import app.sillylight.core.api.ApiJson
import app.sillylight.core.api.GardenDay
import app.sillylight.core.api.Patch
import app.sillylight.core.api.PatchReply
import app.sillylight.core.api.PreviewReply
import app.sillylight.core.api.StandingOn
import app.sillylight.core.patch.LitDay
import app.sillylight.core.patch.SunDay
import app.sillylight.core.patch.Terrain
import app.sillylight.core.patch.skylines
import app.sillylight.core.patch.unpack
import app.sillylight.core.store.Garden
import app.sillylight.core.time.LocalTimes
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh
import kotlin.time.Instant
import kotlinx.datetime.LocalDate

/** What our own server said about the Royal Observatory, and screens made of it. */
object Greenwich {
    val around: Surroundings by lazy { surroundings("greenwich-preview") }
    val patch: Patch by lazy { patch("greenwich-patch") }
    val december get() = fixture(GardenDay.serializer(), "greenwich-december")
    private val march get() = fixture(GardenDay.serializer(), "greenwich-march")

    fun made(patch: Patch = this.patch, around: Surroundings = this.around, today: GardenDay = december) = PatchState.Made(
        Garden(OBSERVATORY, StandingOn.Ground, patch), patch, PatchState.Picture.Ready(around), patch.skylines(),
        fresh(today), fresh(today), sun("2026-12-25", patch = patch),
    )

    /** Somebody looking at the first day of spring. */
    fun march() = made().copy(day = fresh(march), sun = sun("2027-03-20"))

    /** The garden that `make-fixtures.py` makes up, which has a forecast of the sky and sun all year. */
    fun invented() = made(patch("patch"), surroundings("preview"), fixture(GardenDay.serializer(), "garden-day"))

    /** Something over the pin, and holes in the scan. */
    fun overhead(): PatchState.Made {
        val text = app.fixtures.reply("greenwich-patch")
            .replace(Regex("\"coverage_pct\": ?[0-9.]+"), "\"coverage_pct\": 72.4").replace(Regex("\"covered_by_m\": ?null"), "\"covered_by_m\": 2.8")
        return made((ApiJson.decodeFromString(PatchReply.serializer(), text) as PatchReply.Ready).patch)
    }

    fun sun(date: String, now: Instant = Fixtures.NOW, patch: Patch = this.patch): PatchState.Sun {
        val times = LocalTimes("Europe/London")
        return PatchState.Sun(LitDay(SunDay(OBSERVATORY.cell, LocalDate.parse(date), times), patch.skylines()!!), times, now)
    }

    private fun patch(name: String) = (fixture(PatchReply.serializer(), name) as PatchReply.Ready).patch
    private fun surroundings(name: String) =
        (fixture(PreviewReply.serializer(), name) as PreviewReply.Ready).preview.unpack()!!.let { Surroundings(it, Terrain(it)) }
}
