use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustybuzz::{Direction, Face, Feature, UnicodeBuffer, Variation, ttf_parser::Tag};
use unicode_bidi::{BidiInfo, Level};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_linebreak::{BreakOpportunity, linebreaks};

pub struct Font {
    pub face: Face<'static>,
    _data: Arc<[u8]>,
    pub units_per_em: f32,
    swash_offset: u32,
    swash_key: swash::CacheKey,
    pub variations: Vec<([u8; 4], f32)>,
}

impl Font {
    pub fn swash(&self) -> swash::FontRef<'_> {
        swash::FontRef {
            data: &self._data,
            offset: self.swash_offset,
            key: self.swash_key,
        }
    }
}

pub const ICON_BASE: u32 = 0x4000_0000;

#[derive(Default)]
pub struct Fonts {
    icons: Vec<resvg::usvg::Tree>,
    fonts: Vec<Font>,
    by_key: HashMap<String, u32>,
    file_data: HashMap<PathBuf, Arc<[u8]>>,
    database: Option<fontdb::Database>,
}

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

fn read_font_file(
    cache: &mut HashMap<PathBuf, Arc<[u8]>>,
    path: &Path,
) -> Result<Arc<[u8]>, String> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Some(existing) = cache.get(&canonical) {
        return Ok(Arc::clone(existing));
    }
    let bytes = std::fs::read(path)
        .map_err(|err| format!("cannot open font {}: {err}", path.display()))?;
    let arc: Arc<[u8]> = Arc::from(bytes.into_boxed_slice());
    cache.insert(canonical, Arc::clone(&arc));
    Ok(arc)
}

fn variation_key(variations: &[([u8; 4], f32)]) -> String {
    variations
        .iter()
        .map(|(tag, value)| format!("{}={value}", String::from_utf8_lossy(tag)))
        .collect::<Vec<_>>()
        .join(",")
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

impl Fonts {
    fn insert(
        &mut self,
        key: String,
        data: Arc<[u8]>,
        index: u32,
        variations: Vec<([u8; 4], f32)>,
    ) -> Result<u32, String> {
        if let Some(id) = self.by_key.get(&key) {
            return Ok(*id);
        }
        let slice: &'static [u8] = unsafe { std::slice::from_raw_parts(data.as_ptr(), data.len()) };
        let mut face = Face::from_slice(slice, index)
            .ok_or_else(|| format!("{key} is not a font that can be shaped"))?;
        let swash = swash::FontRef::from_index(slice, index as usize)
            .ok_or_else(|| format!("{key} is not a font that can be drawn"))?;
        let upem = face.units_per_em();
        if upem == 0 {
            return Err(format!("{key} has zero units per em"));
        }
        if !variations.is_empty() {
            let settings: Vec<Variation> = variations
                .iter()
                .map(|(tag, value)| Variation {
                    tag: Tag::from_bytes(tag),
                    value: *value,
                })
                .collect();
            face.set_variations(&settings);
        }
        let units_per_em = upem as f32;
        let id = self.fonts.len() as u32;
        self.fonts.push(Font {
            face,
            _data: data,
            units_per_em,
            swash_offset: swash.offset,
            swash_key: swash.key,
            variations,
        });
        self.by_key.insert(key, id);
        Ok(id)
    }

    pub fn load_file(
        &mut self,
        path: &Path,
        index: u32,
        variations: Vec<([u8; 4], f32)>,
    ) -> Result<u32, String> {
        let canonical = path
            .canonicalize()
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .into_owned();
        let key = format!("file:{canonical}:{index}:{}", variation_key(&variations));
        if let Some(id) = self.by_key.get(&key) {
            return Ok(*id);
        }
        let data = read_font_file(&mut self.file_data, path)?;
        self.insert(key, data, index, variations)
    }

    pub fn load_family(
        &mut self,
        family: &str,
        weight: u16,
        italic: bool,
        variations: Vec<([u8; 4], f32)>,
    ) -> Result<u32, String> {
        let key = format!(
            "family:{family}:{weight}:{italic}:{}",
            variation_key(&variations)
        );
        if let Some(id) = self.by_key.get(&key) {
            return Ok(*id);
        }
        let database = self.database.get_or_insert_with(|| {
            let mut database = fontdb::Database::new();
            database.load_system_fonts();
            database
        });
        let name = match family {
            "sans-serif" => fontdb::Family::SansSerif,
            "serif" => fontdb::Family::Serif,
            "monospace" => fontdb::Family::Monospace,
            "cursive" => fontdb::Family::Cursive,
            "fantasy" => fontdb::Family::Fantasy,
            other => fontdb::Family::Name(other),
        };
        let found = database
            .query(&fontdb::Query {
                families: &[name],
                weight: fontdb::Weight(weight),
                stretch: fontdb::Stretch::Normal,
                style: if italic {
                    fontdb::Style::Italic
                } else {
                    fontdb::Style::Normal
                },
            })
            .ok_or_else(|| format!("there is no installed font family \"{family}\""))?;
        let info = database
            .face(found)
            .ok_or_else(|| format!("the font family \"{family}\" could not be read"))?;
        let index = info.index;
        let data: Arc<[u8]> = match &info.source {
            fontdb::Source::File(path) => {
                let path = path.clone();
                read_font_file(&mut self.file_data, &path)?
            }
            fontdb::Source::Binary(bytes) => Arc::from((**bytes).as_ref()),
            #[allow(unreachable_patterns)]
            _ => return Err(format!("the font family \"{family}\" has no readable file")),
        };
        self.insert(key, data, index, variations)
    }

    pub fn load_icon(&mut self, path: &Path) -> Result<u32, String> {
        let key = format!("icon:{}", path.display());
        if let Some(id) = self.by_key.get(&key) {
            return Ok(*id);
        }
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        self.load_icon_text(key, &text)
    }

    pub fn load_icon_text(&mut self, key: String, text: &str) -> Result<u32, String> {
        if let Some(id) = self.by_key.get(&key) {
            return Ok(*id);
        }
        let text = text.replace("currentColor", "#ffffff");
        let tree = resvg::usvg::Tree::from_str(&text, &resvg::usvg::Options::default())
            .map_err(|error| format!("{key} is not a usable SVG: {error}"))?;
        let id = ICON_BASE + self.icons.len() as u32;
        self.icons.push(tree);
        self.by_key.insert(key, id);
        Ok(id)
    }

    pub fn icon(&self, id: u32) -> Option<&resvg::usvg::Tree> {
        self.icons.get(id.checked_sub(ICON_BASE)? as usize)
    }

    pub fn get(&self, id: u32) -> Option<&Font> {
        self.fonts.get(id as usize)
    }

    fn covers(&self, id: u32, ch: char) -> bool {
        self.get(id)
            .is_some_and(|font| font.face.glyph_index(ch).is_some())
    }

    fn itemise(&self, chain: &[u32], text: &str, levels: &[Level]) -> Vec<Segment> {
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
                    .find(|id| self.covers(*id, ch))
                    .or_else(|| chain.iter().copied().find(|id| self.covers(*id, ch)))
                    .unwrap_or(chain[0])
            } else {
                chain
                    .iter()
                    .copied()
                    .find(|id| self.covers(*id, ch))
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

    pub fn shape(
        &self,
        primary: u32,
        size: f32,
        text: &str,
        options: &ShapeOptions,
    ) -> Result<Shaped, String> {
        let lead = self
            .get(primary)
            .ok_or_else(|| format!("there is no font with id {primary}"))?;
        let mut chain = vec![primary];
        for id in &options.fallbacks {
            if self.get(*id).is_none() {
                return Err(format!("there is no font with id {id}"));
            }
            chain.push(*id);
        }
        let lead_scale = size / lead.units_per_em;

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
            for segment in self.itemise(&chain, text, &info.levels) {
                let font = &self.fonts[segment.font as usize];
                let scale = size / font.units_per_em;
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
                let output = rustybuzz::shape(&font.face, &options.features, buffer);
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
            ascent: lead.face.ascender() as f32 * lead_scale,
            descent: -(lead.face.descender() as f32) * lead_scale,
            line_gap: lead.face.line_gap() as f32 * lead_scale,
            width,
            base_level,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn shaping_accepts_language_option() {
        let mut fonts = Fonts::default();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Inter-Regular.ttf");
        let id = fonts
            .load_file(&path, 0, Vec::new())
            .expect("load Inter-Regular.ttf");
        for lang in ["tr", "ja"] {
            let options = ShapeOptions {
                language: Some(rustybuzz::Language::from_str(lang).expect("valid language")),
                ..ShapeOptions::default()
            };
            let shaped = fonts.shape(id, 16.0, "fi", &options).expect("shape text");
            assert!(!shaped.glyphs.is_empty());
            assert!(shaped.width > 0.0);
        }
    }
}
