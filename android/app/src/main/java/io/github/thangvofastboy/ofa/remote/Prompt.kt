package io.github.thangvofastboy.ofa.remote

/** One numbered answer an agent offers, such as `2. Yes, and don't ask again`. */
data class Choice(val number: Int, val label: String)

private val CHOICE = Regex("""^\s*(?:[❯>›▶]\s*)?(\d{1,2})[.)]\s+(.+?)\s*$""")
private const val RULE_MIN = 12

/** A full-width rule of a TUI's input box: `────…`, `╭───…╮` or `╰───…╯`. */
private fun isRule(line: String): Boolean {
    val text = line.trim()
    if (text.length < RULE_MIN) return false
    val body = text.trimStart('╭', '╰', '┌', '└').trimEnd('╮', '╯', '┐', '┘')
    return body.isNotEmpty() && body.all { it == '─' || it == '━' || it == '═' }
}

private fun isPromptLine(line: String): Boolean {
    val text = line.trim().trimStart('│', '┃').trim()
    return text.startsWith("❯") || text.startsWith(">") || text.startsWith("›")
}

/**
 * The rows of the agent's own input box near the bottom of the screen: a
 * rule, the prompt line (and any lines typed under it), and the closing rule.
 * The phone has its own input, so these rows can be hidden. Null when the
 * screen shows no such box in its last [SCAN] rows.
 */
fun inputBox(lines: List<String>): IntRange? {
    val from = (lines.size - SCAN).coerceAtLeast(0)
    for (close in lines.indices.reversed()) {
        if (close < from) break
        if (!isRule(lines[close])) continue
        // The opening rule, a few lines above, with the prompt right under it.
        val open = (close - 1 downTo (close - MAX_BOX).coerceAtLeast(from)).firstOrNull { isRule(lines[it]) } ?: continue
        if (open + 1 < close && isPromptLine(lines[open + 1])) return open..close
    }
    return null
}

private const val SCAN = 16
private const val MAX_BOX = 8

/**
 * The numbered answers the agent is asking the user to pick from: the last run
 * of lines numbered 1, 2, 3… in the lower part of the screen. Empty when there
 * is no such question.
 */
fun choices(lines: List<String>): List<Choice> {
    val from = (lines.size - SCAN * 2).coerceAtLeast(0)
    var best = emptyList<Choice>()
    var run = mutableListOf<Choice>()
    for (line in lines.subList(from, lines.size)) {
        val match = CHOICE.matchEntire(line)
        if (match == null) {
            // A wrapped label or a blank line inside the list does not end it.
            if (line.isBlank() || line.startsWith("     ")) continue
            if (run.size >= 2) best = run
            run = mutableListOf()
            continue
        }
        val number = match.groupValues[1].toInt()
        val label = match.groupValues[2]
        when (number) {
            1 -> run = mutableListOf(Choice(1, label))
            run.size + 1 -> run += Choice(number, label)
            else -> run = mutableListOf()
        }
    }
    if (run.size >= 2) best = run
    return best
}

private val TRY = Regex("""^Try\s+["“](.+)["”]$""")

/**
 * What the agent's input box holds, as the phone shows it in its own input:
 * the box's lines without their frame and prompt mark. A placeholder such as
 * `Try "refactor <file>"` gives just the suggestion inside the quotes. Null
 * when there is no box or it is empty.
 */
fun inputSuggestion(lines: List<String>): String? {
    val box = inputBox(lines) ?: return null
    val text = lines.subList(box.first + 1, box.last)
        .map { line ->
            line.trim().trimStart('│', '┃').trimEnd('│', '┃').trim()
                .removePrefix("❯").removePrefix(">").removePrefix("›").trim()
        }
        .filter { it.isNotEmpty() }
        .joinToString("\n")
    if (text.isEmpty()) return null
    return TRY.matchEntire(text)?.groupValues?.get(1) ?: text
}

/** Claude Code and Antigravity commands, with a word on each, for the `/` list. */
private val COMMANDS = listOf(
    "/add-dir" to "Add a working directory",
    "/agents" to "Manage subagents",
    "/boost" to "Deep-thinking execution mode",
    "/clear" to "Start a new conversation",
    "/compact" to "Summarize the conversation to free context",
    "/config" to "Open settings",
    "/context" to "Show what fills the context",
    "/cost" to "Show this session's cost",
    "/diff" to "Inspect workspace changes",
    "/doctor" to "Check the installation",
    "/export" to "Export the conversation",
    "/goal" to "Run thoroughly until goal completes",
    "/grill-me" to "Interactive design interview",
    "/help" to "List the commands",
    "/hooks" to "Manage hooks",
    "/init" to "Write a CLAUDE.md for this project",
    "/learn" to "Capture pattern for future tasks",
    "/mcp" to "Manage MCP servers",
    "/memory" to "Edit memory files",
    "/model" to "Choose the model and effort",
    "/permissions" to "Manage tool permissions",
    "/plan" to "Switch to step-by-step planning",
    "/plugin" to "Manage plugins",
    "/resume" to "Resume an earlier conversation",
    "/review" to "Review a pull request",
    "/rewind" to "Go back to an earlier point",
    "/schedule" to "Set a recurring cron or timer",
    "/status" to "Show the session's status",
    "/teamwork" to "Coordinate multi-agent swarm",
    "/usage" to "Show plan usage",
)

/**
 * The commands that start with what was typed, while it is still one word
 * that begins with `/`; empty otherwise, so the list goes once a space follows.
 */
fun slashCommands(typed: String): List<Pair<String, String>> {
    if (!typed.startsWith("/") || typed.any(Char::isWhitespace)) return emptyList()
    return COMMANDS.filter { it.first.startsWith(typed, ignoreCase = true) }
}
