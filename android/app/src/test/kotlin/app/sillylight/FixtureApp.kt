package app.sillylight

import androidx.test.core.app.ApplicationProvider

/** The real app with [Fixtures] where the network would be. */
class FixtureApp : SillylightApp() {
    val fixtures by lazy { Fixtures(assets) }

    override fun makeBackend() = fixtures.backend()
}

val app: FixtureApp get() = ApplicationProvider.getApplicationContext()
