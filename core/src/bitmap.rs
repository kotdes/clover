use alloc::vec::Vec;
use unicode_linebreak::{BreakOpportunity, linebreaks};

use crate::text::{Raster, Shaped, ShapedGlyph};

pub const MAGIC: &[u8; 4] = b"CBF1";
const HEADER: usize = 28;
const MAP: usize = 8;
const GLYPH: usize = 12;

#[derive(Clone, Copy)]
pub struct BitmapFont<'a> {
    pub line_height: u16,
    pub base_line: i16,
    map: &'a [u8],
    glyphs: &'a [u8],
    kerning: &'a [u8],
    right_classes: usize,
    kern_scale: i32,
    bitmaps: &'a [u8],
    bits: usize,
}

struct Glyph {
    offset: usize,
    advance: u16,
    width: u8,
    height: u8,
    x: i8,
    y: i8,
    left_class: u8,
    right_class: u8,
}

fn read_u16(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn read_u32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

impl<'a> BitmapFont<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < HEADER || &data[..4] != MAGIC {
            return None;
        }
        let glyph_count = read_u32(data, 8) as usize;
        let map_count = read_u32(data, 12) as usize;
        let left_classes = usize::from(read_u16(data, 16));
        let right_classes = usize::from(read_u16(data, 18));
        let bits = usize::from(read_u16(data, 22));
        if bits != 2 && bits != 4 {
            return None;
        }
        let mut rest = &data[HEADER..];
        let mut take = |length: usize| {
            let (part, after) = rest.split_at_checked(length)?;
            rest = after;
            Some(part)
        };
        Some(Self {
            line_height: read_u16(data, 4),
            base_line: read_u16(data, 6) as i16,
            map: take(map_count.checked_mul(MAP)?)?,
            glyphs: take(glyph_count.checked_mul(GLYPH)?)?,
            kerning: take(left_classes * right_classes)?,
            right_classes,
            kern_scale: i32::from(read_u16(data, 20)),
            bitmaps: take(read_u32(data, 24) as usize)?,
            bits,
        })
    }

    pub fn find(&self, ch: char) -> Option<u32> {
        let (mut low, mut high) = (0, self.map.len() / MAP);
        while low < high {
            let middle = (low + high) / 2;
            match read_u32(self.map, middle * MAP).cmp(&(ch as u32)) {
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => return Some(read_u32(self.map, middle * MAP + 4)),
            }
        }
        None
    }

    fn glyph(&self, id: u32) -> Option<Glyph> {
        let at = (id as usize).checked_mul(GLYPH)?;
        let record = self.glyphs.get(at..at + GLYPH)?;
        Some(Glyph {
            offset: read_u32(record, 0) as usize,
            advance: read_u16(record, 4),
            width: record[6],
            height: record[7],
            x: record[8] as i8,
            y: record[9] as i8,
            left_class: record[10],
            right_class: record[11],
        })
    }

    /// The advance in whole pixels of `id` when `next` follows it in the same font.
    fn advance(&self, id: u32, next: Option<u32>) -> i32 {
        let Some(glyph) = self.glyph(id) else {
            return 0;
        };
        let mut kern = 0;
        if let Some(next) = next.and_then(|next| self.glyph(next)) {
            let (left, right) = (usize::from(glyph.left_class), usize::from(next.right_class));
            if left > 0 && right > 0 {
                let at = (left - 1) * self.right_classes + (right - 1);
                let value = self.kerning.get(at).map_or(0, |byte| i32::from(*byte as i8));
                kern = (value * self.kern_scale) >> 4;
            }
        }
        (i32::from(glyph.advance) + kern + 8) >> 4
    }

    pub fn raster(&self, id: u32) -> Option<Raster> {
        let glyph = self.glyph(id)?;
        let (width, height) = (u32::from(glyph.width), u32::from(glyph.height));
        let pixels = (width * height) as usize;
        if pixels == 0 {
            return None;
        }
        let per_byte = 8 / self.bits;
        let packed = self.bitmaps.get(glyph.offset..glyph.offset + pixels.div_ceil(per_byte))?;
        let top = (1u8 << self.bits) - 1;
        let data = (0..pixels)
            .map(|at| {
                let shift = 8 - self.bits * (at % per_byte + 1);
                ((packed[at / per_byte] >> shift) & top) * (255 / top)
            })
            .collect();
        Some(Raster {
            left: i32::from(glyph.x),
            top: i32::from(glyph.height) + i32::from(glyph.y),
            width,
            height,
            colour: false,
            data,
        })
    }
}

/// Lays `text` out from left to right. Each character comes from the first font of `chain` that has it, and the
/// line metrics come from the first font.
pub fn shape(chain: &[(u32, BitmapFont<'_>)], text: &str) -> Option<Shaped> {
    let (primary_id, primary) = *chain.first()?;
    let mut found: Vec<(u32, usize, u32)> = Vec::new();
    for (offset, ch) in text.char_indices() {
        let (index, glyph) = chain
            .iter()
            .enumerate()
            .find_map(|(index, (_, font))| font.find(ch).map(|glyph| (index, glyph)))
            .unwrap_or((0, 0));
        found.push((glyph, index, offset as u32));
    }
    let glyphs: Vec<ShapedGlyph> = found
        .iter()
        .enumerate()
        .map(|(position, &(glyph, index, cluster))| {
            let next = found
                .get(position + 1)
                .filter(|next| next.1 == index)
                .map(|next| next.0);
            let (font_id, font) = chain.get(index).copied().unwrap_or((primary_id, primary));
            ShapedGlyph {
                glyph,
                cluster,
                x_advance: font.advance(glyph, next) as f32,
                x_offset: 0.0,
                y_offset: 0.0,
                font: font_id,
                level: 0,
            }
        })
        .collect();
    let mut breaks = Vec::new();
    let mut hard = Vec::new();
    for (offset, kind) in linebreaks(text) {
        if offset < text.len() {
            breaks.push(offset as u32);
            if kind == BreakOpportunity::Mandatory {
                hard.push(offset as u32);
            }
        }
    }
    Some(Shaped {
        width: glyphs.iter().map(|glyph| glyph.x_advance).sum(),
        glyphs,
        breaks,
        hard,
        ascent: f32::from(primary.line_height) - f32::from(primary.base_line),
        descent: f32::from(primary.base_line),
        line_gap: 0.0,
        base_level: 0,
    })
}
