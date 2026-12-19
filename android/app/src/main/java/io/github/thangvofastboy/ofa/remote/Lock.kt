package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import android.view.WindowManager
import android.os.Build
import android.app.Activity
import android.os.SystemClock
import android.content.Context
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_WEAK
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.activity.compose.LocalActivity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.withResumed

/**
 * Whether this phone can answer the lock's prompt: a fingerprint, a face, or
 * a screen lock. Without one, a lock would keep the user out for good.
 */
fun canUnlock(context: Context): Boolean =
    BiometricManager.from(context).canAuthenticate(BIOMETRIC_WEAK or DEVICE_CREDENTIAL) == BiometricManager.BIOMETRIC_SUCCESS

private fun canShowPrompt(activity: FragmentActivity): Boolean =
    !activity.isFinishing && !activity.isDestroyed && !activity.supportFragmentManager.isStateSaved

/**
 * Runs `then` once the phone's own unlock answers, when the app lock is on; at once when it is
 * off, or when the phone has nothing to answer with, as [Locked] lets the user in then too.
 */
fun confirmWithLock(activity: FragmentActivity, title: String, then: () -> Unit) {
    if (!Prefs.lock(activity) || !canUnlock(activity)) return then()
    if (!canShowPrompt(activity)) return
    val callback = object : BiometricPrompt.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = then()
    }
    val info = BiometricPrompt.PromptInfo.Builder()
        .setTitle(title)
        .setAllowedAuthenticators(BIOMETRIC_WEAK or DEVICE_CREDENTIAL)
        .build()
    runCatching { BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback).authenticate(info) }
}

/** How long the app may sit in the background before it asks again. */
private const val GRACE_MS = 30_000L

/**
 * Covers `content` with a lock while the setting is on: at launch, and when
 * the app comes back after [GRACE_MS] away. Unlocks with a fingerprint or face,
 * or the phone's own PIN, through the system prompt.
 */
@Composable
fun Locked(content: @Composable () -> Unit) {
    // The prompt needs a FragmentActivity, which MainActivity is.
    val activity = LocalActivity.current as? FragmentActivity ?: return content()
    // A phone that lost its screen lock since the setting went on is not locked out.
    var locked by remember { mutableStateOf(Prefs.lock(activity) && canUnlock(activity)) }
    var away by remember { mutableLongStateOf(0L) }
    // When the last unlock happened: time away counts from it or from the
    // last leaving, whichever is later.
    var unlockedAt by remember { mutableLongStateOf(0L) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(Unit) { keepOutOfRecents(activity, Prefs.lock(activity)) }
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_STOP -> away = SystemClock.elapsedRealtime()
                Lifecycle.Event.ON_START ->
                    if (Prefs.lock(activity) && away > 0 && SystemClock.elapsedRealtime() - maxOf(away, unlockedAt) > GRACE_MS && canUnlock(activity)) locked = true
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    // The screens stay composed under the cover, so unlocking returns to the
    // same computer, tab and half-typed line rather than starting over.
    // While locked, the screens leave the accessibility tree, so a screen
    // reader cannot read or press what the cover hides.
    Box(Modifier.fillMaxSize().then(if (locked) Modifier.clearAndSetSemantics {} else Modifier)) {
        CompositionLocalProvider(LocalAppLocked provides locked) { content() }
    }
    if (locked) {
        Cover(activity) {
            locked = false
            // The PIN screen is an activity of its own on older phones, so the
            // app counted as away while it showed; counting from the unlock
            // keeps the return from it asking a second time, while a return
            // long after the unlock still locks, even one that left before
            // the app was shown again and so recorded no leaving.
            unlockedAt = SystemClock.elapsedRealtime()
        }
    }
}

/**
 * What the lock shows. It is a window of its own, opened after any dialog,
 * menu or sheet the screens had open, so it sits above all of them and takes
 * every touch, key and Back; a cover drawn in the activity's window would
 * leave those usable on top of it.
 */
@Composable
private fun Cover(activity: FragmentActivity, unlocked: () -> Unit) {
    val focus = LocalFocusManager.current
    // A field under the cover keeps no focus to come back to typing into.
    LaunchedEffect(Unit) { focus.clearFocus(force = true) }

    val lifecycle = LocalLifecycleOwner.current.lifecycle

    fun prompt() {
        if (!canShowPrompt(activity)) return
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = unlocked()

            // The phone lost every way to answer (its screen lock or
            // fingerprints were removed while locked): the prompt would fail
            // on every try, so the lock lets the user in rather than out for good.
            // Only when nothing is enrolled any more: a sensor that is busy,
            // locked out or briefly unavailable still keeps the lock shut.
            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                val gone = errorCode == BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL ||
                    errorCode == BiometricPrompt.ERROR_NO_BIOMETRICS
                val nothingEnrolled = BiometricManager.from(activity)
                    .canAuthenticate(BIOMETRIC_WEAK or DEVICE_CREDENTIAL) == BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED
                if (gone && nothingEnrolled) unlocked()
            }
        }
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle(activity.getString(R.string.lock_title))
            .setAllowedAuthenticators(BIOMETRIC_WEAK or DEVICE_CREDENTIAL)
            .build()
        runCatching { BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback).authenticate(info) }
    }
    LaunchedEffect(lifecycle) { lifecycle.withResumed { prompt() } }
    Dialog(
        onDismissRequest = { activity.moveTaskToBack(true) },
        properties = DialogProperties(
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        Column(
            Modifier
                .fillMaxSize()
                .background(MaterialTheme.colorScheme.background),
            verticalArrangement = Arrangement.spacedBy(24.dp, Alignment.CenterVertically),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            // The PNG layer: ic_launcher is an adaptive icon, which painterResource cannot draw.
            Image(painterResource(R.mipmap.ic_launcher_foreground), null, Modifier.size(96.dp))
            Button(onClick = ::prompt) { Text(stringResource(R.string.unlock)) }
        }
    }
}

/**
 * Keeps the app's screens out of the recent-apps view while the lock is on,
 * where a thumbnail would show a terminal the lock is there to hide.
 */
fun keepOutOfRecents(activity: Activity, on: Boolean) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        activity.setRecentsScreenshotEnabled(!on)
    } else if (on) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    } else {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
}
