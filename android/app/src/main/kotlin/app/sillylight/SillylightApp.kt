package app.sillylight

import android.app.Application
import android.content.Context

open class SillylightApp : Application() {
    val container: AppContainer by lazy { AppContainer(this, makeBackend()) }

    protected open fun makeBackend(): Backend = backend(this)
}

val Context.container: AppContainer get() = (applicationContext as SillylightApp).container
