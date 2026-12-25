package app.sillylight.ui.now

import androidx.compose.runtime.Composable
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import app.sillylight.AppContainer
import app.sillylight.core.api.Answers
import app.sillylight.core.api.Forecast
import app.sillylight.core.api.Mood
import app.sillylight.core.api.Outlook
import app.sillylight.core.api.Sky
import app.sillylight.core.api.WarningStatus
import app.sillylight.core.load.Screen
import app.sillylight.core.sky.SkyState
import app.sillylight.ui.Dressed
import app.sillylight.ui.FIXTURE_SKY
import app.sillylight.ui.fixture
import app.sillylight.ui.fresh

val forecast get() = fixture(Forecast.serializer(), "forecast")
val outlook get() = fixture(Outlook.serializer(), "outlook")
val answers get() = fixture(Answers.serializer(), "answers")
val sky get() = fixture(Sky.serializer(), "sky")

/** An ordinary morning with every reply there. */
val everything get() = NowState(AppContainer.GREENWICH, chosen = true, fresh(forecast), fresh(outlook), fresh(answers))

/** A day on which the way to the official warnings goes above everything. */
val severe get() = forecast.copy(
    mood = Mood.Hazard, officialFirst = true,
    warnings = forecast.warnings.copy(status = WarningStatus.Active, active = listOf("Red warning of wind")),
)

/** Writes down which doors were used. */
class Knocks {
    val heard = mutableListOf<String>()
    val doors = NowDoors(
        refresh = { heard += "refresh" },
        settings = { heard += "settings" },
        place = { heard += "place" },
        lookAt = { heard += "look at ${it.name}" },
        receipts = { heard += "receipts" },
        garden = { heard += "garden" },
        welcomed = { heard += "welcomed" },
    )
}

@Composable
fun Now(state: NowState, lookUp: Screen<Sky> = fresh(sky), drawn: SkyState = FIXTURE_SKY, knocks: Knocks = Knocks(), wallpaperColours: Boolean = true) =
    Dressed { NowScreen(state, lookUp, drawn, wallpaperColours, knocks.doors) }

/** The one thing on the screen that TalkBack can turn up and down. */
val isRibbon = SemanticsMatcher.keyIsDefined(SemanticsActions.SetProgress)
