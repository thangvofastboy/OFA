package io.github.thangvofastboy.ofa.remote

/** One run of cells sharing a style. Colors are opaque ARGB; `null` is the theme's default. */
data class Style(
    val fg: Int? = null,
    val bg: Int? = null,
    val bold: Boolean = false,
    val dim: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val reversed: Boolean = false,
    val hidden: Boolean = false,
    val strike: Boolean = false,
)

data class Run(val text: String, val style: Style)

data class Grid(val rows: List<List<Run>>, val cursor: Pair<Int, Int>?)

/** The most rows a screen keeps; the screen parser bounds the frame to it too. */
internal const val MAX_ROWS = 500

/**
 * Reads exactly what `remote::terminal::render` writes: `ESC[row;1H` before each
 * row, `ESC[0;...m` styles, `ESC[K`, and a final `ESC[row;colH ESC[?25h` for a
 * visible cursor. The server already turned control characters into spaces; any
 * other sequence is dropped, never executed.
 */
fun parseAnsi(ansi: String, rowCount: Int, palette: List<Int>): Grid {
    val rows = List(rowCount.coerceIn(0, MAX_ROWS)) { mutableListOf<Run>() }
    val text = StringBuilder()
    var row = 0
    var style = Style()
    var lastMove: Pair<Int, Int>? = null
    var cursor: Pair<Int, Int>? = null
    fun flush() {
        if (text.isNotEmpty()) rows.getOrNull(row)?.add(Run(text.toString(), style))
        text.clear()
    }
    var i = 0
    while (i < ansi.length) {
        val c = ansi[i]
        if (c != '\u001b') {
            text.append(c)
            i++
            continue
        }
        if (ansi.getOrNull(i + 1) != '[') {
            i++
            continue
        }
        var end = i + 2
        while (end < ansi.length && ansi[end] !in '@'..'~') end++
        if (end >= ansi.length) break
        val params = ansi.substring(i + 2, end)
        flush()
        when (ansi[end]) {
            'H' -> {
                val parts = params.split(';')
                val r = (parts.getOrNull(0)?.toIntOrNull() ?: 1) - 1
                val col = (parts.getOrNull(1)?.toIntOrNull() ?: 1) - 1
                row = r
                lastMove = r to col
            }
            'm' -> style = sgr(params, palette)
            'h' -> if (params == "?25") cursor = lastMove
        }
        i = end + 1
    }
    flush()
    return Grid(rows, cursor)
}

private fun sgr(params: String, palette: List<Int>): Style {
    val codes = params.split(';').map { it.toIntOrNull() ?: 0 }
    var s = Style()
    var i = 0
    while (i < codes.size) {
        val n = codes[i]
        when (n) {
            0 -> s = Style()
            1 -> s = s.copy(bold = true)
            2 -> s = s.copy(dim = true)
            3 -> s = s.copy(italic = true)
            4 -> s = s.copy(underline = true)
            7 -> s = s.copy(reversed = true)
            8 -> s = s.copy(hidden = true)
            9 -> s = s.copy(strike = true)
            in 30..37 -> s = s.copy(fg = palette.getOrNull(n - 30))
            in 90..97 -> s = s.copy(fg = palette.getOrNull(n - 90 + 8))
            in 40..47 -> s = s.copy(bg = palette.getOrNull(n - 40))
            in 100..107 -> s = s.copy(bg = palette.getOrNull(n - 100 + 8))
            38, 48 -> {
                val (color, used) = extended(codes, i + 1, palette)
                s = if (n == 38) s.copy(fg = color) else s.copy(bg = color)
                i += used
            }
        }
        i++
    }
    return s
}

/** `5;n` or `2;r;g;b` after a 38/48, and how many codes it took. */
private fun extended(codes: List<Int>, at: Int, palette: List<Int>): Pair<Int?, Int> = when (codes.getOrNull(at)) {
    5 -> xterm256(codes.getOrNull(at + 1) ?: 0, palette) to 2
    2 -> {
        val (r, g, b) = (1..3).map { (codes.getOrNull(at + it) ?: 0).coerceIn(0, 255) }
        ((0xff shl 24) or (r shl 16) or (g shl 8) or b) to 4
    }
    else -> null to 0
}

private val CUBE = intArrayOf(0, 95, 135, 175, 215, 255)

private fun xterm256(n: Int, palette: List<Int>): Int? = when (n) {
    in 0..15 -> palette.getOrNull(n)
    in 16..231 -> {
        val v = n - 16
        (0xff shl 24) or (CUBE[v / 36] shl 16) or (CUBE[v / 6 % 6] shl 8) or CUBE[v % 6]
    }
    in 232..255 -> {
        val g = 8 + 10 * (n - 232)
        (0xff shl 24) or (g shl 16) or (g shl 8) or g
    }
    else -> null
}
