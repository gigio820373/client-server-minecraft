package dev.cairn.android

import android.app.Application

class App : Application() {
    lateinit var engine: Engine
    lateinit var remote: Remotes
    lateinit var link: LinkHost

    override fun onCreate() {
        super.onCreate()
        engine = Engine(this)
        remote = Remotes(this, engine)
        engine.notify = remote::news
        remote.start()
        link = LinkHost(this, engine)
        engine.held = { link.enabled }
        link.start()
        if (link.enabled) engine.hold()
    }
}
