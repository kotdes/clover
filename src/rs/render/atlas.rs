use std::collections::HashMap;

use swash::{
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    zeno::{Format, Vector},
};

use crate::fonts::{Fonts, ICON_BASE};

const DEFAULT_SIZE: u32 = 2048;
const DEFAULT_MAX: u32 = 8192;
const SIZE_STEPS: f32 = 16.0;

#[derive(Hash, PartialEq, Eq, Clone, Copy)]
struct Key {
    font: u32,
    glyph: u32,
    size: u32,
    sub: u8,
}

#[derive(Clone, Copy)]
pub struct Entry {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub colour: bool,
}

pub struct Sheet {
    pub view: wgpu::TextureView,
    pub size: u32,
    pub generation: u32,
    texture: wgpu::Texture,
    format: wgpu::TextureFormat,
    max_size: u32,
    x: u32,
    y: u32,
    row: u32,
}

fn read_size(name: &str) -> Option<u32> {
    std::env::var(name).ok()?.parse().ok()
}

fn create_texture(device: &wgpu::Device, format: wgpu::TextureFormat, size: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("clover.atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Sheet {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: u32, max_size: u32) -> Self {
        let texture = create_texture(device, format, size);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            view,
            size,
            generation: 0,
            texture,
            format,
            max_size,
            x: 0,
            y: 0,
            row: 0,
        }
    }

    fn clear(&mut self) {
        self.x = 0;
        self.y = 0;
        self.row = 0;
    }

    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        if self.size >= self.max_size {
            return false;
        }
        let larger = (self.size * 2).min(self.max_size);
        let texture = create_texture(device, self.format, larger);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            wgpu::Extent3d {
                width: self.size,
                height: self.size,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        self.view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.texture = texture;
        self.size = larger;
        self.generation += 1;
        true
    }

    fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let padded_width = width + 1;
        let padded_height = height + 1;
        if padded_width > self.size || padded_height > self.size {
            return None;
        }
        if self.x + padded_width > self.size {
            self.x = 0;
            self.y += self.row;
            self.row = 0;
        }
        if self.y + padded_height > self.size {
            return None;
        }
        let at = (self.x, self.y);
        self.x += padded_width;
        self.row = self.row.max(padded_height);
        Some(at)
    }

    fn insert(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        bytes_per_pixel: u32,
        data: &[u8],
    ) -> Option<(u32, u32)> {
        let at = loop {
            if let Some(at) = self.place(width, height) {
                break at;
            }
            if !self.grow(device, queue) {
                return None;
            }
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: at.0,
                    y: at.1,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * bytes_per_pixel),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Some(at)
    }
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
    (size * SIZE_STEPS).round() as u32
}

pub fn rasterise(
    context: &mut ScaleContext,
    fonts: &Fonts,
    font: u32,
    glyph: u32,
    size: u32,
    sub: u8,
) -> Option<Raster> {
    let size = size as f32 / SIZE_STEPS;
    if font >= ICON_BASE {
        let tree = fonts.icon(font)?;
        let pixels = (size.ceil() as u32).clamp(1, 1024);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(pixels, pixels)?;
        let scale = pixels as f32 / tree.size().width().max(tree.size().height()).max(1.0);
        resvg::render(
            tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        return Some(Raster {
            left: 0,
            top: pixels as i32,
            width: pixels,
            height: pixels,
            colour: false,
            data: pixmap
                .data()
                .chunks_exact(4)
                .map(|pixel| pixel[3])
                .collect(),
        });
    }
    let source = fonts.get(font)?;
    let id = u16::try_from(glyph).ok()?;
    let mut scaler = context
        .builder(source.swash())
        .size(size)
        .hint(false)
        .variations(source.variations.iter())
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

pub struct Atlas {
    pub mask: Sheet,
    pub colour: Sheet,
    pub sampler: wgpu::Sampler,
    pub smooth: wgpu::Sampler,
    pub full: bool,
    entries: HashMap<Key, Option<Entry>>,
    context: ScaleContext,
}

fn premultiply(data: &mut [u8]) {
    for pixel in data.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        pixel[0] = ((u32::from(pixel[0]) * alpha + 127) / 255) as u8;
        pixel[1] = ((u32::from(pixel[1]) * alpha + 127) / 255) as u8;
        pixel[2] = ((u32::from(pixel[2]) * alpha + 127) / 255) as u8;
    }
}

impl Atlas {
    pub fn new(device: &wgpu::Device) -> Self {
        let limit = device.limits().max_texture_dimension_2d;
        let max_size = read_size("CLOVER_ATLAS_MAX")
            .unwrap_or(DEFAULT_MAX)
            .clamp(1, limit);
        let size = read_size("CLOVER_ATLAS_SIZE")
            .unwrap_or(DEFAULT_SIZE)
            .clamp(1, max_size);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clover.atlas"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clover.atlas.smooth"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            mask: Sheet::new(device, wgpu::TextureFormat::R8Unorm, size, max_size),
            colour: Sheet::new(
                device,
                wgpu::TextureFormat::Rgba8Unorm,
                size.min(1024),
                max_size,
            ),
            sampler,
            smooth,
            full: false,
            entries: HashMap::new(),
            context: ScaleContext::new(),
        }
    }

    pub fn generation(&self) -> u32 {
        self.mask.generation * 1000 + self.colour.generation
    }

    pub fn reset(&mut self) {
        self.entries.clear();
        self.mask.clear();
        self.colour.clear();
        self.full = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        fonts: &Fonts,
        font: u32,
        glyph: u32,
        size: f32,
        sub: u8,
    ) -> Option<Entry> {
        let key = Key {
            font,
            glyph,
            size: quantise(size),
            sub,
        };
        if let Some(entry) = self.entries.get(&key) {
            return *entry;
        }
        let Some(raster) = rasterise(&mut self.context, fonts, font, glyph, key.size, sub) else {
            self.entries.insert(key, None);
            return None;
        };
        let (sheet, depth) = if raster.colour {
            (&mut self.colour, 4)
        } else {
            (&mut self.mask, 1)
        };
        let Some(at) = sheet.insert(
            device,
            queue,
            raster.width,
            raster.height,
            depth,
            &raster.data,
        ) else {
            self.full = true;
            return None;
        };

        let entry = Entry {
            x: at.0,
            y: at.1,
            width: raster.width,
            height: raster.height,
            left: raster.left,
            top: raster.top,
            colour: raster.colour,
        };
        self.entries.insert(key, Some(entry));
        Some(entry)
    }
}
