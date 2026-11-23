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

/**
 * The power-of-two `inSampleSize` that shrinks a `width` by `height` picture while it is decoded,
 * before its pixels are allocated: the largest that leaves the long side at least 3/4 of `side`.
 * The decode then lands under 3/2 of `side`, so a 12 MP photo takes about 12 MiB, not 47, and only
 * a result over `side` is scaled again.
 */
internal fun sampleFor(width: Int, height: Int, side: Int = IMAGE_SIDE): Int {
    val longest = maxOf(width, height)
    var sample = 1
    while (longest / (sample * 2) >= side * 3 / 4) sample *= 2
    return sample
}

/**
 * `decoded` turned by `degrees`, no larger than [IMAGE_SIDE] a side, as JPEG. Takes `decoded`:
 * it and every bitmap made on the way are recycled as soon as the next one exists.
 */
internal fun jpegOf(decoded: Bitmap, degrees: Float): ByteArray {
    val ratio = IMAGE_SIDE.toFloat() / maxOf(decoded.width, decoded.height)
    val scaled = if (ratio < 1f) decoded.scale((decoded.width * ratio).toInt(), (decoded.height * ratio).toInt()) else decoded
    if (scaled !== decoded) decoded.recycle()
    val bitmap = upright(scaled, degrees)
    if (bitmap !== scaled) scaled.recycle()
    return try {
        java.io.ByteArrayOutputStream().use { out ->
            bitmap.compress(Bitmap.CompressFormat.JPEG, 85, out)
            out.toByteArray()
        }
    } finally {
        bitmap.recycle()
    }
}

/** The picture at `uri` as JPEG, no wider or taller than [IMAGE_SIDE]. */
internal fun shrink(context: Context, uri: android.net.Uri): ByteArray {
    val resolver = context.contentResolver
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, bounds) }
    val options = android.graphics.BitmapFactory.Options().apply { inSampleSize = sampleFor(bounds.outWidth, bounds.outHeight) }
    val decoded = resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, options) }
        ?: throw java.io.IOException("unreadable picture")
    val degrees = try {
        resolver.openInputStream(uri)?.use(::exifRotation) ?: 0f
    } catch (failure: Exception) {
        decoded.recycle()
        throw failure
    }
    return jpegOf(decoded, degrees)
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
