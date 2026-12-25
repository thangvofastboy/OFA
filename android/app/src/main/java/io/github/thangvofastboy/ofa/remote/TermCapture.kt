package io.github.thangvofastboy.ofa.remote

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import android.os.PersistableBundle
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.ceil

/** The cache subdirectory the FileProvider exposes (res/xml/capture_paths.xml); nothing else is shared. */
internal const val CAPTURE_DIR = "captures"

/** How long a shared picture stays: long enough for the receiving app to read it. */
internal const val CAPTURE_KEEP_MS = 60L * 60 * 1000

/** A larger clip does not fit the system's transfer buffer and throws. */
internal const val CLIPBOARD_MAX_CHARS = 200_000

private const val CAPTURE_LINE = 1.2f
private const val CAPTURE_PAD = 12
private const val CAPTURE_MAX_PX = 28f
private val CAPTURE_NAME = Regex("""terminal-\d{8}-\d{6}-\d{3}\.png""")
private val CAPTURE_STAMP = DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss-SSS")

/**
 * The terminal tab's latest frame, which the Actions menu (a sibling in the
 * header) copies or draws: the tab publishes it, the menu only reads it.
 */
class TermCapture {
    internal var frame: Frame? = null

    /** The scrollback loaded above the screen. */
    internal var history: List<AnnotatedString> = emptyList()

    /** The bottom screen's rows, also while the pane is scrolled up, so they follow [history]. */
    internal var bottom: List<String> = emptyList()

    /** Drops the selection that holds the screen. */
    internal var release: () -> Unit = {}

    /** Everything loaded, as text; null before the first frame. */
    internal fun text(hideInput: Boolean): String? = frame?.let { shownText(bottom, hideInput, history.map { row -> row.text }) }
}

/**
 * The rows that end the text: a scrolled-up screen repeats history, so the last bottom one stands in.
 * While scrolled up this is not the live end: output since the pane left the bottom is missing, and so
 * may be rows between that screen and history prefetched above the view. With no bottom screen
 * recorded, the view itself stands in and every row below it is missing.
 */
internal fun bottomRows(lines: List<String>, scrollOffset: Int, lastBottom: List<String>): List<String> =
    if (scrollOffset != 0 && lastBottom.isNotEmpty()) lastBottom else lines

/**
 * `history` then the screen's rows, without ANSI (the frame is already plain text) and without
 * the input box the screen hides.
 */
internal fun shownText(lines: List<String>, hideInput: Boolean, history: List<String> = emptyList()): String =
    (history + keptRows(lines.size, if (hideInput) inputBox(lines) else null).map { lines[it] })
        .map { it.trimEnd() }
        .dropLastWhile { it.isEmpty() }
        .joinToString("\n")

/** The file name of a picture taken at `at` (epoch millis). */
internal fun captureName(at: Long, zone: ZoneId = ZoneId.systemDefault()): String =
    "terminal-${CAPTURE_STAMP.format(Instant.ofEpochMilli(at).atZone(zone))}.png"

/** The files of `files` that are this feature's pictures and older than [CAPTURE_KEEP_MS]; others are never touched. */
internal fun staleCaptures(files: List<File>, now: Long): List<File> =
    files.filter { CAPTURE_NAME.matches(it.name) && it.lastModified() < now - CAPTURE_KEEP_MS }

/** Deletes the old pictures in `dir`. */
internal fun sweepCaptures(dir: File, now: Long) {
    staleCaptures(dir.listFiles()?.toList().orEmpty(), now).forEach { it.delete() }
}

/** The font size, in pixels, that keeps the picture within `side` pixels both ways, and no larger than is readable. */
internal fun captureFontPx(cols: Int, rows: Int, side: Int = IMAGE_SIDE): Float {
    val wide = (side - 2 * CAPTURE_PAD) / (cols.coerceAtLeast(1) * CELL_WIDTH)
    val tall = (side - 2 * CAPTURE_PAD) / (rows.coerceAtLeast(1) * CAPTURE_LINE)
    return minOf(CAPTURE_MAX_PX, wide, tall)
}

/** The newest whole lines of `text` within `max` chars; a single longer line is cut. */
internal fun clipTail(text: String, max: Int = CLIPBOARD_MAX_CHARS): String {
    if (text.length <= max) return text
    val tail = text.substring(text.length - max)
    val lines = if (text[text.length - max - 1] == '\n') tail else tail.substringAfter('\n')
    // A cut inside one long line may split a surrogate pair.
    return if (lines.firstOrNull()?.isLowSurrogate() == true) lines.drop(1) else lines
}

/** `text` on the clipboard; false when the system refuses it. */
internal fun copyText(context: Context, text: String): Boolean = try {
    val board = context.getSystemService(ClipboardManager::class.java)
    val clip = ClipData.newPlainText("terminal", text)
    // Terminal text may hold secrets: keep it out of the clipboard preview.
    if (Build.VERSION.SDK_INT >= 33) {
        clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
    }
    board.setPrimaryClip(clip)
    true
} catch (_: RuntimeException) {
    false
}

/**
 * The shown rows drawn at a fixed readable size, not the screen's pan and zoom:
 * the picture is the whole screen, as styled, minus the hidden input box.
 */
internal fun drawFrame(frame: Frame, hideInput: Boolean, measurer: TextMeasurer): Bitmap {
    val rows = keptRows(frame.rows.size, if (hideInput) inputBox(frame.lines) else null).map { frame.rows[it] }
    // One density unit per pixel, so sizes here are pixels.
    val density = Density(1f)
    val px = captureFontPx(frame.cols, rows.size)
    val line = px * CAPTURE_LINE
    val width = ceil(frame.cols.coerceAtLeast(1) * px * CELL_WIDTH).toInt() + 2 * CAPTURE_PAD
    val height = ceil(rows.size * line).toInt().coerceAtLeast(1) + 2 * CAPTURE_PAD
    val style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = px.sp, lineHeight = line.sp)
    val image = ImageBitmap(width, height)
    CanvasDrawScope().draw(density, LayoutDirection.Ltr, Canvas(image), Size(width.toFloat(), height.toFloat())) {
        drawRect(frame.background)
        rows.forEachIndexed { index, row ->
            drawText(
                measurer, row, Offset(CAPTURE_PAD.toFloat(), CAPTURE_PAD + index * line),
                style = style, overflow = TextOverflow.Clip, softWrap = false, maxLines = 1,
            )
        }
    }
    return image.asAndroidBitmap()
}

/** Writes `bitmap` as a PNG in the shared cache subdirectory, after sweeping old ones; the file to share. */
internal fun saveCapture(context: Context, bitmap: Bitmap, now: Long = System.currentTimeMillis()): File {
    val dir = File(context.cacheDir, CAPTURE_DIR)
    if (!dir.isDirectory && !dir.mkdirs()) throw IOException("cannot create $dir")
    sweepCaptures(dir, now)
    val file = File(dir, captureName(now))
    file.outputStream().use { out ->
        if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) throw IOException("cannot encode the picture")
    }
    return file
}

/** The chooser that sends `file` to another app through the app's own FileProvider. */
internal fun shareIntent(context: Context, file: File): Intent {
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.captures", file)
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "image/png"
        putExtra(Intent.EXTRA_STREAM, uri)
        clipData = ClipData.newRawUri(null, uri)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    return Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
}
