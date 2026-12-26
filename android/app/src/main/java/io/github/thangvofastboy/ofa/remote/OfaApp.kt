package io.github.thangvofastboy.ofa.remote

import android.app.Application

/**
 * Gives [Tailnet] the app's context before any entry point (activity, receiver, service, widget)
 * asks it to route, and lets [Hibernate] follow OFA coming to the front and leaving it.
 */
class OfaApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Tailnet.attach(this)
        Hibernate.register(this)
    }
}
