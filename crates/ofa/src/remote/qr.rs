//! A QR Code encoder for the pairing link: byte mode, error correction level
//! M, versions 1 to 10 (up to 213 bytes), the mask with the lowest penalty.
//! It is plain arithmetic with no dependency, written to ISO/IEC 18004 and
//! checked by decoding its output (see the tests). The link is short, so the
//! larger versions are never needed in practice.

/// Why a text could not be encoded.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum QrError {
    /// More bytes than version 10 holds at level M.
    TooLong { bytes: usize, limit: usize },
}

impl std::fmt::Display for QrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::TooLong { bytes, limit } = self;
        write!(f, "{bytes} bytes do not fit a QR code (at most {limit})")
    }
}

impl std::error::Error for QrError {}

/// A finished code: `size` × `size` modules, `true` for dark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Code {
    modules: Vec<bool>,
    size: usize,
}

impl Code {
    pub(crate) fn size(&self) -> usize {
        self.size
    }

    pub(crate) fn dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules[y * self.size + x]
    }
}

/// Per version, level M: data codewords per block as (blocks, codewords) for
/// the first and second group, and error-correction codewords per block.
struct Layout {
    first: (usize, usize),
    second: (usize, usize),
    ec: usize,
}

const LAYOUTS: [Layout; 10] = [
    Layout {
        first: (1, 16),
        second: (0, 0),
        ec: 10,
    },
    Layout {
        first: (1, 28),
        second: (0, 0),
        ec: 16,
    },
    Layout {
        first: (1, 44),
        second: (0, 0),
        ec: 26,
    },
    Layout {
        first: (2, 32),
        second: (0, 0),
        ec: 18,
    },
    Layout {
        first: (2, 43),
        second: (0, 0),
        ec: 24,
    },
    Layout {
        first: (4, 27),
        second: (0, 0),
        ec: 16,
    },
    Layout {
        first: (4, 31),
        second: (0, 0),
        ec: 18,
    },
    Layout {
        first: (2, 38),
        second: (2, 39),
        ec: 22,
    },
    Layout {
        first: (3, 36),
        second: (2, 37),
        ec: 22,
    },
    Layout {
        first: (4, 43),
        second: (1, 44),
        ec: 26,
    },
];

/// Alignment pattern centers per version (the first is always 6).
const ALIGNMENT: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

impl Layout {
    fn data_codewords(&self) -> usize {
        self.first.0 * self.first.1 + self.second.0 * self.second.1
    }
}

/// The most bytes version 10 holds.
pub(crate) fn capacity() -> usize {
    capacity_of(LAYOUTS.len())
}

fn capacity_of(version: usize) -> usize {
    let bits = LAYOUTS[version - 1].data_codewords() * 8;
    let count_bits = if version < 10 { 8 } else { 16 };
    (bits - 4 - count_bits) / 8
}

/// Encodes `text` at level M, in the smallest version that holds it.
pub(crate) fn encode(text: &str) -> Result<Code, QrError> {
    let data = text.as_bytes();
    let version = (1..=LAYOUTS.len())
        .find(|version| data.len() <= capacity_of(*version))
        .ok_or(QrError::TooLong {
            bytes: data.len(),
            limit: capacity(),
        })?;
    let layout = &LAYOUTS[version - 1];
    let codewords = interleave(&data_codewords(data, version, layout), layout);
    let size = 17 + 4 * version;
    let mut grid = Grid::new(size, version);
    grid.draw_function_patterns();
    grid.place(&codewords);
    let mut best: Option<(u32, Vec<bool>)> = None;
    for mask in 0..8 {
        let mut candidate = grid.clone();
        candidate.apply_mask(mask);
        candidate.draw_format(mask);
        let score = candidate.penalty();
        if best.as_ref().is_none_or(|(lowest, _)| score < *lowest) {
            best = Some((score, candidate.dark));
        }
    }
    let modules = best.map_or_else(Vec::new, |(_, modules)| modules);
    Ok(Code { modules, size })
}

/// The mode, count, data, terminator, and padding, as codewords.
fn data_codewords(data: &[u8], version: usize, layout: &Layout) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut push = |value: usize, count: usize| {
        for shift in (0..count).rev() {
            bits.push(value >> shift & 1 == 1);
        }
    };
    push(0b0100, 4);
    push(data.len(), if version < 10 { 8 } else { 16 });
    for byte in data {
        push(usize::from(*byte), 8);
    }
    let total = layout.data_codewords() * 8;
    let terminator = (total - bits.len()).min(4);
    bits.extend(std::iter::repeat_n(false, terminator));
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }
    let mut codewords: Vec<u8> = bits
        .chunks(8)
        .map(|chunk| chunk.iter().fold(0u8, |acc, bit| acc << 1 | u8::from(*bit)))
        .collect();
    for pad in [0xEC, 0x11].into_iter().cycle() {
        if codewords.len() >= layout.data_codewords() {
            break;
        }
        codewords.push(pad);
    }
    codewords
}

/// Splits into blocks, appends each block's error correction, and
/// interleaves data then correction codewords.
fn interleave(data: &[u8], layout: &Layout) -> Vec<u8> {
    let mut blocks: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    for (count, size) in [layout.first, layout.second] {
        for _ in 0..count {
            blocks.push(&data[at..at + size]);
            at += size;
        }
    }
    let generator = generator_polynomial(layout.ec);
    let corrections: Vec<Vec<u8>> = blocks
        .iter()
        .map(|block| remainder(block, &generator))
        .collect();
    let longest = blocks.iter().map(|block| block.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    for index in 0..longest {
        out.extend(blocks.iter().filter_map(|block| block.get(index)));
    }
    for index in 0..layout.ec {
        out.extend(corrections.iter().map(|correction| correction[index]));
    }
    out
}

/// Multiplication in GF(256) with the QR polynomial x^8+x^4+x^3+x^2+1.
fn multiply(a: u8, b: u8) -> u8 {
    let mut product = 0u8;
    let (mut a, mut b) = (u16::from(a), b);
    while b != 0 {
        if b & 1 == 1 {
            product ^= a as u8;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x11D;
        }
        b >>= 1;
    }
    product
}

/// The coefficients (without the leading 1) of the product of
/// (x - 2^i) for i in 0..degree.
fn generator_polynomial(degree: usize) -> Vec<u8> {
    let mut poly = vec![0u8; degree];
    poly[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for index in 0..degree {
            poly[index] = multiply(poly[index], root);
            if index + 1 < degree {
                poly[index] ^= poly[index + 1];
            }
        }
        root = multiply(root, 2);
    }
    poly
}

/// The error-correction codewords of `data`.
fn remainder(data: &[u8], generator: &[u8]) -> Vec<u8> {
    let mut result = vec![0u8; generator.len()];
    for byte in data {
        let factor = byte ^ result.remove(0);
        result.push(0);
        for (slot, coefficient) in result.iter_mut().zip(generator) {
            *slot ^= multiply(*coefficient, factor);
        }
    }
    result
}

#[derive(Clone)]
struct Grid {
    dark: Vec<bool>,
    /// Modules that are not data: patterns, timing, and format/version areas.
    function: Vec<bool>,
    size: usize,
    version: usize,
}

impl Grid {
    fn new(size: usize, version: usize) -> Self {
        Self {
            dark: vec![false; size * size],
            function: vec![false; size * size],
            size,
            version,
        }
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.function[y * self.size + x] = true;
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    fn draw_function_patterns(&mut self) {
        let size = self.size;
        for index in 0..size {
            self.set(6, index, index % 2 == 0);
            self.set(index, 6, index % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                        continue;
                    }
                    let distance = dx.abs().max(dy.abs());
                    self.set(x as usize, y as usize, distance != 2 && distance != 4);
                }
            }
        }
        let centers = ALIGNMENT[self.version - 1];
        for &cy in centers {
            for &cx in centers {
                let on_finder =
                    (cx == 6 && (cy == 6 || cy == size - 7)) || (cx == size - 7 && cy == 6);
                if on_finder {
                    continue;
                }
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let distance = dx.abs().max(dy.abs());
                        self.set(
                            (cx as i32 + dx) as usize,
                            (cy as i32 + dy) as usize,
                            distance != 1,
                        );
                    }
                }
            }
        }
        // Reserve the format areas; they are written once the mask is known.
        for index in 0..9 {
            self.function[8 * size + index] = true;
            self.function[index * size + 8] = true;
        }
        for index in 0..8 {
            self.function[8 * size + (size - 1 - index)] = true;
            self.function[(size - 1 - index) * size + 8] = true;
        }
        self.set(8, size - 8, true);
        if self.version >= 7 {
            self.draw_version();
        }
    }

    fn draw_version(&mut self) {
        let mut remainder = self.version;
        for _ in 0..12 {
            remainder = (remainder << 1) ^ ((remainder >> 11) * 0x1F25);
        }
        let bits = self.version << 12 | remainder;
        for index in 0..18 {
            let dark = bits >> index & 1 == 1;
            let (a, b) = (index / 3, self.size - 11 + index % 3);
            self.set(a, b, dark);
            self.set(b, a, dark);
        }
    }

    /// Writes the codewords in the zigzag the standard prescribes.
    fn place(&mut self, codewords: &[u8]) {
        let size = self.size as i32;
        let mut bit = 0;
        let total = codewords.len() * 8;
        let mut right = size - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vertical in 0..size {
                for column in 0..2 {
                    let x = (right - column) as usize;
                    let upward = (right + 1) & 2 == 0;
                    let y = if upward {
                        size - 1 - vertical
                    } else {
                        vertical
                    } as usize;
                    if self.function[y * self.size + x] || bit >= total {
                        continue;
                    }
                    let dark = codewords[bit / 8] >> (7 - bit % 8) & 1 == 1;
                    self.dark[y * self.size + x] = dark;
                    bit += 1;
                }
            }
            right -= 2;
        }
    }

    fn apply_mask(&mut self, mask: usize) {
        for y in 0..self.size {
            for x in 0..self.size {
                if self.function[y * self.size + x] {
                    continue;
                }
                let invert = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                if invert {
                    self.dark[y * self.size + x] ^= true;
                }
            }
        }
    }

    /// Level M is 00; the 15-bit word is BCH-protected and masked.
    fn draw_format(&mut self, mask: usize) {
        let data = mask;
        let mut remainder = data;
        for _ in 0..10 {
            remainder = (remainder << 1) ^ ((remainder >> 9) * 0x537);
        }
        let bits = (data << 10 | remainder) ^ 0x5412;
        let bit = |index: usize| bits >> index & 1 == 1;
        let size = self.size;
        for index in 0..=5 {
            self.dark[index * size + 8] = bit(index);
        }
        self.dark[7 * size + 8] = bit(6);
        self.dark[8 * size + 8] = bit(7);
        self.dark[8 * size + 7] = bit(8);
        for index in 9..15 {
            self.dark[8 * size + (14 - index)] = bit(index);
        }
        for index in 0..8 {
            self.dark[8 * size + (size - 1 - index)] = bit(index);
        }
        for index in 8..15 {
            self.dark[(size - 15 + index) * size + 8] = bit(index);
        }
        self.dark[(size - 8) * size + 8] = true;
    }

    /// The four penalty rules of the standard.
    fn penalty(&self) -> u32 {
        let size = self.size;
        let mut score = 0u32;
        for horizontal in [true, false] {
            for outer in 0..size {
                let line: Vec<bool> = (0..size)
                    .map(|inner| {
                        if horizontal {
                            self.get(inner, outer)
                        } else {
                            self.get(outer, inner)
                        }
                    })
                    .collect();
                let mut run = 1;
                for index in 1..size {
                    if line[index] == line[index - 1] {
                        run += 1;
                        if run == 5 {
                            score += 3;
                        } else if run > 5 {
                            score += 1;
                        }
                    } else {
                        run = 1;
                    }
                }
                for window in line.windows(11) {
                    let pattern_a = [
                        true, false, true, true, true, false, true, false, false, false, false,
                    ];
                    let pattern_b = [
                        false, false, false, false, true, false, true, true, true, false, true,
                    ];
                    if window == pattern_a || window == pattern_b {
                        score += 40;
                    }
                }
            }
        }
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                let color = self.get(x, y);
                if color == self.get(x + 1, y)
                    && color == self.get(x, y + 1)
                    && color == self.get(x + 1, y + 1)
                {
                    score += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|dark| **dark).count();
        let percent = dark * 100 / (size * size);
        let deviation = percent.abs_diff(50) / 5;
        score + u32::try_from(deviation * 10).unwrap_or(u32::MAX)
    }
}
