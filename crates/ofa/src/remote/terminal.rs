//! The focused terminal as a phone shows it: the daemon's cell grid turned into
//! ANSI for xterm.js, and a phone's key or text turned back into the event a
//! pane receives. Plain data in and out; the UI thread reads the surface and
//! sends the event.
use crate::agent_notes::SUBMIT_DELAY;
use crate::terminal::{BOLD, DIM, HIDDEN, ITALIC, REVERSED, STRIKETHROUGH, UNDERLINE};
use herdr_client::protocol::{
    CellData, ClientKeyCode, ClientKeyKind, ClientPaneInputEvent, FrameData,
};
use serde_json::Value;
use std::{fmt::Write, time::Duration};

/// The longest screen sent to a phone, in bytes; rows past it are left out.
// ponytail: truncates rows past 512 KiB; split the screen into tiles if it bites.
pub(crate) const MAX_SCREEN: usize = 512 * 1024;
/// The longest text a phone may type in one input, in characters.
const MAX_TEXT: usize = 256;
/// The most inputs, and characters of text across them, in one batch: a
/// typed line, well under the request body cap.
pub(crate) const MAX_INPUTS: usize = 64;
pub(crate) const MAX_BATCH_TEXT: usize = 2048;
const CONTROL: u8 = 2;

/// The theme colors the phone paints with, so output looks there as it does on
/// the computer: the default colors and the sixteen ANSI ones.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub(crate) struct Colors {
    pub(crate) background: u32,
    pub(crate) cursor: u32,
    pub(crate) foreground: u32,
    pub(crate) palette: [u32; 16],
}

impl Colors {
    /// As `#rrggbb` strings, which the page checks again before using them.
    pub(crate) fn to_json(&self) -> Value {
        let hex = |color: u32| format!("#{:06x}", color & 0xff_ffff);
        serde_json::json!({
            "background": hex(self.background),
            "cursor": hex(self.cursor),
            "foreground": hex(self.foreground),
            "palette": self.palette.iter().map(|color| hex(*color)).collect::<Vec<_>>(),
        })
    }
}

/// What the phone is shown: the grid as ANSI, sized to its own columns and rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Screen {
    pub(crate) ansi: String,
    pub(crate) colors: Colors,
    pub(crate) cols: u16,
    pub(crate) revision: String,
    pub(crate) rows: u16,
    pub(crate) scroll_max: u64,
    pub(crate) scroll_offset: u64,
}

/// What a phone asks to type into the focused pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Key { code: ClientKeyCode, control: bool },
    Text(String),
}

/// The grid as ANSI: each row placed at its own line, so the phone's terminal
/// need not wrap or scroll. Text from the pane is untrusted; control characters
/// become spaces so no escape it carries runs on the phone.
pub(crate) fn render(frame: &FrameData, revision: String, colors: Colors) -> Screen {
    // Autowrap off: a row the phone draws wider than the daemon did is clipped
    // at the edge instead of spilling onto the row below.
    let mut ansi = String::from("\x1b[?25l\x1b[?7l");
    for (y, row) in rows(frame).enumerate() {
        if ansi.len() > MAX_SCREEN {
            break;
        }
        let _ = write!(ansi, "\x1b[{};1H", y + 1);
        let mut style = Style::default();
        let mut realign = false;
        for (x, cell) in row {
            // The phone's font may give a non-ASCII symbol (emoji, box drawing,
            // ambiguous width) another width than the daemon did, so the next
            // cell goes back to the daemon's column.
            if realign {
                let _ = write!(ansi, "\x1b[{}G", x + 1);
            }
            realign = !cell.symbol.is_ascii();
            let next = Style::of(cell);
            if next != style {
                sgr(&next, &mut ansi);
                style = next;
            }
            push_symbol(&cell.symbol, &mut ansi);
        }
        ansi.push_str("\x1b[0m\x1b[K");
    }
    if let Some(cursor) = frame.cursor.as_ref().filter(|cursor| cursor.visible) {
        let _ = write!(ansi, "\x1b[{};{}H\x1b[?25h", cursor.y + 1, cursor.x + 1);
    }
    Screen {
        ansi,
        colors,
        cols: frame.width,
        revision,
        rows: frame.height,
        scroll_max: 0,
        scroll_offset: 0,
    }
}

/// Where a phone's tap lands in the frame it was shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    /// The tapped row's text differs from the frame's, so its columns cannot be trusted.
    Changed,
    Column(u16),
    Outside,
}

/// The column under UTF-16 `offset` in `row` as the phone shows it, `shown`
/// being that row's text. The phone's row text is what `render` writes for
/// the row's cells, so walking the same cells maps an offset to its column.
pub(crate) fn column_at(frame: &FrameData, row: u16, offset: u32, shown: &str) -> Spot {
    let Some(cells) = rows(frame).nth(usize::from(row)) else {
        return Spot::Outside;
    };
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let mut text = String::new();
    let mut start = 0;
    let mut column = None;
    for (x, cell) in cells {
        let before = text.len();
        push_symbol(&cell.symbol, &mut text);
        start += text[before..].encode_utf16().count();
        if column.is_none() && offset < start {
            column = Some(x);
        }
    }
    // The phone may pad spaces past the end of a row to draw the cursor.
    if text.trim_end_matches(' ') != shown.trim_end_matches(' ') {
        return Spot::Changed;
    }
    column
        .and_then(|x| u16::try_from(x).ok())
        .map_or(Spot::Outside, Spot::Column)
}

/// The grid's rows as the phone gets them, each its drawn cells with their
/// daemon columns; wide-character continuation cells are left out.
fn rows(frame: &FrameData) -> impl Iterator<Item = impl Iterator<Item = (usize, &CellData)>> {
    let width = usize::from(frame.width).max(1);
    frame
        .cells
        .chunks(width)
        .take(usize::from(frame.height))
        .map(|row| row.iter().enumerate().filter(|(_, cell)| !cell.skip))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Style {
    bg: u32,
    fg: u32,
    modifier: u16,
}

impl Style {
    fn of(cell: &CellData) -> Self {
        Self {
            bg: cell.bg,
            fg: cell.fg,
            modifier: cell.modifier,
        }
    }
}

/// Resets, then sets this cell's attributes and colors.
fn sgr(style: &Style, out: &mut String) {
    out.push_str("\x1b[0");
    let attributes = [
        (BOLD, "1"),
        (DIM, "2"),
        (ITALIC, "3"),
        (UNDERLINE, "4"),
        (REVERSED, "7"),
        (HIDDEN, "8"),
        (STRIKETHROUGH, "9"),
    ];
    for (bit, code) in attributes {
        if style.modifier & bit != 0 {
            out.push(';');
            out.push_str(code);
        }
    }
    color(style.fg, 30, out);
    color(style.bg, 40, out);
    out.push('m');
}

/// Writes one color in the encoding the daemon's cells use: named 1..=16 is the
/// theme palette's 0..=15, indexed `0x01000000 | n`, RGB `0x02RRGGBB`. Anything
/// else is the default, which the reset already selected.
fn color(value: u32, base: u32, out: &mut String) {
    let _ = match value >> 24 {
        0 => match value & 255 {
            n @ 1..=8 => write!(out, ";{}", base + n - 1),
            n @ 9..=16 => write!(out, ";{}", base + 60 + n - 9),
            _ => Ok(()),
        },
        1 => write!(out, ";{};5;{}", base + 8, value & 255),
        2 => write!(
            out,
            ";{};2;{};{};{}",
            base + 8,
            (value >> 16) & 255,
            (value >> 8) & 255,
            value & 255
        ),
        _ => Ok(()),
    };
}

fn push_symbol(symbol: &str, out: &mut String) {
    if symbol.is_empty() {
        out.push(' ');
    }
    for c in symbol.chars() {
        out.push(if c.is_control() { ' ' } else { c });
    }
}

/// Reads a phone's request body: `{"text": "..."}`, or `{"key": "enter"}`, or
/// `{"key": "char", "char": "c", "ctrl": true}` for Ctrl with a letter.
pub(crate) fn parse_input(body: &Value) -> Result<Input, &'static str> {
    if let Some(text) = body.get("text").and_then(Value::as_str) {
        if text.is_empty() || text.chars().count() > MAX_TEXT || text.chars().any(char::is_control)
        {
            return Err("Text must be 1 to 256 printable characters");
        }
        return Ok(Input::Text(text.to_owned()));
    }
    let control = body.get("ctrl").and_then(Value::as_bool).unwrap_or(false);
    let name = body.get("key").and_then(Value::as_str).unwrap_or_default();
    if name == "char" {
        let letter = body
            .get("char")
            .and_then(Value::as_str)
            .and_then(lower_letter);
        return match (letter, control) {
            (Some(letter), true) => Ok(Input::Key {
                code: ClientKeyCode::Char(letter),
                control: true,
            }),
            _ => Err("Ctrl needs one letter from a to z"),
        };
    }
    if control {
        return Err("Ctrl applies only to a letter");
    }
    match named_key(name) {
        Some(code) => Ok(Input::Key {
            code,
            control: false,
        }),
        None => Err("That key cannot be sent from a phone"),
    }
}

/// Why a phone's batch of inputs is refused. Nothing of a refused batch is typed.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum BatchRefusal {
    #[error("Send {{\"inputs\"}} or one input, not both")]
    Mixed,
    #[error("Send {{\"inputs\"}} as a list of 1 to {} inputs", MAX_INPUTS)]
    Shape,
    #[error("A batch holds at most {} characters of text", MAX_BATCH_TEXT)]
    TooLong,
    #[error("Input {index}: {reason}")]
    Input { index: usize, reason: &'static str },
}

/// Reads a phone's batch, `{"inputs": [input, ...]}`, each input as
/// [`parse_input`] reads it. Every input is checked before any is typed.
pub(crate) fn parse_inputs(body: &Value) -> Result<Vec<Input>, BatchRefusal> {
    if body.get("text").is_some() || body.get("key").is_some() {
        return Err(BatchRefusal::Mixed);
    }
    let list = body
        .get("inputs")
        .and_then(Value::as_array)
        .filter(|list| (1..=MAX_INPUTS).contains(&list.len()))
        .ok_or(BatchRefusal::Shape)?;
    let inputs = list
        .iter()
        .enumerate()
        .map(|(index, item)| {
            parse_input(item).map_err(|reason| BatchRefusal::Input { index, reason })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let text: usize = inputs
        .iter()
        .map(|input| match input {
            Input::Text(text) => text.chars().count(),
            Input::Key { .. } => 0,
        })
        .sum();
    if text > MAX_BATCH_TEXT {
        return Err(BatchRefusal::TooLong);
    }
    Ok(inputs)
}

/// `inputs` as the pane messages that type them, in order, each with the
/// wait before it. An Enter goes in a message of its own, so the words before
/// it are not read with it as one paste (as `agent_prompt::messages` does),
/// and after text it waits [`SUBMIT_DELAY`], as a browser note's Enter does,
/// so the agent's input has taken the text before Enter submits it.
pub(crate) fn messages(inputs: Vec<Input>) -> Vec<(Duration, Vec<Input>)> {
    let mut out: Vec<(Duration, Vec<Input>)> = Vec::new();
    for input in inputs {
        let enter = matches!(
            input,
            Input::Key {
                code: ClientKeyCode::Enter,
                ..
            }
        );
        match out.last_mut() {
            Some((_, message)) if !enter && !is_enter(message) => message.push(input),
            last => {
                let after_text = last.is_some_and(|(_, message)| {
                    message.iter().any(|input| matches!(input, Input::Text(_)))
                });
                let wait = if enter && after_text {
                    SUBMIT_DELAY
                } else {
                    Duration::ZERO
                };
                out.push((wait, vec![input]));
            }
        }
    }
    out
}

fn is_enter(message: &[Input]) -> bool {
    matches!(
        message,
        [Input::Key {
            code: ClientKeyCode::Enter,
            ..
        }]
    )
}

fn lower_letter(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_lowercase() => Some(c),
        _ => None,
    }
}

fn named_key(name: &str) -> Option<ClientKeyCode> {
    Some(match name {
        "backspace" => ClientKeyCode::Backspace,
        "backtab" => ClientKeyCode::BackTab,
        "delete" => ClientKeyCode::Delete,
        "down" => ClientKeyCode::Down,
        "end" => ClientKeyCode::End,
        "enter" => ClientKeyCode::Enter,
        "esc" => ClientKeyCode::Esc,
        "f1" => ClientKeyCode::F(1),
        "f2" => ClientKeyCode::F(2),
        "f3" => ClientKeyCode::F(3),
        "f4" => ClientKeyCode::F(4),
        "f5" => ClientKeyCode::F(5),
        "f6" => ClientKeyCode::F(6),
        "f7" => ClientKeyCode::F(7),
        "f8" => ClientKeyCode::F(8),
        "f9" => ClientKeyCode::F(9),
        "f10" => ClientKeyCode::F(10),
        "f11" => ClientKeyCode::F(11),
        "f12" => ClientKeyCode::F(12),
        "home" => ClientKeyCode::Home,
        "insert" => ClientKeyCode::Insert,
        "left" => ClientKeyCode::Left,
        "pagedown" => ClientKeyCode::PageDown,
        "pageup" => ClientKeyCode::PageUp,
        "right" => ClientKeyCode::Right,
        "tab" => ClientKeyCode::Tab,
        "up" => ClientKeyCode::Up,
        _ => return None,
    })
}

/// The event a pane receives for `input`, as a key press or as typed text.
pub(crate) fn event(input: Input) -> ClientPaneInputEvent {
    match input {
        Input::Text(text) => ClientPaneInputEvent::TextCommit(text),
        Input::Key { code, control } => ClientPaneInputEvent::Key {
            code,
            modifiers: if control { CONTROL } else { 0 },
            kind: ClientKeyKind::Press,
            repeat_count: 1,
            shifted_codepoint: None,
            generated_text: None,
            tracks_release: false,
            physical_key_id: None,
            windows_record: None,
        },
    }
}
