pub mod atlas;
pub mod gpu;
pub mod images;
pub mod software;

pub use clover_core::drawlist;

use std::{collections::BTreeSet, ops::Range};

use bytemuck::{Pod, Zeroable};

use crate::{
    atlas::Atlas,
    drawlist::{DrawList, Item, Kind, NONE, unpack},
    fonts::Fonts,
    images::Images,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShapeInstance {
    rect: [f32; 4],
    radii: [f32; 4],
    fill: [f32; 4],
    stroke: [f32; 4],
    clip: [f32; 4],
    params: [f32; 4],
    kind: [u32; 4],
    matrix: [f32; 4],
    offset: [f32; 4],
    clip_shape: [f32; 4],
    clip_radii: [f32; 4],
    fill2: [f32; 4],
    grad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlyphInstance {
    rect: [f32; 4],
    uv: [f32; 4],
    colour: [f32; 4],
    clip: [f32; 4],
    matrix: [f32; 4],
    offset: [f32; 4],
    clip_shape: [f32; 4],
    clip_radii: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImageInstance {
    rect: [f32; 4],
    shape: [f32; 4],
    radii: [f32; 4],
    uv: [f32; 4],
    tint: [f32; 4],
    clip: [f32; 4],
    params: [f32; 4],
    matrix: [f32; 4],
    offset: [f32; 4],
    clip_shape: [f32; 4],
    clip_radii: [f32; 4],
}

const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const NO_OFFSET: [f32; 4] = [0.0; 4];

fn matrix_of(item: &Item, transforms: &[[f32; 6]]) -> ([f32; 4], [f32; 4]) {
    match item.transform() {
        0 => (IDENTITY, NO_OFFSET),
        index => {
            let [a, b, c, d, tx, ty] = transforms[index as usize - 1];
            ([a, b, c, d], [tx, ty, 1.0, 0.0])
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    size: [f32; 2],
    pad: [f32; 2],
}

struct LayerDesc {
    rect: [f32; 4],
    radii: [f32; 4],
    smoothing: f32,
    opacity: f32,
    clip: [f32; 4],
    clip_shape: [f32; 4],
    clip_radii: [f32; 4],
    matrix: [f32; 4],
    offset: [f32; 4],
}

struct BlurDesc {
    rect: [f32; 4],
    radii: [f32; 4],
    smoothing: f32,
    blur: f32,
    ramp: f32,
    tint: [f32; 4],
    clip: [f32; 4],
    clip_shape: [f32; 4],
    clip_radii: [f32; 4],
    matrix: [f32; 4],
    offset: [f32; 4],
}

enum Batch {
    Shapes(Range<u32>),
    Glyphs(Range<u32>),
    Colours(Range<u32>),
    Images(Range<u32>, u32),
    LayerBegin(LayerDesc),
    LayerEnd,
    BackdropBlur(BlurDesc),
}

struct OffscreenTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

impl OffscreenTarget {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        image_bind_layout: &wgpu::BindGroupLayout,
        linear: &wgpu::Sampler,
        nearest: &wgpu::Sampler,
        label: &str,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: image_bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(linear),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(nearest),
                },
            ],
        });
        Self {
            texture,
            view,
            bind_group,
        }
    }
}

struct LayerPool {
    format: wgpu::TextureFormat,
    size: (u32, u32),
    image_bind_layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    layers: Vec<OffscreenTarget>,
    scene: Option<OffscreenTarget>,
    backdrop_copy: Option<OffscreenTarget>,
    blur_temp: Option<OffscreenTarget>,
}

impl LayerPool {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let image_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clover.offscreen-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clover.offscreen.linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clover.offscreen.nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        Self {
            format,
            size: (0, 0),
            image_bind_layout,
            linear,
            nearest,
            layers: Vec::new(),
            scene: None,
            backdrop_copy: None,
            blur_temp: None,
        }
    }

    fn prepare(&mut self, size: (u32, u32)) {
        if self.size != size {
            self.size = size;
            self.layers.clear();
            self.scene = None;
            self.backdrop_copy = None;
            self.blur_temp = None;
        }
    }

    fn make(&self, device: &wgpu::Device, label: &str) -> OffscreenTarget {
        OffscreenTarget::new(
            device,
            self.format,
            self.size,
            &self.image_bind_layout,
            &self.linear,
            &self.nearest,
            label,
        )
    }

    fn ensure_layer(&mut self, device: &wgpu::Device, index: usize) -> &OffscreenTarget {
        while self.layers.len() <= index {
            let target = self.make(device, "clover.layer");
            self.layers.push(target);
        }
        &self.layers[index]
    }
}

const NO_CLIP: [f32; 4] = [-1.0e9, -1.0e9, 1.0e9, 1.0e9];
const INITIAL_CAPACITY: usize = 256;

pub struct Renderer {
    shape_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    colour_pipeline: wgpu::RenderPipeline,
    image_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    generation: u32,
    bind_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    shapes: wgpu::Buffer,
    shape_capacity: usize,
    glyphs: wgpu::Buffer,
    glyph_capacity: usize,
    colours: wgpu::Buffer,
    colour_capacity: usize,
    pictures: wgpu::Buffer,
    picture_capacity: usize,
    composite: wgpu::Buffer,
    pool: LayerPool,
}

fn premultiplied(colour: u32) -> [f32; 4] {
    let [r, g, b, a] = unpack(colour);
    [r * a, g * a, b * a, a]
}

fn clamp_radii(radii: [f32; 4], width: f32, height: f32) -> [f32; 4] {
    let [tl, tr, br, bl] = radii.map(|radius| radius.max(0.0));
    let mut factor = 1.0_f32;
    for (side, total) in [
        (width, tl + tr),
        (width, bl + br),
        (height, tl + bl),
        (height, tr + br),
    ] {
        if total > side && total > 0.0 {
            factor = factor.min(side / total);
        }
    }
    [tl * factor, tr * factor, br * factor, bl * factor]
}

fn clip_of(item: &Item, clips: &[[f32; 4]]) -> [f32; 4] {
    if item.clip == NONE {
        NO_CLIP
    } else {
        clips[item.clip as usize]
    }
}

fn clip_shape_of(item: &Item, shapes: &[[f32; 8]]) -> ([f32; 4], [f32; 4]) {
    if item.clip == NONE {
        ([0.0; 4], [0.0; 4])
    } else {
        let shape = shapes[item.clip as usize];
        (
            [shape[0], shape[1], shape[2], shape[3]],
            [shape[4], shape[5], shape[6], shape[7]],
        )
    }
}

fn shape_instance(
    item: &Item,
    clips: &[[f32; 4]],
    shapes: &[[f32; 8]],
    transforms: &[[f32; 6]],
) -> ShapeInstance {
    let (matrix, offset) = matrix_of(item, transforms);
    let (clip_shape, clip_radii) = clip_shape_of(item, shapes);
    let gradient = item.kind == Kind::Rect && item.flags & 2 != 0;
    let (fill2, grad) = if gradient {
        let angle = f32::from_bits(item.b).to_radians();
        (premultiplied(item.a), [angle.cos(), angle.sin(), 1.0, 0.0])
    } else {
        ([0.0; 4], [0.0; 4])
    };
    let (kind, params) = match item.kind {
        Kind::Shadow => (
            1,
            [
                0.0,
                f32::from_bits(item.a).max(0.0),
                f32::from_bits(item.b),
                item.smoothing(),
            ],
        ),
        _ => (0, [item.stroke_width.max(0.0), 0.0, 0.0, item.smoothing()]),
    };
    ShapeInstance {
        rect: item.rect,
        radii: clamp_radii(item.radii, item.rect[2], item.rect[3]),
        fill: premultiplied(item.fill),
        stroke: premultiplied(item.stroke),
        clip: clip_of(item, clips),
        params,
        kind: [kind, 0, 0, 0],
        matrix,
        offset,
        clip_shape,
        clip_radii,
        fill2,
        grad,
    }
}

fn image_instance(
    item: &Item,
    image: (u32, u32),
    scale: f32,
    clips: &[[f32; 4]],
    shapes: &[[f32; 8]],
    transforms: &[[f32; 6]],
) -> Option<ImageInstance> {
    let [x, y, width, height] = item.rect;
    let (iw, ih) = (image.0 as f32, image.1 as f32);
    if width <= 0.0 || height <= 0.0 || iw <= 0.0 || ih <= 0.0 {
        return None;
    }
    let (rect, uv) = match item.flags & 7 {
        0 => ([x, y, width, height], [0.0, 0.0, 1.0, 1.0]),
        1 => {
            let factor = (width / iw).min(height / ih);
            let (w, h) = (iw * factor, ih * factor);
            (
                [x + (width - w) * 0.5, y + (height - h) * 0.5, w, h],
                [0.0, 0.0, 1.0, 1.0],
            )
        }
        2 => {
            let factor = (width / iw).max(height / ih);
            let (visible_w, visible_h) = (width / (iw * factor), height / (ih * factor));
            (
                [x, y, width, height],
                [
                    (1.0 - visible_w) * 0.5,
                    (1.0 - visible_h) * 0.5,
                    (1.0 + visible_w) * 0.5,
                    (1.0 + visible_h) * 0.5,
                ],
            )
        }
        _ => {
            let (w, h) = (iw * scale, ih * scale);
            let (visible_w, visible_h) = ((width / w).min(1.0), (height / h).min(1.0));
            let (shown_w, shown_h) = (w * visible_w, h * visible_h);
            (
                [
                    x + (width - shown_w) * 0.5,
                    y + (height - shown_h) * 0.5,
                    shown_w,
                    shown_h,
                ],
                [
                    (1.0 - visible_w) * 0.5,
                    (1.0 - visible_h) * 0.5,
                    (1.0 + visible_w) * 0.5,
                    (1.0 + visible_h) * 0.5,
                ],
            )
        }
    };
    let (matrix, offset) = matrix_of(item, transforms);
    let (clip_shape, clip_radii) = clip_shape_of(item, shapes);
    let mask = if item.flags & 8 != 0 { 1.0 } else { 0.0 };
    let nearest = if item.flags & 16 != 0 { 1.0 } else { 0.0 };
    Some(ImageInstance {
        rect,
        shape: item.rect,
        radii: clamp_radii(item.radii, width, height),
        uv,
        tint: premultiplied(item.fill),
        clip: clip_of(item, clips),
        params: [item.smoothing(), mask, nearest, 0.0],
        matrix,
        offset,
        clip_shape,
        clip_radii,
    })
}

fn attribute(format: wgpu::VertexFormat, offset: u64, location: u32) -> wgpu::VertexAttribute {
    wgpu::VertexAttribute {
        format,
        offset,
        shader_location: location,
    }
}

fn buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    stride: usize,
    attributes: &[wgpu::VertexAttribute],
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    atlas: &Atlas,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("clover.bindings"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&atlas.mask.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&atlas.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&atlas.colour.view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&atlas.smooth),
            },
        ],
    })
}

struct Collected {
    shapes: Vec<ShapeInstance>,
    glyphs: Vec<GlyphInstance>,
    colours: Vec<GlyphInstance>,
    pictures: Vec<ImageInstance>,
    batches: Vec<Batch>,
    unsupported: BTreeSet<&'static str>,
}

#[allow(clippy::too_many_arguments)]
fn collect(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    list: &DrawList,
    clips: &[[f32; 4]],
    shapes: &[[f32; 8]],
    atlas: &mut Atlas,
    fonts: &Fonts,
    images: &mut Images,
) -> Collected {
    let mut collected = Collected {
        shapes: Vec::with_capacity(list.items.len()),
        glyphs: Vec::new(),
        colours: Vec::new(),
        pictures: Vec::new(),
        batches: Vec::new(),
        unsupported: BTreeSet::new(),
    };
    for item in &list.items {
        match item.kind {
            Kind::Rect | Kind::Shadow => {
                let start = collected.shapes.len() as u32;
                collected
                    .shapes
                    .push(shape_instance(item, clips, shapes, &list.transforms));
                match collected.batches.last_mut() {
                    Some(Batch::Shapes(range)) => range.end = start + 1,
                    _ => collected.batches.push(Batch::Shapes(start..start + 1)),
                }
            }
            Kind::Text => {
                let colour = premultiplied(item.fill);
                let clip = clip_of(item, clips);
                let (clip_shape, clip_radii) = clip_shape_of(item, shapes);
                let first = item.a as usize;
                let (matrix, offset) = matrix_of(item, &list.transforms);
                for glyph in &list.glyphs[first..first + item.b as usize] {
                    let whole = glyph.x.floor();
                    let mut sub = ((glyph.x - whole) * 4.0).round() as i32;
                    let mut left = whole as i32;
                    if sub == 4 {
                        sub = 0;
                        left += 1;
                    }
                    let (baseline, sub_y) = if item.flags & 1 != 0 {
                        let whole_y = glyph.y.floor();
                        let mut fraction = ((glyph.y - whole_y) * 4.0).round() as i32;
                        let mut row = whole_y as i32;
                        if fraction == 4 {
                            fraction = 0;
                            row += 1;
                        }
                        (row, fraction)
                    } else {
                        (glyph.y.round() as i32, 0)
                    };
                    let Some(entry) = atlas.get(
                        device,
                        queue,
                        fonts,
                        glyph.font,
                        glyph.glyph,
                        glyph.size,
                        (sub | (sub_y << 2)) as u8,
                    ) else {
                        continue;
                    };
                    let instance = GlyphInstance {
                        rect: [
                            (left + entry.left) as f32,
                            (baseline - entry.top) as f32,
                            entry.width as f32,
                            entry.height as f32,
                        ],
                        uv: [
                            entry.x as f32,
                            entry.y as f32,
                            (entry.x + entry.width) as f32,
                            (entry.y + entry.height) as f32,
                        ],
                        colour,
                        clip,
                        matrix,
                        offset,
                        clip_shape,
                        clip_radii,
                    };
                    if entry.colour {
                        let at = collected.colours.len() as u32;
                        collected.colours.push(instance);
                        match collected.batches.last_mut() {
                            Some(Batch::Colours(range)) => range.end = at + 1,
                            _ => collected.batches.push(Batch::Colours(at..at + 1)),
                        }
                    } else {
                        let at = collected.glyphs.len() as u32;
                        collected.glyphs.push(instance);
                        match collected.batches.last_mut() {
                            Some(Batch::Glyphs(range)) => range.end = at + 1,
                            _ => collected.batches.push(Batch::Glyphs(at..at + 1)),
                        }
                    }
                }
            }
            Kind::Image => {
                let id = item.a;
                let Some(size) = images.size(id) else {
                    continue;
                };
                if !images.ensure(device, queue, id) {
                    continue;
                }
                let Some(instance) =
                    image_instance(item, size, list.scale, clips, shapes, &list.transforms)
                else {
                    continue;
                };
                let at = collected.pictures.len() as u32;
                collected.pictures.push(instance);
                match collected.batches.last_mut() {
                    Some(Batch::Images(range, last)) if *last == id => range.end = at + 1,
                    _ => collected.batches.push(Batch::Images(at..at + 1, id)),
                }
            }
            Kind::LayerBegin => {
                let (matrix, offset) = matrix_of(item, &list.transforms);
                let (clip_shape, clip_radii) = clip_shape_of(item, shapes);
                collected.batches.push(Batch::LayerBegin(LayerDesc {
                    rect: item.rect,
                    radii: clamp_radii(item.radii, item.rect[2], item.rect[3]),
                    smoothing: item.smoothing(),
                    opacity: f32::from_bits(item.a).clamp(0.0, 1.0),
                    clip: clip_of(item, clips),
                    clip_shape,
                    clip_radii,
                    matrix,
                    offset,
                }));
            }
            Kind::LayerEnd => {
                collected.batches.push(Batch::LayerEnd);
            }
            Kind::BackdropBlur => {
                let (matrix, offset) = matrix_of(item, &list.transforms);
                let (clip_shape, clip_radii) = clip_shape_of(item, shapes);
                collected.batches.push(Batch::BackdropBlur(BlurDesc {
                    rect: item.rect,
                    radii: clamp_radii(item.radii, item.rect[2], item.rect[3]),
                    smoothing: item.smoothing(),
                    blur: f32::from_bits(item.a).max(0.0),
                    ramp: f32::from_bits(item.b),
                    tint: premultiplied(item.fill),
                    clip: clip_of(item, clips),
                    clip_shape,
                    clip_radii,
                    matrix,
                    offset,
                }));
            }
        }
    }
    collected
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        atlas: &Atlas,
        images: &mut Images,
    ) -> Self {
        let image_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clover.images"),
            source: wgpu::ShaderSource::Wgsl(include_str!("image.wgsl").into()),
        });
        let blur_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clover.blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blur.wgsl").into()),
        });
        let shapes_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clover.shapes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let colour_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clover.colour"),
            source: wgpu::ShaderSource::Wgsl(include_str!("colour.wgsl").into()),
        });
        let text_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clover.text"),
            source: wgpu::ShaderSource::Wgsl(include_str!("text.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clover.bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clover.pipeline-layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        use wgpu::VertexFormat::{Float32x4, Uint32x4};
        let shape_pipeline = pipeline(
            device,
            &pipeline_layout,
            &shapes_module,
            format,
            std::mem::size_of::<ShapeInstance>(),
            &[
                attribute(Float32x4, 0, 0),
                attribute(Float32x4, 16, 1),
                attribute(Float32x4, 32, 2),
                attribute(Float32x4, 48, 3),
                attribute(Float32x4, 64, 4),
                attribute(Float32x4, 80, 5),
                attribute(Uint32x4, 96, 6),
                attribute(Float32x4, 112, 7),
                attribute(Float32x4, 128, 8),
                attribute(Float32x4, 144, 9),
                attribute(Float32x4, 160, 10),
                attribute(Float32x4, 176, 11),
                attribute(Float32x4, 192, 12),
            ],
            "clover.shapes",
        );
        let glyph_pipeline = pipeline(
            device,
            &pipeline_layout,
            &text_module,
            format,
            std::mem::size_of::<GlyphInstance>(),
            &[
                attribute(Float32x4, 0, 0),
                attribute(Float32x4, 16, 1),
                attribute(Float32x4, 32, 2),
                attribute(Float32x4, 48, 3),
                attribute(Float32x4, 64, 4),
                attribute(Float32x4, 80, 5),
                attribute(Float32x4, 96, 6),
                attribute(Float32x4, 112, 7),
            ],
            "clover.text",
        );

        let colour_pipeline = pipeline(
            device,
            &pipeline_layout,
            &colour_module,
            format,
            std::mem::size_of::<GlyphInstance>(),
            &[
                attribute(Float32x4, 0, 0),
                attribute(Float32x4, 16, 1),
                attribute(Float32x4, 32, 2),
                attribute(Float32x4, 48, 3),
                attribute(Float32x4, 64, 4),
                attribute(Float32x4, 80, 5),
                attribute(Float32x4, 96, 6),
                attribute(Float32x4, 112, 7),
            ],
            "clover.colour",
        );

        let image_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clover.image-layout"),
            bind_group_layouts: &[Some(&layout), Some(images.layout(device))],
            immediate_size: 0,
        });
        let image_attrs = [
            attribute(Float32x4, 0, 0),
            attribute(Float32x4, 16, 1),
            attribute(Float32x4, 32, 2),
            attribute(Float32x4, 48, 3),
            attribute(Float32x4, 64, 4),
            attribute(Float32x4, 80, 5),
            attribute(Float32x4, 96, 6),
            attribute(Float32x4, 112, 7),
            attribute(Float32x4, 128, 8),
            attribute(Float32x4, 144, 9),
            attribute(Float32x4, 160, 10),
        ];
        let image_pipeline = pipeline(
            device,
            &image_layout,
            &image_module,
            format,
            std::mem::size_of::<ImageInstance>(),
            &image_attrs,
            "clover.images",
        );
        let blur_pipeline = pipeline(
            device,
            &image_layout,
            &blur_module,
            format,
            std::mem::size_of::<ImageInstance>(),
            &image_attrs,
            "clover.blur",
        );

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clover.globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = bind_group(device, &layout, &globals, atlas);
        Self {
            shape_pipeline,
            glyph_pipeline,
            colour_pipeline,
            image_pipeline,
            blur_pipeline,
            layout,
            generation: atlas.generation(),
            bind_group,
            globals,
            shapes: buffer(
                device,
                "clover.shape-instances",
                INITIAL_CAPACITY * std::mem::size_of::<ShapeInstance>(),
            ),
            shape_capacity: INITIAL_CAPACITY,
            glyphs: buffer(
                device,
                "clover.glyph-instances",
                INITIAL_CAPACITY * std::mem::size_of::<GlyphInstance>(),
            ),
            glyph_capacity: INITIAL_CAPACITY,
            colours: buffer(
                device,
                "clover.colour-instances",
                INITIAL_CAPACITY * std::mem::size_of::<GlyphInstance>(),
            ),
            colour_capacity: INITIAL_CAPACITY,
            pictures: buffer(
                device,
                "clover.image-instances",
                INITIAL_CAPACITY * std::mem::size_of::<ImageInstance>(),
            ),
            picture_capacity: INITIAL_CAPACITY,
            composite: buffer(
                device,
                "clover.composite-instance",
                std::mem::size_of::<ImageInstance>() * 4,
            ),
            pool: LayerPool::new(device, format),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        size: (u32, u32),
        list: &DrawList,
        atlas: &mut Atlas,
        fonts: &Fonts,
        images: &mut Images,
    ) {
        images.begin_frame();
        let clips = list.clip_bounds();
        let shapes = list.clip_shapes();
        let mut collected = collect(device, queue, list, &clips, &shapes, atlas, fonts, images);
        if atlas.full {
            atlas.reset();
            collected = collect(device, queue, list, &clips, &shapes, atlas, fonts, images);
        }
        let Collected {
            shapes,
            mut glyphs,
            mut colours,
            pictures,
            batches,
            unsupported: _,
        } = collected;

        let inverse = 1.0 / atlas.mask.size as f32;
        for glyph in &mut glyphs {
            glyph.uv = glyph.uv.map(|value| value * inverse);
        }
        let inverse = 1.0 / atlas.colour.size as f32;
        for glyph in &mut colours {
            glyph.uv = glyph.uv.map(|value| value * inverse);
        }
        if atlas.generation() != self.generation {
            self.bind_group = bind_group(device, &self.layout, &self.globals, atlas);
            self.generation = atlas.generation();
        }

        if shapes.len() > self.shape_capacity {
            self.shape_capacity = shapes.len().next_power_of_two();
            self.shapes = buffer(
                device,
                "clover.shape-instances",
                self.shape_capacity * std::mem::size_of::<ShapeInstance>(),
            );
        }
        if glyphs.len() > self.glyph_capacity {
            self.glyph_capacity = glyphs.len().next_power_of_two();
            self.glyphs = buffer(
                device,
                "clover.glyph-instances",
                self.glyph_capacity * std::mem::size_of::<GlyphInstance>(),
            );
        }
        if colours.len() > self.colour_capacity {
            self.colour_capacity = colours.len().next_power_of_two();
            self.colours = buffer(
                device,
                "clover.colour-instances",
                self.colour_capacity * std::mem::size_of::<GlyphInstance>(),
            );
        }
        if pictures.len() > self.picture_capacity {
            self.picture_capacity = pictures.len().next_power_of_two();
            self.pictures = buffer(
                device,
                "clover.image-instances",
                self.picture_capacity * std::mem::size_of::<ImageInstance>(),
            );
        }
        if !pictures.is_empty() {
            queue.write_buffer(&self.pictures, 0, bytemuck::cast_slice(&pictures));
        }
        queue.write_buffer(
            &self.globals,
            0,
            bytemuck::bytes_of(&Globals {
                size: [size.0 as f32, size.1 as f32],
                pad: [0.0; 2],
            }),
        );
        if !shapes.is_empty() {
            queue.write_buffer(&self.shapes, 0, bytemuck::cast_slice(&shapes));
        }
        if !glyphs.is_empty() {
            queue.write_buffer(&self.glyphs, 0, bytemuck::cast_slice(&glyphs));
        }
        if !colours.is_empty() {
            queue.write_buffer(&self.colours, 0, bytemuck::cast_slice(&colours));
        }

        let has_effects = batches.iter().any(|b| {
            matches!(
                b,
                Batch::LayerBegin(_) | Batch::LayerEnd | Batch::BackdropBlur(_)
            )
        });
        let has_blur = batches.iter().any(|b| matches!(b, Batch::BackdropBlur(_)));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if !has_effects {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clover.frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: list.clear[0] * list.clear[3],
                            g: list.clear[1] * list.clear[3],
                            b: list.clear[2] * list.clear[3],
                            a: list.clear[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            for batch in &batches {
                match batch {
                    Batch::Shapes(range) => {
                        pass.set_pipeline(&self.shape_pipeline);
                        pass.set_vertex_buffer(0, self.shapes.slice(..));
                        pass.draw(0..6, range.clone());
                    }
                    Batch::Glyphs(range) => {
                        pass.set_pipeline(&self.glyph_pipeline);
                        pass.set_vertex_buffer(0, self.glyphs.slice(..));
                        pass.draw(0..6, range.clone());
                    }
                    Batch::Colours(range) => {
                        pass.set_pipeline(&self.colour_pipeline);
                        pass.set_vertex_buffer(0, self.colours.slice(..));
                        pass.draw(0..6, range.clone());
                    }
                    Batch::Images(range, id) => {
                        let Some(group) = images.bind_group(*id) else {
                            continue;
                        };
                        pass.set_pipeline(&self.image_pipeline);
                        pass.set_bind_group(1, group, &[]);
                        pass.set_vertex_buffer(0, self.pictures.slice(..));
                        pass.draw(0..6, range.clone());
                    }
                    Batch::LayerBegin(_) | Batch::LayerEnd | Batch::BackdropBlur(_) => {}
                }
            }
        } else {
            self.pool.prepare(size);
            if has_blur && self.pool.scene.is_none() {
                self.pool.scene = Some(self.pool.make(device, "clover.scene"));
            }
            if has_blur && self.pool.backdrop_copy.is_none() {
                self.pool.backdrop_copy = Some(self.pool.make(device, "clover.backdrop-copy"));
            }
            if has_blur && self.pool.blur_temp.is_none() {
                self.pool.blur_temp = Some(self.pool.make(device, "clover.blur-temp"));
            }

            let clear_color = wgpu::Color {
                r: list.clear[0] * list.clear[3],
                g: list.clear[1] * list.clear[3],
                b: list.clear[2] * list.clear[3],
                a: list.clear[3],
            };
            let mut base_cleared = false;
            let mut layer_stack: Vec<(usize, bool)> = Vec::new();
            let mut composite_instances: Vec<ImageInstance> = Vec::new();

            let mut blur_instances: Vec<ImageInstance> = Vec::new();
            let (fw, fh) = (size.0.max(1) as f32, size.1.max(1) as f32);

            enum Op {
                Draw(usize),
                PushLayer(usize),
                PopLayer(usize),
                Blur(usize),
            }
            let mut ops = Vec::with_capacity(batches.len());
            let mut temp_stack: Vec<LayerDesc> = Vec::new();
            for (idx, batch) in batches.iter().enumerate() {
                match batch {
                    Batch::LayerBegin(desc) => {
                        let depth = temp_stack.len();
                        self.pool.ensure_layer(device, depth);
                        temp_stack.push(LayerDesc {
                            rect: desc.rect,
                            radii: desc.radii,
                            smoothing: desc.smoothing,
                            opacity: desc.opacity,
                            clip: desc.clip,
                            clip_shape: desc.clip_shape,
                            clip_radii: desc.clip_radii,
                            matrix: desc.matrix,
                            offset: desc.offset,
                        });
                        ops.push(Op::PushLayer(depth));
                    }
                    Batch::LayerEnd => {
                        if let Some(desc) = temp_stack.pop() {
                            let ci = composite_instances.len();
                            composite_instances.push(ImageInstance {
                                rect: desc.rect,
                                shape: desc.rect,
                                radii: desc.radii,
                                uv: [
                                    desc.rect[0] / fw,
                                    desc.rect[1] / fh,
                                    (desc.rect[0] + desc.rect[2]) / fw,
                                    (desc.rect[1] + desc.rect[3]) / fh,
                                ],
                                tint: [desc.opacity; 4],
                                clip: desc.clip,
                                params: [desc.smoothing, 0.0, 0.0, 0.0],
                                matrix: desc.matrix,
                                offset: desc.offset,
                                clip_shape: desc.clip_shape,
                                clip_radii: desc.clip_radii,
                            });
                            ops.push(Op::PopLayer(ci));
                        }
                    }
                    Batch::BackdropBlur(desc) => {
                        let bi = blur_instances.len();
                        let [rx, ry, rw, rh] = desc.rect;
                        let corners = [
                            [rx, ry],
                            [rx + rw, ry],
                            [rx, ry + rh],
                            [rx + rw, ry + rh],
                        ];
                        let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
                        let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
                        for [cx, cy] in corners {
                            let px = desc.matrix[0] * cx + desc.matrix[2] * cy + desc.offset[0];
                            let py = desc.matrix[1] * cx + desc.matrix[3] * cy + desc.offset[1];
                            min_x = min_x.min(px);
                            min_y = min_y.min(py);
                            max_x = max_x.max(px);
                            max_y = max_y.max(py);
                        }
                        let pad = desc.blur.ceil() + 2.0;
                        let ramp_from = if desc.ramp < 0.0 { max_y } else { min_y };
                        let x0 = (min_x - pad).clamp(0.0, fw);
                        let y0 = (min_y - pad).clamp(0.0, fh);
                        let x1 = (max_x + pad).clamp(0.0, fw);
                        let y1 = (max_y + pad).clamp(0.0, fh);
                        let pass1_rect = [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)];
                        let pass1_uv = [x0 / fw, y0 / fh, x1 / fw, y1 / fh];
                        blur_instances.push(ImageInstance {
                            rect: pass1_rect,
                            shape: pass1_rect,
                            radii: [0.0; 4],
                            uv: pass1_uv,
                            tint: [0.0; 4],
                            clip: NO_CLIP,
                            params: [0.0, desc.blur, 1.0, 0.0],
                            matrix: IDENTITY,
                            offset: [0.0, 0.0, ramp_from, desc.ramp],
                            clip_shape: [0.0; 4],
                            clip_radii: [0.0; 4],
                        });
                        blur_instances.push(ImageInstance {
                            rect: desc.rect,
                            shape: desc.rect,
                            radii: desc.radii,
                            uv: [
                                desc.rect[0] / fw,
                                desc.rect[1] / fh,
                                (desc.rect[0] + desc.rect[2]) / fw,
                                (desc.rect[1] + desc.rect[3]) / fh,
                            ],
                            tint: desc.tint,
                            clip: desc.clip,
                            params: [desc.smoothing, desc.blur, 0.0, 1.0],
                            matrix: desc.matrix,
                            offset: [desc.offset[0], desc.offset[1], ramp_from, desc.ramp],
                            clip_shape: desc.clip_shape,
                            clip_radii: desc.clip_radii,
                        });
                        ops.push(Op::Blur(bi));
                    }
                    _ => ops.push(Op::Draw(idx)),
                }
            }
            if has_blur {
                composite_instances.push(ImageInstance {
                    rect: [0.0, 0.0, fw, fh],
                    shape: [0.0, 0.0, fw, fh],
                    radii: [0.0; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tint: [1.0; 4],
                    clip: NO_CLIP,
                    params: [0.0; 4],
                    matrix: IDENTITY,
                    offset: NO_OFFSET,
                    clip_shape: [0.0; 4],
                    clip_radii: [0.0; 4],
                });
            }
            let total_comp = composite_instances.len() + blur_instances.len();
            if total_comp > 0 {
                let needed = total_comp * std::mem::size_of::<ImageInstance>();
                if needed > self.composite.size() as usize {
                    self.composite = buffer(device, "clover.composite-instance", needed);
                }
                let mut all = Vec::with_capacity(total_comp);
                all.extend_from_slice(&composite_instances);
                all.extend_from_slice(&blur_instances);
                queue.write_buffer(&self.composite, 0, bytemuck::cast_slice(&all));
            }
            let blur_base = composite_instances.len() as u32;

            {
                let mut i = 0;
                while i < ops.len() {
                    let target_view: &wgpu::TextureView =
                        if let Some(&(depth, _)) = layer_stack.last() {
                            &self.pool.layers[depth].view
                        } else if has_blur {
                            &self.pool.scene.as_ref().unwrap().view
                        } else {
                            view
                        };
                    let load = if let Some(&(_, cleared)) = layer_stack.last() {
                        if cleared {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        }
                    } else if base_cleared {
                        wgpu::LoadOp::Load
                    } else {
                        base_cleared = true;
                        wgpu::LoadOp::Clear(clear_color)
                    };
                    if let Some(top) = layer_stack.last_mut() {
                        top.1 = true;
                    }

                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("clover.multipass"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: target_view,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load,
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            ..Default::default()
                        });
                        pass.set_bind_group(0, &self.bind_group, &[]);
                        while i < ops.len() {
                            match ops[i] {
                                Op::Draw(bidx) => {
                                    match &batches[bidx] {
                                        Batch::Shapes(range) => {
                                            pass.set_pipeline(&self.shape_pipeline);
                                            pass.set_vertex_buffer(0, self.shapes.slice(..));
                                            pass.draw(0..6, range.clone());
                                        }
                                        Batch::Glyphs(range) => {
                                            pass.set_pipeline(&self.glyph_pipeline);
                                            pass.set_vertex_buffer(0, self.glyphs.slice(..));
                                            pass.draw(0..6, range.clone());
                                        }
                                        Batch::Colours(range) => {
                                            pass.set_pipeline(&self.colour_pipeline);
                                            pass.set_vertex_buffer(0, self.colours.slice(..));
                                            pass.draw(0..6, range.clone());
                                        }
                                        Batch::Images(range, id) => {
                                            if let Some(group) = images.bind_group(*id) {
                                                pass.set_pipeline(&self.image_pipeline);
                                                pass.set_bind_group(1, group, &[]);
                                                pass.set_vertex_buffer(0, self.pictures.slice(..));
                                                pass.draw(0..6, range.clone());
                                            }
                                        }
                                        _ => {}
                                    }
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                    }

                    if i < ops.len() {
                        match ops[i] {
                            Op::PushLayer(depth) => {
                                layer_stack.push((depth, false));
                                i += 1;
                            }
                            Op::PopLayer(ci) => {
                                let Some((depth, _)) = layer_stack.pop() else {
                                    i += 1;
                                    continue;
                                };
                                let parent_view: &wgpu::TextureView =
                                    if let Some(&(pd, _)) = layer_stack.last() {
                                        &self.pool.layers[pd].view
                                    } else if has_blur {
                                        &self.pool.scene.as_ref().unwrap().view
                                    } else {
                                        view
                                    };
                                let parent_load = if let Some(top) = layer_stack.last_mut() {
                                    let was = top.1;
                                    top.1 = true;
                                    if was {
                                        wgpu::LoadOp::Load
                                    } else {
                                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                                    }
                                } else if base_cleared {
                                    wgpu::LoadOp::Load
                                } else {
                                    base_cleared = true;
                                    wgpu::LoadOp::Clear(clear_color)
                                };
                                let mut pass =
                                    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                        label: Some("clover.layer-composite"),
                                        color_attachments: &[Some(
                                            wgpu::RenderPassColorAttachment {
                                                view: parent_view,
                                                depth_slice: None,
                                                resolve_target: None,
                                                ops: wgpu::Operations {
                                                    load: parent_load,
                                                    store: wgpu::StoreOp::Store,
                                                },
                                            },
                                        )],
                                        ..Default::default()
                                    });
                                pass.set_bind_group(0, &self.bind_group, &[]);
                                pass.set_pipeline(&self.image_pipeline);
                                pass.set_bind_group(1, &self.pool.layers[depth].bind_group, &[]);
                                pass.set_vertex_buffer(0, self.composite.slice(..));
                                pass.draw(0..6, ci as u32..ci as u32 + 1);
                                i += 1;
                            }
                            Op::Blur(bi) => {
                                let src_tex = if let Some(&(depth, _)) = layer_stack.last() {
                                    &self.pool.layers[depth].texture
                                } else {
                                    &self.pool.scene.as_ref().unwrap().texture
                                };
                                let copy_target = self.pool.backdrop_copy.as_ref().unwrap();
                                encoder.copy_texture_to_texture(
                                    src_tex.as_image_copy(),
                                    copy_target.texture.as_image_copy(),
                                    wgpu::Extent3d {
                                        width: size.0.max(1),
                                        height: size.1.max(1),
                                        depth_or_array_layers: 1,
                                    },
                                );
                                let temp = self.pool.blur_temp.as_ref().unwrap();
                                {
                                    let mut pass =
                                        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                            label: Some("clover.blur-h"),
                                            color_attachments: &[Some(
                                                wgpu::RenderPassColorAttachment {
                                                    view: &temp.view,
                                                    depth_slice: None,
                                                    resolve_target: None,
                                                    ops: wgpu::Operations {
                                                        load: wgpu::LoadOp::Clear(
                                                            wgpu::Color::TRANSPARENT,
                                                        ),
                                                        store: wgpu::StoreOp::Store,
                                                    },
                                                },
                                            )],
                                            ..Default::default()
                                        });
                                    pass.set_bind_group(0, &self.bind_group, &[]);
                                    pass.set_pipeline(&self.blur_pipeline);
                                    pass.set_bind_group(1, &copy_target.bind_group, &[]);
                                    pass.set_vertex_buffer(0, self.composite.slice(..));
                                    pass.draw(
                                        0..6,
                                        blur_base + bi as u32..blur_base + bi as u32 + 1,
                                    );
                                }
                                let dst_view = if let Some(&(depth, _)) = layer_stack.last() {
                                    &self.pool.layers[depth].view
                                } else {
                                    &self.pool.scene.as_ref().unwrap().view
                                };
                                {
                                    let mut pass =
                                        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                            label: Some("clover.blur-v"),
                                            color_attachments: &[Some(
                                                wgpu::RenderPassColorAttachment {
                                                    view: dst_view,
                                                    depth_slice: None,
                                                    resolve_target: None,
                                                    ops: wgpu::Operations {
                                                        load: wgpu::LoadOp::Load,
                                                        store: wgpu::StoreOp::Store,
                                                    },
                                                },
                                            )],
                                            ..Default::default()
                                        });
                                    pass.set_bind_group(0, &self.bind_group, &[]);
                                    pass.set_pipeline(&self.blur_pipeline);
                                    pass.set_bind_group(1, &temp.bind_group, &[]);
                                    pass.set_vertex_buffer(0, self.composite.slice(..));
                                    pass.draw(
                                        0..6,
                                        blur_base + bi as u32 + 1..blur_base + bi as u32 + 2,
                                    );
                                }
                                i += 1;
                            }
                            Op::Draw(_) => {}
                        }
                    }
                }

                if has_blur {
                    let final_idx = composite_instances.len() as u32 - 1;
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("clover.scene-present"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    pass.set_pipeline(&self.image_pipeline);
                    pass.set_bind_group(1, &self.pool.scene.as_ref().unwrap().bind_group, &[]);
                    pass.set_vertex_buffer(0, self.composite.slice(..));
                    pass.draw(0..6, final_idx..final_idx + 1);
                }
                if !base_cleared {
                    let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("clover.clear"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(clear_color),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                }
            }
        }
        queue.submit([encoder.finish()]);
    }
}
