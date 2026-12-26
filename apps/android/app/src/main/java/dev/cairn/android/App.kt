package dev.cairn.android

import android.app.Application

class App : Application() {
    lateinit var engine: Engine
    lateinit var remote: Remotes

    override fun onCreate() {
        super.onCreate()
        engine = Engine(this)
        remote = Remotes(this, engine)
        engine.notify = remote::news
        remote.start()
    }
}
