use alloc::{boxed::Box, collections::BTreeMap, str, vec::Vec};

use crate::media::{GLYPH_BASE, Image, Media};
use core::{ffi::c_void, slice};

use clover_core::{
    drawlist::DrawList,
    raster::{Bitmap, Picture, Resources},
    text::{
        Face, FontRef, Language, Paragraph, Raster, ScaleContext, ShapeOptions, Shaped, quantise,
        rasterise, shape,
    },
};

const CACHE_LIMIT: usize = 1024;

#[derive(Default)]
pub struct Text {
    pub(crate) fonts: Fonts,
    pub(crate) painters: [Painter; 2],
    pub(crate) pair: Option<Pair>,
    pub(crate) last: Option<DrawList>,
    pub(crate) turn: Option<Turn>,
    pub(crate) upright: Aligned,
    pub(crate) media: Media,
}

pub type Turn = unsafe extern "C" fn(
    pixels: *const u16,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    turns: u32,
) -> bool;

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Line([u16; 32]);

#[derive(Default)]
pub(crate) struct Aligned(Vec<Line>);

impl Aligned {
    pub(crate) fn pixels(&mut self, count: usize) -> &mut [u16] {
        self.0.resize(count.div_ceil(32), Line([0; 32]));
        unsafe { slice::from_raw_parts_mut(self.0.as_mut_ptr().cast(), count) }
    }
}

pub(crate) type Fonts = Vec<(Face<'static>, FontRef<'static>)>;

#[derive(Default)]
pub(crate) struct Painter {
    context: ScaleContext,
    glyphs: BTreeMap<(u32, u32, u32, u8), Option<Raster>>,
    curves: BTreeMap<u32, [f32; 256]>,
    pub(crate) band: Vec<[u8; 4]>,
}

pub(crate) struct Brush<'a> {
    pub(crate) fonts: &'a [(Face<'static>, FontRef<'static>)],
    pub(crate) media: &'a Media,
    pub(crate) painter: &'a mut Painter,
}

pub type Job = unsafe extern "C" fn(context: *mut c_void, part: u32);
pub type Pair = unsafe extern "C" fn(job: Job, context: *mut c_void);

impl Resources for Brush<'_> {
    fn glyph(&mut self, font: u32, glyph: u32, size: f32, sub: u8) -> Option<Bitmap<'_>> {
        let key = (font, glyph, quantise(size), sub);
        let painter = &mut *self.painter;
        if !painter.glyphs.contains_key(&key) {
            if painter.glyphs.len() >= CACHE_LIMIT {
                painter.glyphs.clear();
            }
            let raster = if font >= GLYPH_BASE {
                let mask = self
                    .media
                    .glyphs
                    .get((font - GLYPH_BASE) as usize)?
                    .render(key.2 as f32 / 16.0)?;
                Some(Raster {
                    left: 0,
                    top: mask.size as i32,
                    width: mask.size,
                    height: mask.size,
                    colour: false,
                    data: mask.data,
                })
            } else {
                let source = self.fonts.get(font as usize)?.1;
                rasterise(&mut painter.context, source, &[], glyph, key.2, sub)
            };
            painter.glyphs.insert(key, raster);
        }
        let raster = painter.glyphs.get(&key)?.as_ref()?;
        Some(Bitmap {
            left: raster.left,
            top: raster.top,
            width: raster.width,
            height: raster.height,
            colour: raster.colour,
            data: &raster.data,
        })
    }

    fn gamma(&mut self, power: f32) -> [f32; 256] {
        *self
            .painter
            .curves
            .entry(power.to_bits())
            .or_insert_with(|| clover_core::raster::gamma_curve(power))
    }

    fn dither(&self) -> bool {
        true
    }

    fn picture(&mut self, id: u32) -> Option<Picture<'_>> {
        let image: &Image = self.media.images.get(id as usize)?.as_ref()?;
        Some(Picture {
            width: image.width,
            height: image.height,
            data: &image.data,
        })
    }
}

#[repr(C)]
pub struct CloverShaped {
    glyphs: *const u8,
    count: usize,
    breaks: *const u32,
    break_count: usize,
    hard: *const u32,
    hard_count: usize,
    ascent: f32,
    descent: f32,
    line_gap: f32,
    width: f32,
    base_level: u32,
    owner: *mut Owner,
}

pub struct Owner {
    glyphs: Vec<u8>,
    shaped: Shaped,
}

#[unsafe(no_mangle)]
pub extern "C" fn clover_text_new() -> *mut Text {
    Box::into_raw(Box::default())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_delete(text: *mut Text) {
    if !text.is_null() {
        drop(unsafe { Box::from_raw(text) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_forget(text: *mut Text) {
    unsafe { &mut *text }.last = None;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_set_turn(text: *mut Text, turn: Option<Turn>) {
    unsafe { &mut *text }.turn = turn;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_set_pair(text: *mut Text, pair: Option<Pair>) {
    unsafe { &mut *text }.pair = pair;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_load(text: *mut Text, data: *const u8, length: usize) -> i32 {
    let data: &'static [u8] = unsafe { slice::from_raw_parts(data, length) };
    let (Some(face), Some(font)) = (Face::from_slice(data, 0), FontRef::from_index(data, 0)) else {
        return -1;
    };
    let text = unsafe { &mut *text };
    text.fonts.push((face, font));
    (text.fonts.len() - 1) as i32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_text_shape(
    text: *const Text,
    font: u32,
    size: f32,
    string: *const u8,
    length: usize,
    fallbacks: *const u32,
    fallback_count: usize,
    direction: u32,
    language: *const u8,
    language_length: usize,
    out: *mut CloverShaped,
) -> bool {
    let read = |pointer: *const u8, length: usize| {
        if length == 0 {
            Ok("")
        } else {
            str::from_utf8(unsafe { slice::from_raw_parts(pointer, length) })
        }
    };
    let (Ok(string), Ok(language)) = (read(string, length), read(language, language_length)) else {
        return false;
    };
    let mut options = ShapeOptions {
        direction: match direction {
            1 => Paragraph::LeftToRight,
            2 => Paragraph::RightToLeft,
            _ => Paragraph::Auto,
        },
        language: language.trim().parse::<Language>().ok(),
        ..ShapeOptions::default()
    };
    if fallback_count > 0 {
        options.fallbacks =
            unsafe { slice::from_raw_parts(fallbacks, fallback_count) }.to_vec();
    }
    let fonts = &unsafe { &*text }.fonts;
    let Ok(shaped) = shape(
        |id| fonts.get(id as usize).map(|font| &font.0),
        font,
        size,
        string,
        &options,
    ) else {
        return false;
    };
    let owner = Box::new(Owner {
        glyphs: shaped.glyph_bytes(),
        shaped,
    });
    let shaped = &owner.shaped;
    let result = CloverShaped {
        glyphs: owner.glyphs.as_ptr(),
        count: shaped.glyphs.len(),
        breaks: shaped.breaks.as_ptr(),
        break_count: shaped.breaks.len(),
        hard: shaped.hard.as_ptr(),
        hard_count: shaped.hard.len(),
        ascent: shaped.ascent,
        descent: shaped.descent,
        line_gap: shaped.line_gap,
        width: shaped.width,
        base_level: shaped.base_level,
        owner: core::ptr::null_mut(),
    };
    unsafe {
        out.write(CloverShaped {
            owner: Box::into_raw(owner),
            ..result
        })
    };
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_shaped_free(shaped: *mut CloverShaped) {
    drop(unsafe { Box::from_raw((*shaped).owner) });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_glyph_add(text: *mut Text, svg: *const u8, length: usize) -> u32 {
    let Some(text) = (unsafe { text.as_mut() }) else {
        return u32::MAX;
    };
    let Ok(source) = str::from_utf8(unsafe { slice::from_raw_parts(svg, length) }) else {
        return u32::MAX;
    };
    let Some(glyph) = crate::svg::parse(source) else {
        return u32::MAX;
    };
    text.media.glyphs.push(glyph);
    GLYPH_BASE + (text.media.glyphs.len() - 1) as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_image_add(
    text: *mut Text,
    bytes: *const u8,
    length: usize,
    width: *mut u32,
    height: *mut u32,
) -> i32 {
    let Some(text) = (unsafe { text.as_mut() }) else {
        return -1;
    };
    let Some(image) = crate::media::decode(unsafe { slice::from_raw_parts(bytes, length) }) else {
        return -1;
    };
    unsafe {
        *width = image.width;
        *height = image.height;
    }
    let slot = text.media.images.iter().position(Option::is_none);
    let id = match slot {
        Some(slot) => {
            text.media.images[slot] = Some(image);
            slot
        }
        None => {
            text.media.images.push(Some(image));
            text.media.images.len() - 1
        }
    };
    id as i32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_image_remove(text: *mut Text, id: u32) {
    if let Some(text) = unsafe { text.as_mut() } {
        if let Some(slot) = text.media.images.get_mut(id as usize) {
            *slot = None;
        }
    }
}
