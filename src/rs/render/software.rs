use std::collections::HashMap;

use clover_core::raster::{Bitmap, Picture, Resources};
use swash::scale::ScaleContext;

use crate::{atlas, fonts::Fonts, images::Images};

#[derive(Default)]
pub struct Cache {
    context: ScaleContext,
    glyphs: HashMap<(u32, u32, u32, u8), Option<atlas::Raster>>,
    pictures: HashMap<u32, Option<(u32, u32, Vec<u8>)>>,
    animated_scratch: Option<(u32, u32, Vec<u8>)>,
}

pub struct HostResources<'a> {
    pub fonts: &'a Fonts,
    pub images: &'a Images,
    pub cache: &'a mut Cache,
}

impl Resources for HostResources<'_> {
    fn glyph(&mut self, font: u32, glyph: u32, size: f32, sub: u8) -> Option<Bitmap<'_>> {
        let size = atlas::quantise(size);
        let raster = self
            .cache
            .glyphs
            .entry((font, glyph, size, sub))
            .or_insert_with(|| {
                atlas::rasterise(&mut self.cache.context, self.fonts, font, glyph, size, sub)
            })
            .as_ref()?;
        Some(Bitmap {
            left: raster.left,
            top: raster.top,
            width: raster.width,
            height: raster.height,
            colour: raster.colour,
            data: &raster.data,
        })
    }

    fn picture(&mut self, id: u32) -> Option<Picture<'_>> {
        if self.images.info(id).is_some_and(|(_, _, _, anim)| anim) {
            self.cache.animated_scratch = self.images.cpu_pixels(id);
            let (width, height, data) = self.cache.animated_scratch.as_ref()?;
            return Some(Picture {
                width: *width,
                height: *height,
                data,
            });
        }
        let (width, height, data) = self
            .cache
            .pictures
            .entry(id)
            .or_insert_with(|| self.images.cpu_pixels(id))
            .as_ref()?;
        Some(Picture {
            width: *width,
            height: *height,
            data,
        })
    }
}
