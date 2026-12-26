//! Where the grid's tiles sit, from the page's width and the faces' sizes.
//! Drawing and the refresh both read it, so the tiles read are the ones on
//! screen.
use std::ops::Range;

/// The narrowest a tile gets before the grid drops a column.
pub(super) const MIN_TILE: f32 = 340.;
/// Between tiles, both ways.
pub(super) const GAP: f32 = 8.;
/// Around the page's content.
pub(super) const PAD: f32 = 16.;
/// Inside a tile, around its text.
pub(super) const TILE_PAD: f32 = 10.;
/// The screen rows a tile shows at most.
pub(super) const TILE_ROWS: usize = 14;
/// Between a tile's labels and its screen rows.
pub(super) const LABEL_GAP: f32 = 6.;
/// The terminal face's share in a tile.
pub(super) const MONO_SCALE: f32 = 0.85;

/// The heights a page is laid out with, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Metrics {
    /// One line of the interface face.
    pub(super) label: f32,
    /// One screen row in a tile.
    pub(super) row: f32,
}

impl Metrics {
    pub(super) fn new(ui_size: f32, mono_size: f32) -> Self {
        Self {
            label: (ui_size * 1.4).ceil(),
            row: (mono_size * MONO_SCALE * 1.3).ceil(),
        }
    }

    /// The page's title line.
    pub(super) fn header(&self) -> f32 {
        self.label + 8.
    }

    /// Every tile is this tall, whatever it shows, so rows line up.
    pub(super) fn tile(&self) -> f32 {
        2. * TILE_PAD + 2. * self.label + LABEL_GAP + TILE_ROWS as f32 * self.row
    }

    /// Where the first row of tiles starts in the scrolled content.
    fn top(&self) -> f32 {
        PAD + self.header() + GAP
    }

    fn pitch(&self) -> f32 {
        self.tile() + GAP
    }
}

/// How many tiles fit side by side in a page `width` wide; one at least.
pub(super) fn columns(width: f32) -> usize {
    let inner = (width - 2. * PAD).max(0.);
    (((inner + GAP) / (MIN_TILE + GAP)).floor() as usize).max(1)
}

/// The tiles of `count` on screen with the content scrolled down by `top`
/// in a viewport `height` tall, with one more row either side.
pub(super) fn visible(
    count: usize,
    columns: usize,
    metrics: Metrics,
    top: f32,
    height: f32,
) -> Range<usize> {
    if count == 0 || height <= 0. {
        return 0..0;
    }
    let columns = columns.max(1);
    let rows = count.div_ceil(columns);
    let row_at = |y: f32| ((y - metrics.top()) / metrics.pitch()).floor();
    let first = (row_at(top) - 1.).max(0.) as usize;
    let last = ((row_at(top + height) + 1.).max(0.) as usize).min(rows - 1);
    if first > last {
        return 0..0;
    }
    first * columns..((last + 1) * columns).min(count)
}

/// How far to scroll so tile `index` is wholly on screen, or `None` when it
/// already is.
pub(super) fn reveal(
    index: usize,
    columns: usize,
    metrics: Metrics,
    top: f32,
    height: f32,
) -> Option<f32> {
    let row = index / columns.max(1);
    let start = metrics.top() + row as f32 * metrics.pitch();
    let end = start + metrics.tile();
    if start < top {
        Some((start - GAP).max(0.))
    } else if end > top + height {
        Some((end + GAP - height).max(0.))
    } else {
        None
    }
}

/// A key that moves the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

impl Step {
    pub(super) fn of(key: &str) -> Option<Self> {
        Some(match key {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            "home" => Self::Home,
            "end" => Self::End,
            _ => return None,
        })
    }
}

/// Where `step` takes the selection at `from` among `count` tiles. With
/// nothing selected, any step starts at the first tile, End at the last.
pub(super) fn step(from: Option<usize>, count: usize, columns: usize, step: Step) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let columns = columns.max(1);
    let Some(from) = from.filter(|from| *from <= last) else {
        return Some(if step == Step::End { last } else { 0 });
    };
    Some(match step {
        Step::Left => from.saturating_sub(1),
        Step::Right => (from + 1).min(last),
        Step::Up => from.checked_sub(columns).unwrap_or(from),
        Step::Down => {
            let below = from + columns;
            if below <= last { below } else { from }
        }
        Step::Home => 0,
        Step::End => last,
    })
}
