package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp

sealed interface MarkdownBlock {
    data class Paragraph(val text: String) : MarkdownBlock
    data class Heading(val level: Int, val text: String) : MarkdownBlock
    data class Bullet(val text: String) : MarkdownBlock
    data class Code(val language: String?, val code: String) : MarkdownBlock
}

/** Splits an agent reply into structured blocks without regex backtracking hazards. */
internal fun parseMarkdownBlocks(raw: String): List<MarkdownBlock> {
    if (raw.isEmpty()) return emptyList()
    val blocks = ArrayList<MarkdownBlock>()
    val lines = raw.replace("\r\n", "\n").split('\n')
    val para = StringBuilder()
    var inFence = false
    var fenceLang: String? = null
    val code = StringBuilder()

    fun flushPara() {
        if (para.isNotEmpty()) {
            blocks.add(MarkdownBlock.Paragraph(para.toString()))
            para.clear()
        }
    }

    for (line in lines) {
        val trimmedStart = line.trimStart()
        if (trimmedStart.startsWith("```")) {
            if (!inFence) {
                flushPara()
                inFence = true
                fenceLang = trimmedStart.removePrefix("```").trim().takeIf { it.isNotEmpty() }
                code.clear()
            } else {
                blocks.add(MarkdownBlock.Code(fenceLang, code.toString().trimEnd('\n')))
                inFence = false
                fenceLang = null
                code.clear()
            }
            continue
        }
        if (inFence) {
            if (code.isNotEmpty()) code.append('\n')
            code.append(line)
            continue
        }
        when {
            trimmedStart.startsWith("### ") -> {
                flushPara()
                blocks.add(MarkdownBlock.Heading(3, trimmedStart.removePrefix("### ").trim()))
            }
            trimmedStart.startsWith("## ") -> {
                flushPara()
                blocks.add(MarkdownBlock.Heading(2, trimmedStart.removePrefix("## ").trim()))
            }
            trimmedStart.startsWith("# ") -> {
                flushPara()
                blocks.add(MarkdownBlock.Heading(1, trimmedStart.removePrefix("# ").trim()))
            }
            trimmedStart.startsWith("- ") || trimmedStart.startsWith("* ") || trimmedStart.startsWith("• ") -> {
                flushPara()
                blocks.add(MarkdownBlock.Bullet(trimmedStart.drop(2).trimStart()))
            }
            line.isBlank() -> flushPara()
            else -> {
                if (para.isNotEmpty()) para.append('\n')
                para.append(line)
            }
        }
    }
    if (inFence) {
        blocks.add(MarkdownBlock.Code(fenceLang, code.toString().trimEnd('\n')))
    } else {
        flushPara()
    }
    return blocks
}

/** Highlights inline `code` and **bold** spans safely inside one paragraph or bullet line. */
internal fun formatInlineMarkdown(text: String, codeBg: Color, codeFg: Color): AnnotatedString = buildAnnotatedString {
    var i = 0
    val n = text.length
    while (i < n) {
        if (text[i] == '`') {
            val end = text.indexOf('`', i + 1)
            if (end > i + 1) {
                withStyle(SpanStyle(fontFamily = FontFamily.Monospace, background = codeBg, color = codeFg)) {
                    append(' ')
                    append(text.substring(i + 1, end))
                    append(' ')
                }
                i = end + 1
                continue
            }
        }
        if (i + 1 < n && text[i] == '*' && text[i + 1] == '*') {
            val end = text.indexOf("**", i + 2)
            if (end > i + 2) {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) {
                    append(text.substring(i + 2, end))
                }
                i = end + 2
                continue
            }
        }
        append(text[i])
        i++
    }
}

@Composable
fun MarkdownText(
    text: String,
    onCopyCode: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val blocks = remember(text) { parseMarkdownBlocks(text) }
    val codeBg = Palette.surfaceContainerLow
    val codeFg = Palette.accent
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        blocks.forEach { block ->
            when (block) {
                is MarkdownBlock.Heading -> {
                    val style = when (block.level) {
                        1 -> MaterialTheme.typography.titleSmall
                        2 -> MaterialTheme.typography.labelLarge
                        else -> MaterialTheme.typography.labelMedium
                    }
                    val formatted = remember(block.text, codeBg, codeFg) {
                        formatInlineMarkdown(block.text, codeBg, codeFg)
                    }
                    Text(
                        text = formatted,
                        style = style,
                        fontWeight = FontWeight.SemiBold,
                        color = Palette.text,
                    )
                }
                is MarkdownBlock.Bullet -> {
                    val formatted = remember(block.text, codeBg, codeFg) {
                        formatInlineMarkdown(block.text, codeBg, codeFg)
                    }
                    Row(Modifier.fillMaxWidth()) {
                        Text("• ", style = MaterialTheme.typography.bodyMedium, color = Palette.accent, fontWeight = FontWeight.Bold)
                        SelectionContainer {
                            Text(
                                text = formatted,
                                style = MaterialTheme.typography.bodyMedium,
                                color = Palette.text,
                            )
                        }
                    }
                }
                is MarkdownBlock.Paragraph -> {
                    val formatted = remember(block.text, codeBg, codeFg) {
                        formatInlineMarkdown(block.text, codeBg, codeFg)
                    }
                    SelectionContainer {
                        Text(
                            text = formatted,
                            style = MaterialTheme.typography.bodyMedium,
                            color = Palette.text,
                        )
                    }
                }
                is MarkdownBlock.Code -> {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(Palette.surfaceContainerLow)
                            .border(Hairline, RoundedCornerShape(10.dp))
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                    ) {
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                block.language ?: "code",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.muted,
                            )
                            Row(
                                Modifier
                                    .clip(RoundedCornerShape(6.dp))
                                    .clickable { onCopyCode(block.code) }
                                    .padding(horizontal = 6.dp, vertical = 2.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(Icons.Rounded.ContentCopy, null, Modifier.size(12.dp), tint = Palette.accent)
                                Spacer(Modifier.width(4.dp))
                                Text(stringResource(R.string.copy_code), style = MaterialTheme.typography.labelSmall, color = Palette.accent)
                            }
                        }
                        Spacer(Modifier.height(4.dp))
                        SelectionContainer {
                            Text(
                                text = block.code,
                                style = MaterialTheme.typography.bodySmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.text,
                                modifier = Modifier.horizontalScroll(rememberScrollState()),
                            )
                        }
                    }
                }
            }
        }
    }
}
