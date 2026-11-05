package io.github.thangvofastboy.ofa.remote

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

/**
 * Whether this phone can answer the lock's prompt: a fingerprint, a face, or
 * a screen lock. Without one, a lock would keep the user out for good.
 */
fun canUnlock(context: Context): Boolean =
    BiometricManager.from(context).canAuthenticate(BIOMETRIC_WEAK or DEVICE_CREDENTIAL) == BiometricManager.BIOMETRIC_SUCCESS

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
    val activity = LocalActivity.current as FragmentActivity
    // A phone that lost its screen lock since the setting went on is not locked out.
    var locked by remember { mutableStateOf(Prefs.lock(activity) && canUnlock(activity)) }
    var away by remember { mutableLongStateOf(0L) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_STOP -> away = SystemClock.elapsedRealtime()
                Lifecycle.Event.ON_START ->
                    if (Prefs.lock(activity) && away > 0 && SystemClock.elapsedRealtime() - away > GRACE_MS && canUnlock(activity)) locked = true
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    if (!locked) return content()

    fun prompt() {
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                locked = false
            }
        }
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle(activity.getString(R.string.lock_title))
            .setAllowedAuthenticators(BIOMETRIC_WEAK or DEVICE_CREDENTIAL)
            .build()
        BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback).authenticate(info)
    }
    LaunchedEffect(Unit) { prompt() }
    Column(
        Modifier.fillMaxSize(),
        verticalArrangement = Arrangement.spacedBy(24.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Image(painterResource(R.mipmap.ic_launcher), null, Modifier.size(96.dp))
        Button(onClick = ::prompt) { Text(stringResource(R.string.unlock)) }
    }
}
