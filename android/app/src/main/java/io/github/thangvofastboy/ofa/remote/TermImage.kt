package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.foundation.layout.size
import androidx.core.graphics.scale

/** The longest side a sent picture keeps, as the computer's paste would shrink it anyway. */
internal const val IMAGE_SIDE = 2048

/** Shrink an in-memory bitmap down to [IMAGE_SIDE] and compress to JPEG bytes. */
internal fun compressBitmap(bitmap: Bitmap): ByteArray {
    val scale = IMAGE_SIDE.toFloat() / maxOf(bitmap.width, bitmap.height)
    val scaled = if (scale < 1f) {
        bitmap.scale((bitmap.width * scale).toInt(), (bitmap.height * scale).toInt())
    } else {
        bitmap
    }
    return java.io.ByteArrayOutputStream().use { out ->
        scaled.compress(Bitmap.CompressFormat.JPEG, 85, out)
        out.toByteArray()
    }
}

/** The picture at `uri` as JPEG, no wider or taller than [IMAGE_SIDE]. */
internal fun shrink(context: Context, uri: android.net.Uri): ByteArray {
    val resolver = context.contentResolver
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, bounds) }
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= IMAGE_SIDE) sample *= 2
    val options = android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }
    val decoded = resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, options) }
        ?: throw java.io.IOException("unreadable picture")
    val scale = IMAGE_SIDE.toFloat() / maxOf(decoded.width, decoded.height)
    val scaled = if (scale < 1f) {
        decoded.scale((decoded.width * scale).toInt(), (decoded.height * scale).toInt())
    } else {
        decoded
    }
    val bitmap = upright(scaled, resolver.openInputStream(uri)?.use(::exifRotation) ?: 0f)
    return java.io.ByteArrayOutputStream().use { out ->
        bitmap.compress(android.graphics.Bitmap.CompressFormat.JPEG, 85, out)
        out.toByteArray()
    }
}

/**
 * How far a camera photo is turned, from its EXIF tag: a portrait photo is
 * often stored sideways with a tag saying so, and the JPEG made from the
 * bitmap carries no tag, so the turn is applied to the pixels instead.
 */
internal fun exifRotation(stream: java.io.InputStream): Float =
    when (
        runCatching { androidx.exifinterface.media.ExifInterface(stream) }.getOrNull()
            ?.getAttributeInt(androidx.exifinterface.media.ExifInterface.TAG_ORIENTATION, androidx.exifinterface.media.ExifInterface.ORIENTATION_NORMAL)
    ) {
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_90 -> 90f
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_180 -> 180f
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_270 -> 270f
        else -> 0f
    }

internal fun upright(bitmap: android.graphics.Bitmap, degrees: Float): android.graphics.Bitmap {
    if (degrees == 0f) return bitmap
    val turn = android.graphics.Matrix().apply { postRotate(degrees) }
    return android.graphics.Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, turn, true)
}

/** The file at `uri`: its display name, and its bytes, or null past [MAX_UPLOAD]. */
internal fun readFile(context: Context, uri: android.net.Uri): Pair<String, ByteArray?> {
    val resolver = context.contentResolver
    val name = resolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "file"
    val bytes = resolver.openInputStream(uri)?.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            if (out.size() + read > MAX_UPLOAD) return name to null
            out.write(buffer, 0, read)
        }
        out.toByteArray()
    } ?: throw java.io.IOException("unreadable file")
    return name to bytes
}
