package io.github.thangvofastboy.ofa.remote

import android.app.Application

/** Gives [Tailnet] the app's context before any entry point (activity, receiver, service, widget) asks it to route. */
class OfaApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Tailnet.attach(this)
    }
}
