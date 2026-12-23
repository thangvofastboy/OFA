package io.github.thangvofastboy.ofa.remote

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.content.res.Configuration
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.produceState
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.ui.Modifier
import androidx.fragment.app.FragmentActivity

/**
 * The floating chat: Android's own conversation bubble, as messengers use. It
 * floats over every app and opens into [ChatActivity], the last computer's
 * terminal in a small window; dragging it to the bin closes it.
 */
object ChatBubble {
    private const val CHANNEL = "chat"
    private const val SHORTCUT = "chat"
    private const val NOTIFICATION = 3

    /** Bubbles need Android 11. */
    @get:ChecksSdkIntAtLeast(api = Build.VERSION_CODES.R)
    val supported get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R

    /**
     * Posts the bubble, opened at once. False when the phone or the user does
     * not allow this app's bubbles; its bubble settings are opened then.
     */
    fun show(context: Context): Boolean {
        if (!supported) return false
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, context.getString(R.string.chat_bubble), NotificationManager.IMPORTANCE_HIGH).apply {
                setAllowBubbles(true)
            },
        )
        val icon = Icon.createWithResource(context, R.mipmap.ic_launcher)
        val me = Person.Builder().setName("OFA").setIcon(icon).setImportant(true).build()
        val open = Intent(context, ChatActivity::class.java).setAction(Intent.ACTION_VIEW)
        context.getSystemService(ShortcutManager::class.java).pushDynamicShortcut(
            ShortcutInfo.Builder(context, SHORTCUT)
                .setShortLabel(context.getString(R.string.chat_bubble))
                .setLongLived(true)
                .setIcon(icon)
                .setPerson(me)
                .setIntent(open)
                .build(),
        )
        // Mutable: the system adds the bubble's window to the intent.
        val target = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE)
        val bubble = Notification.BubbleMetadata.Builder(target, icon)
            .setDesiredHeight(640)
            .setAutoExpandBubble(true)
            .setSuppressNotification(true)
            .build()
        val notification = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(context.getString(R.string.chat_bubble))
            .setShortcutId(SHORTCUT)
            .setCategory(Notification.CATEGORY_MESSAGE)
            .setStyle(Notification.MessagingStyle(me).addMessage(context.getString(R.string.chat_bubble_hint), System.currentTimeMillis(), me))
            .setBubbleMetadata(bubble)
            .build()
        manager.notify(NOTIFICATION, notification)
        if (allowed(manager)) return true
        val settings = Intent(Settings.ACTION_APP_NOTIFICATION_BUBBLE_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(settings) }
        return false
    }

    @RequiresApi(Build.VERSION_CODES.R)
    private fun allowed(manager: NotificationManager): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            manager.bubblePreference != NotificationManager.BUBBLE_PREFERENCE_NONE
        } else {
            @Suppress("DEPRECATION")
            manager.areBubblesAllowed()
        }
}

/**
 * Opens the chat bubble, asking first for notifications on Android 13 and
 * later: a bubble is a notification, so without them none shows.
 */
@Composable
fun rememberChatBubble(): () -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) ChatBubble.show(context)
        else Toast.makeText(context, R.string.chat_bubble_notifications, Toast.LENGTH_LONG).show()
    }
    return {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            ask.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            ChatBubble.show(context)
        }
    }
}

/** What the chat bubble opens: the last computer's terminal, nothing else. */
class ChatActivity : FragmentActivity() {
    /**
     * The computer no longer knows this phone. The app itself forgets it and
     * pairs again, so the bubble hands over to it rather than closing on
     * every tap with nothing said.
     */
    private fun signedOut(reason: SignOut) {
        if (reason == SignOut.Expired) {
            Toast.makeText(this, R.string.chat_bubble_signed_out, Toast.LENGTH_LONG).show()
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
        finish()
    }

    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    // The manifest keeps uiMode changes in-process, so Follow system repaints here.
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Palette.followSystem(newConfig)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        AppExit.resume(this)
        Palette.load(applicationContext)
        Palette.followSystem(resources.configuration)
        enableEdgeToEdge(statusBarStyle = followingBars(), navigationBarStyle = followingBars())
        Prefs.load(applicationContext)
        val store = Store(applicationContext)
        setContent {
            OfaTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Locked {
                        // Keystore may stall, so the pairing is read off the main thread; empty when there is none.
                        val last by produceState<List<Server>?>(null) { value = withContext(Dispatchers.IO) { listOfNotNull(store.last()) } }
                        val server = last?.firstOrNull()
                        when {
                            last == null -> Unit
                            server == null -> Empty(androidx.compose.ui.res.stringResource(R.string.chat_bubble_unpaired))
                            else -> HomeScreen(server, back = { finish() }, signedOut = ::signedOut, startTab = TERMINAL_TAB, keepView = false, hiddenTabs = emptySet())
                        }
                    }
                }
            }
        }
    }
}
