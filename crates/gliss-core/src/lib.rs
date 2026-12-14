//! Shared capture and input contracts. Pixels are tightly packed, opaque RGBA8.
use serde::{Deserialize, Serialize};

pub const MAX_PIXELS: usize = 16_777_216;
pub const MAX_CLIPBOARD: usize = 1_048_576;

/// Text that came from outside the process, made safe for one line of a log.
///
/// Control characters and the Unicode line separators are written as escapes,
/// so the text cannot start a line of its own or drive a terminal, and at
/// most `limit` characters of it are kept.
pub fn printable(text: &str, limit: usize) -> String {
    let mut safe = String::new();
    for (index, character) in text.chars().enumerate() {
        if index == limit {
            safe.push_str("...");
            break;
        }
        if character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') {
            safe.extend(character.escape_default());
        } else {
            safe.push(character);
        }
    }
    safe
}

#[cfg(test)]
mod tests {
    use super::{Damage, printable};

    #[test]
    fn printable_text_stays_on_its_line_and_within_its_limit() {
        assert_eq!(printable("bad password", 256), "bad password");
        assert_eq!(
            printable("caf\u{e9} \u{65e5}\u{672c}", 256),
            "caf\u{e9} \u{65e5}\u{672c}"
        );
        assert_eq!(
            printable("a\r\nb\tc\u{0}\u{1b}[31m\u{7f}\u{85}\u{2028}\u{2029}", 256),
            r"a\r\nb\tc\u{0}\u{1b}[31m\u{7f}\u{85}\u{2028}\u{2029}"
        );
        // The limit counts characters of the input, and says when it cut.
        assert_eq!(printable("abcdef", 6), "abcdef");
        assert_eq!(printable("abcdefg", 6), "abcdef...");
        assert_eq!(printable(&"\n".repeat(1000), 4), r"\n\n\n\n...");
        assert_eq!(printable("", 0), "");
    }

    #[test]
    fn damage_spans_match_a_tile_grid_across_word_and_row_boundaries() {
        for (width, height, tile_height) in [
            (1u16, 1u16, 16usize),
            (1920, 1080, 16),
            (1920, 1089, 64),
            (4096, 512, 16),
            (4097, 491, 16),
            (3839, 2159, 64),
            (65535, 32, 16),
        ] {
            let cols = usize::from(width).div_ceil(64);
            let rows = usize::from(height).div_ceil(tile_height);
            let mut expected = vec![false; cols * rows];
            let mut combined = Damage::empty(width, height);
            for (x, y, w, h) in [
                (0, 0, 1, 1),
                (width - 1, height - 1, 100, 100),
                (62, 15, 5, 2),
                (256, 32, 513, 25),
                (0, 96, u16::MAX, 1),
                (4032, 0, 65, 1),
                (0, 0, u16::MAX, u16::MAX),
            ] {
                let mut part = Damage::empty(width, height);
                part.mark_rect(x, y, w, h);
                combined.union_with(&part);
                if x >= width || y >= height {
                    continue;
                }
                let right = x.saturating_add(w).min(width);
                let bottom = y.saturating_add(h).min(height);
                for row in usize::from(y) / tile_height..usize::from(bottom).div_ceil(tile_height) {
                    for col in usize::from(x) / 64..usize::from(right).div_ceil(64) {
                        expected[row * cols + col] = true;
                    }
                }
                let mut actual = vec![false; cols * rows];
                combined.for_each_span(|x, y, w, h| {
                    assert_eq!((x % 64, y % tile_height), (0, 0));
                    assert_eq!(h, tile_height.min(usize::from(height) - y));
                    assert!(w > 0 && x + w <= usize::from(width));
                    assert!(w.is_multiple_of(64) || x + w == usize::from(width));
                    for col in x / 64..(x + w).div_ceil(64) {
                        let bit = &mut actual[y / tile_height * cols + col];
                        assert!(!*bit);
                        *bit = true;
                    }
                });
                assert_eq!(actual, expected, "{width}x{height} at {x},{y}");
            }
        }
    }

    #[test]
    fn damage_tracks_multi_word_spans_clamps_bounds_and_handles_oversize_fallback() {
        // 3840x2160 = 60x34 = 2040 tiles, spanning multiple 64-bit bitset words.
        let mut d = Damage::empty(3840, 2160);
        assert!(!d.is_full());
        // Zero and out-of-bounds rectangles leave damage empty.
        d.mark_rect(100, 100, 0, 50);
        d.mark_rect(100, 100, 50, 0);
        d.mark_rect(3840, 0, 10, 10);
        d.mark_rect(0, 2160, 10, 10);
        let mut spans = Vec::new();
        d.for_each_span(|x, y, w, h| spans.push((x, y, w, h)));
        assert!(spans.is_empty());

        // Mark disjoint rectangles across 64-bit word boundaries and right/bottom edges.
        d.mark_rect(60, 0, 80, 10); // tiles (0..=2, 0) -> x=0..192, y=0..64
        d.mark_rect(3800, 2100, 100, 100); // clamped to (3776..3840, 2048..2160)
        d.for_each_span(|x, y, w, h| spans.push((x, y, w, h)));
        assert_eq!(
            spans,
            vec![(0, 0, 192, 64), (3776, 2048, 64, 64), (3776, 2112, 64, 48)]
        );

        // Union with same dimensions merges spans; mismatched dimensions falls back to full.
        let mut other = Damage::empty(3840, 2160);
        other.mark_rect(192, 0, 10, 10); // adjacent tile (3, 0) merges into x=0..256
        d.union_with(&other);
        spans.clear();
        d.for_each_span(|x, y, w, h| spans.push((x, y, w, h)));
        assert_eq!(spans[0], (0, 0, 256, 64));

        d.union_with(&Damage::empty(1920, 1080));
        assert!(d.is_full());
        assert_eq!(d.dimensions(), (1920, 1080));

        // Portrait 2160x3840 fits inside DAMAGE_MAX_TILES cleanly.
        let mut portrait = Damage::empty(2160, 3840);
        assert!(!portrait.is_full());
        portrait.mark_rect(2100, 3800, 60, 40);
        spans.clear();
        portrait.for_each_span(|x, y, w, h| spans.push((x, y, w, h)));
        assert_eq!(spans, vec![(2048, 3776, 112, 64)]);

        // Oversize (> DAMAGE_MAX_TILES) falls back to full damage safely.
        let oversize = Damage::empty(4096, 4096);
        assert!(oversize.is_full());
        spans.clear();
        oversize.for_each_span(|x, y, w, h| spans.push((x, y, w, h)));
        assert_eq!(spans, vec![(0, 0, 4096, 4096)]);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

impl Frame {
    pub fn new(width: u16, height: u16) -> Option<Self> {
        let count = usize::from(width) * usize::from(height);
        if count == 0 || count > MAX_PIXELS {
            return None;
        }
        let mut pixels = vec![0; count * 4];
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn is_valid(&self) -> bool {
        let count = usize::from(self.width) * usize::from(self.height);
        count > 0 && count <= MAX_PIXELS && self.pixels.len() == count * 4
    }
}

/// Tile width and maximum height in pixels for [`Damage`] tracking.
///
/// 64 is a multiple of both YUV420 2x2 chroma blocks and 16-pixel AVX2 rows,
/// and 60x34 = 2040 tiles fit in 32 u64 words (256 bytes) for both 3840x2160
/// and 2160x3840 displays with zero heap allocation.
pub const DAMAGE_TILE: usize = 64;
const DAMAGE_WORDS: usize = 32;
const DAMAGE_MAX_TILES: usize = DAMAGE_WORDS * 64;

/// Compact tile-level dirty region for a framebuffer.
///
/// Tiles are 64 pixels wide and 16 pixels high when that grid fits in
/// 2048 bits. Larger displays use 64-pixel rows or full-frame damage.
/// Use the dimensions returned by [`Damage::for_each_span`] for each span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    width: u16,
    height: u16,
    tiles_x: u16,
    tiles_y: u16,
    row_shift: u8,
    full: bool,
    bits: [u64; DAMAGE_WORDS],
}

impl Damage {
    pub fn empty(width: u16, height: u16) -> Self {
        let tiles_x = width.div_ceil(DAMAGE_TILE as u16);
        // Short rows keep small edits and horizontal strips from dirtying
        // 64 scanlines. At 1080p the finer grid uses 30 * 68 = 2040 bits.
        let row_shift =
            if usize::from(tiles_x) * usize::from(height.div_ceil(16)) <= DAMAGE_MAX_TILES {
                4
            } else {
                6
            };
        let tiles_y = height.div_ceil(1 << row_shift);
        let full = usize::from(tiles_x) * usize::from(tiles_y) > DAMAGE_MAX_TILES;
        Self {
            width,
            height,
            tiles_x,
            tiles_y,
            row_shift,
            full,
            bits: [0; DAMAGE_WORDS],
        }
    }

    pub fn full(width: u16, height: u16) -> Self {
        let mut damage = Self::empty(width, height);
        damage.full = true;
        damage
    }

    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn dimensions(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    pub fn mark_rect(&mut self, x: u16, y: u16, width: u16, height: u16) {
        if self.full || width == 0 || height == 0 || x >= self.width || y >= self.height {
            return;
        }
        let total = usize::from(self.tiles_x) * usize::from(self.tiles_y);
        if total == 0 || total > DAMAGE_MAX_TILES {
            self.full = true;
            return;
        }
        let x0 = usize::from(x) / DAMAGE_TILE;
        let y0 = usize::from(y) >> self.row_shift;
        let x1 = (usize::from(x) + usize::from(width) - 1) / DAMAGE_TILE;
        let y1 = (usize::from(y) + usize::from(height) - 1) >> self.row_shift;
        let max_tx = usize::from(self.tiles_x).saturating_sub(1);
        let max_ty = usize::from(self.tiles_y).saturating_sub(1);
        let x1 = x1.min(max_tx);
        let y1 = y1.min(max_ty);
        if x0 > x1 || y0 > y1 {
            return;
        }
        let stride = usize::from(self.tiles_x);
        for ty in y0..=y1 {
            let row_base = ty * stride;
            let mut idx = row_base + x0;
            let end = row_base + x1 + 1;
            while idx < end {
                let word = idx / 64;
                let bit = idx % 64;
                let count = (end - idx).min(64 - bit);
                let mask = if count == 64 {
                    u64::MAX
                } else {
                    ((1u64 << count) - 1) << bit
                };
                self.bits[word] |= mask;
                idx += count;
            }
        }
    }

    pub fn union_with(&mut self, other: &Self) {
        if (self.width, self.height) != (other.width, other.height) {
            *self = Self::full(other.width, other.height);
            return;
        }
        if self.full || other.full {
            self.full = true;
            return;
        }
        for (dst, src) in self.bits.iter_mut().zip(other.bits.iter()) {
            *dst |= *src;
        }
    }

    /// Calls `f(x, y, width, height)` for disjoint pixel spans covering every
    /// dirty tile. Starts are aligned to the grid (64 pixels horizontally,
    /// 16 or 64 vertically). Ends are clipped to the framebuffer.
    pub fn for_each_span(&self, mut f: impl FnMut(usize, usize, usize, usize)) {
        let w = usize::from(self.width);
        let h = usize::from(self.height);
        if w == 0 || h == 0 {
            return;
        }
        if self.full || usize::from(self.tiles_x) * usize::from(self.tiles_y) > DAMAGE_MAX_TILES {
            f(0, 0, w, h);
            return;
        }
        let tx_count = usize::from(self.tiles_x);
        let ty_count = usize::from(self.tiles_y);
        for ty in 0..ty_count {
            let y0 = ty << self.row_shift;
            let y1 = ((ty + 1) << self.row_shift).min(h);
            let row_base = ty * tx_count;
            if tx_count <= 64 {
                // A row can straddle two words. Mask off the next row before
                // extracting runs of adjacent dirty tiles.
                let word = row_base / 64;
                let offset = row_base % 64;
                let mut row = self.bits[word] >> offset;
                if offset + tx_count > 64 {
                    row |= self.bits[word + 1] << (64 - offset);
                }
                row &= u64::MAX >> (64 - tx_count);
                while row != 0 {
                    let start = row.trailing_zeros();
                    let len = (row >> start).trailing_ones();
                    let x0 = start as usize * DAMAGE_TILE;
                    let x1 = ((start + len) as usize * DAMAGE_TILE).min(w);
                    f(x0, y0, x1 - x0, y1 - y0);
                    // Adding the lowest set bit carries through its whole run.
                    row &= row.wrapping_add(1 << start);
                }
                continue;
            }
            let mut tx = 0;
            while tx < tx_count {
                let idx = row_base + tx;
                if (self.bits[idx / 64] >> (idx % 64)) & 1 == 0 {
                    tx += 1;
                    continue;
                }
                let start_tx = tx;
                tx += 1;
                while tx < tx_count {
                    let next_idx = row_base + tx;
                    if (self.bits[next_idx / 64] >> (next_idx % 64)) & 1 == 0 {
                        break;
                    }
                    tx += 1;
                }
                let x0 = start_tx * DAMAGE_TILE;
                let x1 = (tx * DAMAGE_TILE).min(w);
                f(x0, y0, x1 - x0, y1 - y0);
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Input {
    Key {
        keysym: u32,
        down: bool,
        #[serde(default)]
        id: u32,
    },
    Pointer {
        x: u16,
        y: u16,
        buttons: u8,
        #[serde(default)]
        id: u32,
    },
    Clipboard {
        text: String,
        #[serde(default)]
        id: u32,
    },
    Resize {
        width: u16,
        height: u16,
        #[serde(default)]
        id: u32,
    },
}

impl Input {
    pub fn id(&self) -> u32 {
        match self {
            Self::Key { id, .. }
            | Self::Pointer { id, .. }
            | Self::Clipboard { id, .. }
            | Self::Resize { id, .. } => *id,
        }
    }
}
