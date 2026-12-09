use alloc::{format, string::String, vec, vec::Vec};
use core::ops::Range;

pub use rustybuzz::{Face, Language};
use rustybuzz::{Direction, Feature, UnicodeBuffer, ttf_parser::Tag};
pub use swash::{CacheKey, FontRef, scale::ScaleContext};
use swash::{
    scale::{Render, Source, StrikeWith, image::Content},
    zeno::{Format, Vector},
};
use unicode_bidi::{BidiInfo, Level};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_linebreak::{BreakOpportunity, linebreaks};

const SIZE_STEPS: f32 = 16.0;

#[derive(Clone, Copy)]
pub struct ShapedGlyph {
    pub glyph: u32,
    pub cluster: u32,
    pub x_advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    pub font: u32,
    pub level: u32,
}

pub struct Shaped {
    pub glyphs: Vec<ShapedGlyph>,
    pub breaks: Vec<u32>,
    pub hard: Vec<u32>,
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub width: f32,
    pub base_level: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Paragraph {
    #[default]
    Auto,
    LeftToRight,
    RightToLeft,
}

#[derive(Default)]
pub struct ShapeOptions {
    pub direction: Paragraph,
    pub features: Vec<Feature>,
    pub fallbacks: Vec<u32>,
    pub language: Option<rustybuzz::Language>,
}

pub fn feature(name: &str, value: u32) -> Option<Feature> {
    let bytes: [u8; 4] = name.as_bytes().try_into().ok()?;
    Some(Feature::new(Tag::from_bytes(&bytes), value, ..))
}

impl Shaped {
    pub fn glyph_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.glyphs.len() * 28);
        for glyph in &self.glyphs {
            bytes.extend_from_slice(&glyph.glyph.to_le_bytes());
            bytes.extend_from_slice(&glyph.cluster.to_le_bytes());
            bytes.extend_from_slice(&glyph.x_advance.to_le_bytes());
            bytes.extend_from_slice(&glyph.x_offset.to_le_bytes());
            bytes.extend_from_slice(&glyph.y_offset.to_le_bytes());
            bytes.extend_from_slice(&glyph.font.to_le_bytes());
            bytes.extend_from_slice(&glyph.level.to_le_bytes());
        }
        bytes
    }
}

fn inherits(ch: char) -> bool {
    matches!(
        ch,
        '\u{200C}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}'
            | '\u{1F3FB}'..='\u{1F3FF}'
    ) || matches!(
        get_general_category(ch),
        GeneralCategory::NonspacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::SpacingMark
    )
}

struct Segment {
    range: Range<usize>,
    font: u32,
    level: u8,
}

fn itemise<'f>(
    face: &impl Fn(u32) -> Option<&'f Face<'static>>,
    chain: &[u32],
    text: &str,
    levels: &[Level],
) -> Vec<Segment> {
    let covers = |id: u32, ch: char| face(id).is_some_and(|found| found.glyph_index(ch).is_some());
    let mut segments: Vec<Segment> = Vec::new();
    let mut after_joiner = false;
    for (offset, ch) in text.char_indices() {
        let level = levels.get(offset).map_or(0, |level| level.number());
        let sticky = (inherits(ch) || after_joiner) && !segments.is_empty();
        let emoji_requested = text[offset + ch.len_utf8()..].starts_with('\u{FE0F}');
        let font = if sticky {
            segments.last().map_or(chain[0], |segment| segment.font)
        } else if emoji_requested {
            chain
                .iter()
                .copied()
                .skip(1)
                .find(|id| covers(*id, ch))
                .or_else(|| chain.iter().copied().find(|id| covers(*id, ch)))
                .unwrap_or(chain[0])
        } else {
            chain
                .iter()
                .copied()
                .find(|id| covers(*id, ch))
                .unwrap_or(chain[0])
        };
        after_joiner = ch == '\u{200D}';
        let end = offset + ch.len_utf8();
        match segments.last_mut() {
            Some(last) if last.font == font && last.level == level => last.range.end = end,
            _ => segments.push(Segment {
                range: offset..end,
                font,
                level,
            }),
        }
    }
    segments
}

pub fn shape<'f>(
    face: impl Fn(u32) -> Option<&'f Face<'static>>,
    primary: u32,
    size: f32,
    text: &str,
    options: &ShapeOptions,
) -> Result<Shaped, String> {
    let lead = face(primary)
        .ok_or_else(|| format!("there is no font with id {primary}"))?;
    let mut chain = vec![primary];
    for id in &options.fallbacks {
        if face(*id).is_none() {
            return Err(format!("there is no font with id {id}"));
        }
        chain.push(*id);
    }
    let lead_scale = size / lead.units_per_em() as f32;

    let mut glyphs: Vec<ShapedGlyph> = Vec::new();
    let mut base_level = 0;
    if !text.is_empty() {
        let direction = match options.direction {
            Paragraph::Auto => None,
            Paragraph::LeftToRight => Some(Level::ltr()),
            Paragraph::RightToLeft => Some(Level::rtl()),
        };
        let info = BidiInfo::new(text, direction);
        if let Some(paragraph) = info.paragraphs.first() {
            base_level = u32::from(paragraph.level.number());
        }
        for segment in itemise(&face, &chain, text, &info.levels) {
            let Some(font) = face(segment.font) else {
                continue;
            };
            let scale = size / font.units_per_em() as f32;
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(&text[segment.range.clone()]);
            let right_to_left = segment.level % 2 == 1;
            buffer.set_direction(if right_to_left {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            if let Some(language) = &options.language {
                buffer.set_language(language.clone());
            }
            buffer.guess_segment_properties();
            let output = rustybuzz::shape(font, &options.features, buffer);
            let mut run: Vec<ShapedGlyph> = output
                .glyph_infos()
                .iter()
                .zip(output.glyph_positions().iter())
                .map(|(info, position)| ShapedGlyph {
                    glyph: info.glyph_id,
                    cluster: info.cluster + segment.range.start as u32,
                    x_advance: position.x_advance as f32 * scale,
                    x_offset: position.x_offset as f32 * scale,
                    y_offset: position.y_offset as f32 * scale,
                    font: segment.font,
                    level: u32::from(segment.level),
                })
                .collect();
            if right_to_left {
                run.reverse();
            }
            glyphs.extend(run);
        }
    }

    let width = glyphs.iter().map(|glyph| glyph.x_advance).sum();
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

    Ok(Shaped {
        glyphs,
        breaks,
        hard,
        ascent: lead.ascender() as f32 * lead_scale,
        descent: -(lead.descender() as f32) * lead_scale,
        line_gap: lead.line_gap() as f32 * lead_scale,
        width,
        base_level,
    })
}

pub struct Raster {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub colour: bool,
    pub data: Vec<u8>,
}

pub fn quantise(size: f32) -> u32 {
    libm::roundf(size * SIZE_STEPS) as u32
}

fn premultiply(data: &mut [u8]) {
    for pixel in data.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        pixel[0] = ((u32::from(pixel[0]) * alpha + 127) / 255) as u8;
        pixel[1] = ((u32::from(pixel[1]) * alpha + 127) / 255) as u8;
        pixel[2] = ((u32::from(pixel[2]) * alpha + 127) / 255) as u8;
    }
}

pub fn rasterise(
    context: &mut ScaleContext,
    font: FontRef<'_>,
    variations: &[([u8; 4], f32)],
    glyph: u32,
    size: u32,
    sub: u8,
) -> Option<Raster> {
    let size = size as f32 / SIZE_STEPS;
    let id = u16::try_from(glyph).ok()?;
    let mut scaler = context
        .builder(font)
        .size(size)
        .hint(false)
        .variations(variations.iter())
        .build();
    let mut image = Render::new(&[
        Source::ColorOutline(0),
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::Outline,
    ])
    .format(Format::Alpha)
    .offset(Vector::new(
        f32::from(sub & 3) / 4.0,
        -f32::from((sub >> 2) & 3) / 4.0,
    ))
    .render(&mut scaler, id)?;
    let placement = image.placement;
    if placement.width == 0 || placement.height == 0 {
        return None;
    }
    let colour = image.content == Content::Color;
    if colour {
        premultiply(&mut image.data);
    }
    Some(Raster {
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
        colour,
        data: image.data,
    })
}
