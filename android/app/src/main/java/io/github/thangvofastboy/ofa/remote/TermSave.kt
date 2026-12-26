package io.github.thangvofastboy.ofa.remote

import android.content.ActivityNotFoundException
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import java.io.File
import java.io.IOException
import java.io.OutputStream
import java.time.ZoneId
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The name the save picker offers for a file made at `at` (epoch millis). */
internal fun saveName(extension: String, at: Long, zone: ZoneId = ZoneId.systemDefault()): String =
    captureName(at, zone).removeSuffix("png") + extension

/** Copies `staged` into the stream `open` gives for the picked file, and removes `staged` either way. */
internal fun saveStaged(staged: File, open: () -> OutputStream?) {
    try {
        if (!staged.isFile) throw IOException("nothing was prepared to save")
        val out = open() ?: throw IOException("cannot open the picked file")
        out.use { sink -> staged.inputStream().use { it.copyTo(sink) } }
    } finally {
        staged.delete()
    }
}

internal class TermSaver(val text: () -> Unit, val image: () -> Unit)

// One fixed place per kind, so the picker's answer finds it even in a recreated activity.
private fun stagedFile(context: Context, extension: String) = File(context.cacheDir, "save-pending.$extension")

/** Save to a file the user picks. The content is taken at the tap, not when the picker closes. */
@Composable
internal fun rememberTermSaver(capture: TermCapture, hideInput: Boolean, say: (String?) -> Unit): TermSaver {
    val context = LocalContext.current
    val resolver = LocalFontFamilyResolver.current
    val scope = rememberCoroutineScope()
    val waiting = stringResource(R.string.terminal_waiting)
    val nothing = stringResource(R.string.nothing_to_copy)
    val saved = stringResource(R.string.file_saved)
    val failed = stringResource(R.string.save_failed)
    val noApp = stringResource(R.string.no_app)

    // From the tap until the picked file is written: a second save would overwrite the staged one.
    val busy = remember { booleanArrayOf(false) }

    fun attempt(after: (done: Boolean) -> Unit, act: suspend () -> Unit) {
        scope.launch {
            var done = false
            try {
                act()
                done = true
            } catch (failure: CancellationException) {
                throw failure
            } catch (_: ActivityNotFoundException) {
                say(noApp)
            } catch (_: OutOfMemoryError) {
                say(failed)
            } catch (_: Exception) {
                say(failed)
            } finally {
                after(done)
            }
        }
    }

    fun picked(uri: Uri?, extension: String) {
        val file = stagedFile(context, extension)
        // A null uri is the user backing out of the picker.
        if (uri == null) {
            file.delete()
            busy[0] = false
            return
        }
        attempt({ busy[0] = false }) {
            withContext(Dispatchers.IO) { saveStaged(file) { context.contentResolver.openOutputStream(uri) } }
            say(saved)
        }
    }

    val textPicker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { picked(it, "txt") }
    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("image/png")) { picked(it, "png") }

    fun ask(picker: ActivityResultLauncher<String>, extension: String, write: suspend (File) -> Unit) {
        if (busy[0]) return
        busy[0] = true
        val file = stagedFile(context, extension)
        // Once the picker is open, its answer removes the staged file and ends the save.
        attempt({ opened ->
            if (!opened) {
                file.delete()
                busy[0] = false
            }
        }) {
            withContext(Dispatchers.IO) { write(file) }
            picker.launch(saveName(extension, System.currentTimeMillis()))
        }
    }

    return TermSaver(
        text = {
            val text = capture.text(hideInput)
            when {
                text == null -> say(waiting)
                text.isBlank() -> say(nothing)
                else -> ask(textPicker, "txt") { it.writeText(text + "\n") }
            }
        },
        image = {
            val frame = capture.frame
            if (frame == null) {
                say(waiting)
            } else {
                ask(imagePicker, "png") { file ->
                    val bitmap = withContext(Dispatchers.Default) {
                        drawFrame(frame, hideInput, TextMeasurer(resolver, Density(1f), LayoutDirection.Ltr))
                    }
                    try {
                        file.outputStream().use { out ->
                            if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) throw IOException("cannot encode the picture")
                        }
                    } finally {
                        bitmap.recycle()
                    }
                }
            }
        },
    )
}
