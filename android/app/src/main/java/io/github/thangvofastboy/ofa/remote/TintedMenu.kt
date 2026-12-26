package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource

/** One row of a [TintedMenu], or the line between two groups of rows. */
sealed interface MenuRow {
    data class Item(
        val label: Int,
        val icon: ImageVector,
        val on: Boolean?,
        val danger: Boolean,
        val visible: Boolean,
        val text: Int,
        val enabled: Boolean,
        val act: () -> Unit,
    ) : MenuRow

    /** A line to read, not tap, such as the model in use. */
    data class Info(val icon: ImageVector, val text: String) : MenuRow

    data object Divider : MenuRow
}

/** Collects a menu's rows once, so the rows and their tints come from the same list. */
class MenuRows {
    internal val rows = mutableListOf<MenuRow>()

    /**
     * A row. [on] adds a check while true; [danger] keeps the theme's bad
     * colour instead of a tint. A row that is not [visible] still holds its
     * tint, so hiding it leaves the other rows' colours alone. [text] shows
     * in place of [label] while the tint stays keyed on [label].
     */
    fun item(
        label: Int,
        icon: ImageVector,
        on: Boolean? = null,
        danger: Boolean = false,
        visible: Boolean = true,
        text: Int = label,
        enabled: Boolean = true,
        act: () -> Unit,
    ) {
        rows += MenuRow.Item(label, icon, on, danger, visible, text, enabled, act)
    }

    fun info(icon: ImageVector, text: String) {
        rows += MenuRow.Info(icon, text)
    }

    fun divider() {
        rows += MenuRow.Divider
    }
}

/** The labels that take a tint: every row but the dangerous ones, hidden rows included. */
fun List<MenuRow>.tintLabels(): List<Int> =
    filterIsInstance<MenuRow.Item>().filterNot { it.danger }.map { it.label }

/** A [SaasMenu] whose row icons each get their own soft tint; a tap closes the menu, then acts. */
@Composable
fun TintedMenu(expanded: Boolean, onDismissRequest: () -> Unit, content: MenuRows.() -> Unit) {
    val rows = MenuRows().apply(content).rows
    val tints = rememberTints(rows.tintLabels())
    SaasMenu(expanded = expanded, onDismissRequest = onDismissRequest) {
        rows.forEach { row ->
            when (row) {
                MenuRow.Divider -> HorizontalDivider()
                is MenuRow.Info -> DropdownMenuItem(
                    text = { Text(row.text) },
                    leadingIcon = { Icon(row.icon, null, tint = Palette.accent) },
                    onClick = {},
                    enabled = false,
                )
                is MenuRow.Item -> if (row.visible) DropdownMenuItem(
                    text = { Text(stringResource(row.text), color = if (row.danger) Palette.bad else Color.Unspecified) },
                    leadingIcon = {
                        // A disabled row's badge fades like its text.
                        val fade = Modifier.alpha(if (row.enabled) 1f else DISABLED_ALPHA)
                        if (row.danger) Icon(row.icon, null, fade, tint = Palette.bad) else TintIcon(row.icon, tintFor(row.label, tints), fade)
                    },
                    enabled = row.enabled,
                    trailingIcon = { if (row.on == true) Icon(Icons.Default.Check, null, tint = Palette.accent) },
                    onClick = {
                        onDismissRequest()
                        row.act()
                    },
                )
            }
        }
    }
}

/** Material's disabled content alpha. */
private const val DISABLED_ALPHA = 0.38f
