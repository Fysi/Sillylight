package app.sillylight

import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper

/** The real app with [Fixtures] where the network would be, and a list of work in memory that only runs when told to. */
class FixtureApp : SillylightApp() {
    val fixtures by lazy { Fixtures(assets) }

    override fun onCreate() {
        super.onCreate()
        WorkManagerTestInitHelper.initializeTestWorkManager(this)
    }

    override fun makeBackend() = fixtures.backend()
}

val app: FixtureApp get() = ApplicationProvider.getApplicationContext()
