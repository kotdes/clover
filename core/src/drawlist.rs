use alloc::{format, string::String, vec::Vec};

pub const NONE: u32 = 0xFFFF_FFFF;

const HEADER: usize = 48;
const CLIP: usize = 40;
const TRANSFORM: usize = 24;
const GLYPH: usize = 20;
const ITEM: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rect,
    Shadow,
    Text,
    Image,
    LayerBegin,
    LayerEnd,
    BackdropBlur,
}

impl Kind {
    fn from_u32(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::Rect,
            1 => Self::Shadow,
            2 => Self::Text,
            3 => Self::Image,
            4 => Self::LayerBegin,
            5 => Self::LayerEnd,
            6 => Self::BackdropBlur,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub kind: Kind,
    pub flags: u32,
    pub rect: [f32; 4],
    pub fill: u32,
    pub stroke: u32,
    pub stroke_width: f32,
    pub radii: [f32; 4],
    pub clip: u32,
    pub a: u32,
    pub b: u32,
}

impl Item {
    pub fn transform(&self) -> u32 {
        self.flags >> 16
    }

    pub fn smoothing(&self) -> f32 {
        ((self.flags >> 8) & 0xFF) as f32 / 255.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub rect: [f32; 4],
    pub radii: [f32; 4],
    pub smoothing: f32,
    pub parent: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub font: u32,
    pub glyph: u32,
    pub size: f32,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct DrawList {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub clear: [f64; 4],
    pub clips: Vec<Clip>,
    pub transforms: Vec<[f32; 6]>,
    pub glyphs: Vec<Glyph>,
    pub items: Vec<Item>,
}

pub fn unpack(colour: u32) -> [f32; 4] {
    [
        (colour & 0xFF) as f32 / 255.0,
        ((colour >> 8) & 0xFF) as f32 / 255.0,
        ((colour >> 16) & 0xFF) as f32 / 255.0,
        ((colour >> 24) & 0xFF) as f32 / 255.0,
    ]
}

impl DrawList {
    pub fn cleared(clear: [f64; 4]) -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            clear,
            clips: Vec::new(),
            transforms: Vec::new(),
            glyphs: Vec::new(),
            items: Vec::new(),
        }
    }

    pub fn clip_shapes(&self) -> Vec<[f32; 8]> {
        let mut resolved: Vec<[f32; 8]> = Vec::with_capacity(self.clips.len());
        for clip in &self.clips {
            let has_radii = clip.radii.iter().sum::<f32>() > 0.0;
            let shape = if !has_radii && clip.parent != NONE {
                resolved[clip.parent as usize]
            } else {
                [
                    clip.rect[0],
                    clip.rect[1],
                    clip.rect[2],
                    clip.rect[3],
                    clip.radii[0],
                    clip.radii[1],
                    clip.radii[2],
                    clip.radii[3],
                ]
            };
            resolved.push(shape);
        }
        resolved
    }

    pub fn clip_bounds(&self) -> Vec<[f32; 4]> {
        let mut resolved: Vec<[f32; 4]> = Vec::with_capacity(self.clips.len());
        for clip in &self.clips {
            let own = [
                clip.rect[0],
                clip.rect[1],
                clip.rect[0] + clip.rect[2],
                clip.rect[1] + clip.rect[3],
            ];
            let bounds = if clip.parent == NONE {
                own
            } else {
                let parent = resolved[clip.parent as usize];
                [
                    own[0].max(parent[0]),
                    own[1].max(parent[1]),
                    own[2].min(parent[2]),
                    own[3].min(parent[3]),
                ]
            };
            resolved.push(bounds);
        }
        resolved
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn u32(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.bytes[offset..offset + 4].try_into().unwrap())
    }

    fn f32(&self, offset: usize) -> f32 {
        f32::from_bits(self.u32(offset))
    }

    fn f32s<const N: usize>(&self, offset: usize) -> [f32; N] {
        core::array::from_fn(|index| self.f32(offset + index * 4))
    }
}

pub fn parse(bytes: &[u8]) -> Result<DrawList, String> {
    if bytes.len() < HEADER {
        return Err(format!(
            "draw list is {} bytes, the header alone is {HEADER}",
            bytes.len()
        ));
    }
    let reader = Reader { bytes };
    let version = reader.u32(0);
    if version != 1 {
        return Err(format!("draw list version {version} is not supported"));
    }
    let item_count = reader.u32(4) as usize;
    let clip_count = reader.u32(8) as usize;
    let glyph_count = reader.u32(12) as usize;
    let transform_count = reader.u32(28) as usize;

    let needed = HEADER as u64
        + clip_count as u64 * CLIP as u64
        + transform_count as u64 * TRANSFORM as u64
        + glyph_count as u64 * GLYPH as u64
        + item_count as u64 * ITEM as u64;
    if needed > bytes.len() as u64 {
        return Err(format!(
            "draw list needs {needed} bytes for its counts and has {}",
            bytes.len()
        ));
    }

    let clips_at = HEADER;
    let transforms_at = HEADER + clip_count * CLIP;
    let glyphs_at = transforms_at + transform_count * TRANSFORM;
    let items_at = glyphs_at + glyph_count * GLYPH;

    let mut clips = Vec::with_capacity(clip_count);
    for index in 0..clip_count {
        let at = clips_at + index * CLIP;
        let parent = reader.u32(at + 36);
        if parent != NONE && parent as usize >= index {
            return Err(format!(
                "clip {index} names parent {parent}, which must come earlier"
            ));
        }
        let rect = reader.f32s(at);
        let radii = reader.f32s(at + 16);
        let smoothing = reader.f32(at + 32);
        if rect.iter().any(|v| !v.is_finite())
            || radii.iter().any(|v| !v.is_finite())
            || !smoothing.is_finite()
        {
            return Err(format!("clip {index} has a value that is not finite"));
        }
        clips.push(Clip {
            rect,
            radii,
            smoothing,
            parent,
        });
    }

    let mut transforms = Vec::with_capacity(transform_count);
    for index in 0..transform_count {
        let at = transforms_at + index * TRANSFORM;
        let values = [
            reader.f32(at),
            reader.f32(at + 4),
            reader.f32(at + 8),
            reader.f32(at + 12),
            reader.f32(at + 16),
            reader.f32(at + 20),
        ];
        if values.iter().any(|value| !value.is_finite()) {
            return Err(format!("transform {index} has a value that is not finite"));
        }
        transforms.push(values);
    }

    let mut glyphs = Vec::with_capacity(glyph_count);
    for index in 0..glyph_count {
        let at = glyphs_at + index * GLYPH;
        let size = reader.f32(at + 8);
        let x = reader.f32(at + 12);
        let y = reader.f32(at + 16);
        if !size.is_finite() || !x.is_finite() || !y.is_finite() {
            return Err(format!("glyph {index} has a value that is not finite"));
        }
        glyphs.push(Glyph {
            font: reader.u32(at),
            glyph: reader.u32(at + 4),
            size,
            x,
            y,
        });
    }

    let mut items = Vec::with_capacity(item_count);
    for index in 0..item_count {
        let at = items_at + index * ITEM;
        let kind = reader.u32(at);
        let kind =
            Kind::from_u32(kind).ok_or_else(|| format!("item {index} has unknown kind {kind}"))?;
        let clip = reader.u32(at + 52);
        if clip != NONE && clip as usize >= clip_count {
            return Err(format!(
                "item {index} names clip {clip} that does not exist"
            ));
        }
        let flags = reader.u32(at + 4);
        if (flags >> 16) as usize > transform_count {
            return Err(format!(
                "item {index} names transform {} that does not exist",
                (flags >> 16) - 1
            ));
        }
        let (a, b) = (reader.u32(at + 56), reader.u32(at + 60));
        if kind == Kind::Text && a as u64 + b as u64 > glyph_count as u64 {
            return Err(format!(
                "item {index} is text from glyph {a} for {b} glyphs, and the list has {glyph_count}"
            ));
        }
        let rect = reader.f32s(at + 8);
        let stroke_width = reader.f32(at + 32);
        let radii = reader.f32s(at + 36);
        if rect.iter().any(|v| !v.is_finite())
            || !stroke_width.is_finite()
            || radii.iter().any(|v| !v.is_finite())
        {
            return Err(format!("item {index} has a value that is not finite"));
        }
        items.push(Item {
            kind,
            flags,
            rect,
            fill: reader.u32(at + 24),
            stroke: reader.u32(at + 28),
            stroke_width,
            radii,
            clip,
            a,
            b,
        });
    }

    let width = reader.f32(16);
    let height = reader.f32(20);
    let scale = reader.f32(24);
    if !width.is_finite() || !height.is_finite() || !scale.is_finite() || width < 0.0 || height < 0.0 || scale <= 0.0 {
        return Err(String::from("draw list has invalid dimensions or scale"));
    }
    let clear = unpack(reader.u32(32)).map(f64::from);
    Ok(DrawList {
        width,
        height,
        scale,
        clear,
        clips,
        transforms,
        glyphs,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn parses_layer_and_backdrop_blur_items() {
        let mut bytes = vec![0u8; HEADER + ITEM * 3];
        bytes[0..4].copy_from_slice(&1u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&100.0f32.to_le_bytes());
        bytes[20..24].copy_from_slice(&100.0f32.to_le_bytes());
        bytes[24..28].copy_from_slice(&1.0f32.to_le_bytes());

        let at0 = HEADER;
        bytes[at0..at0 + 4].copy_from_slice(&4u32.to_le_bytes());
        bytes[at0 + 52..at0 + 56].copy_from_slice(&NONE.to_le_bytes());
        bytes[at0 + 56..at0 + 60].copy_from_slice(&0.5f32.to_le_bytes());

        let at1 = HEADER + ITEM;
        bytes[at1..at1 + 4].copy_from_slice(&6u32.to_le_bytes());
        bytes[at1 + 52..at1 + 56].copy_from_slice(&NONE.to_le_bytes());
        bytes[at1 + 56..at1 + 60].copy_from_slice(&12.0f32.to_le_bytes());

        let at2 = HEADER + ITEM * 2;
        bytes[at2..at2 + 4].copy_from_slice(&5u32.to_le_bytes());
        bytes[at2 + 52..at2 + 56].copy_from_slice(&NONE.to_le_bytes());

        let list = parse(&bytes).expect("parse draw list");
        assert_eq!(list.items.len(), 3);
        assert_eq!(list.items[0].kind, Kind::LayerBegin);
        assert_eq!(f32::from_bits(list.items[0].a), 0.5);
        assert_eq!(list.items[1].kind, Kind::BackdropBlur);
        assert_eq!(f32::from_bits(list.items[1].a), 12.0);
        assert_eq!(list.items[2].kind, Kind::LayerEnd);
    }
}
