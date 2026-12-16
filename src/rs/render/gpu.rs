use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
    sync::Arc,
};

use winit::window::Window;

use crate::{atlas::Atlas, drawlist::DrawList, fonts::Fonts, images::Images, render::Renderer};

const SNAPSHOT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub struct Gpu {
    #[cfg(target_os = "android")]
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: Option<Target>,
    renderers: HashMap<wgpu::TextureFormat, Renderer>,
    atlas: Atlas,
    fonts: Rc<RefCell<Fonts>>,
    images: Rc<RefCell<Images>>,
    warned: BTreeSet<&'static str>,
}

struct Target {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

async fn open_device(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        })
        .await
        .map_err(|err| err.to_string())?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::default().or_worse_values_from(&adapter.limits()),
            ..Default::default()
        })
        .await
        .map_err(|err| err.to_string())?;
    Ok((adapter, device, queue))
}

impl Gpu {
    pub fn window(
        window: Arc<Window>,
        fonts: Rc<RefCell<Fonts>>,
        images: Rc<RefCell<Images>>,
        transparent: bool,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|err| err.to_string())?;
        let (adapter, device, queue) = pollster::block_on(open_device(&instance, Some(&surface)))?;
        let size = crate::platform::chrome::drawn_size(&window);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface is not supported by the adapter")?;
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(format) = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| !format.is_srgb())
        {
            config.format = format;
        }
        if transparent {
            for mode in [
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::PostMultiplied,
                wgpu::CompositeAlphaMode::Inherit,
            ] {
                if capabilities.alpha_modes.contains(&mode) {
                    config.alpha_mode = mode;
                    break;
                }
            }
        }
        surface.configure(&device, &config);
        let atlas = Atlas::new(&device);
        Ok(Self {
            #[cfg(target_os = "android")]
            instance,
            device,
            queue,
            target: Some(Target { surface, config }),
            renderers: HashMap::new(),
            atlas,
            fonts,
            images,
            warned: BTreeSet::new(),
        })
    }

    pub fn headless(
        fonts: Rc<RefCell<Fonts>>,
        images: Rc<RefCell<Images>>,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (_, device, queue) = pollster::block_on(open_device(&instance, None))?;
        let atlas = Atlas::new(&device);
        Ok(Self {
            #[cfg(target_os = "android")]
            instance,
            device,
            queue,
            target: None,
            renderers: HashMap::new(),
            atlas,
            fonts,
            images,
            warned: BTreeSet::new(),
        })
    }

    #[cfg(target_os = "android")]
    pub fn detach(&mut self) -> Option<wgpu::SurfaceConfiguration> {
        self.target.take().map(|target| target.config)
    }

    #[cfg(target_os = "android")]
    pub fn attach(
        &mut self,
        window: Arc<Window>,
        mut config: wgpu::SurfaceConfiguration,
    ) -> Result<(), String> {
        let size = window.inner_size();
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|err| err.to_string())?;
        config.width = size.width.max(1);
        config.height = size.height.max(1);
        surface.configure(&self.device, &config);
        self.target = Some(Target { surface, config });
        Ok(())
    }

    pub fn size(&self) -> Option<(u32, u32)> {
        self.target
            .as_ref()
            .map(|t| (t.config.width, t.config.height))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some(target) = &mut self.target {
            target.config.width = width.max(1);
            target.config.height = height.max(1);
            target.surface.configure(&self.device, &target.config);
        }
    }

    fn draw(
        &mut self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        list: &DrawList,
    ) {
        let device = &self.device;
        let atlas = &mut self.atlas;
        let mut images = self.images.borrow_mut();
        let renderer = self
            .renderers
            .entry(format)
            .or_insert_with(|| Renderer::new(device, format, atlas, &mut images));
        let fonts = self.fonts.borrow();
        renderer.render(
            device,
            &self.queue,
            view,
            size,
            list,
            atlas,
            &fonts,
            &mut images,
        );
        if self.atlas.full {
            if self.warned.insert("glyph atlas") {
                eprintln!(
                    "the glyph atlas is full, some text was not drawn. It is cleared for the next frame"
                );
            }
            self.atlas.reset();
        }
    }

    pub fn present(&mut self, list: &DrawList) -> bool {
        let Some(target) = &mut self.target else {
            return false;
        };
        let (frame, suboptimal) = match target.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => (frame, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                target.surface.configure(&self.device, &target.config);
                return false;
            }
            _ => return false,
        };
        let format = target.config.format;
        let tex = frame.texture.size();
        let size = (tex.width, tex.height);
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.draw(&view, format, size, list);
        self.queue.present(frame);
        if suboptimal
            && let Some(target) = &mut self.target
        {
            target.surface.configure(&self.device, &target.config);
        }
        true
    }

    pub fn time_draws(
        &mut self,
        width: u32,
        height: u32,
        list: &DrawList,
        frames: u32,
    ) -> (f64, f64) {
        let (width, height, frames) = (width.max(1), height.max(1), frames.max(1));
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clover.bench"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SNAPSHOT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (mut submit, mut total) = (0.0, 0.0);
        for _ in 0..frames {
            let start = std::time::Instant::now();
            self.draw(&view, SNAPSHOT_FORMAT, (width, height), list);
            submit += start.elapsed().as_secs_f64();
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            total += start.elapsed().as_secs_f64();
        }
        (
            submit / f64::from(frames) * 1000.0,
            total / f64::from(frames) * 1000.0,
        )
    }

    pub fn snapshot(
        &mut self,
        width: u32,
        height: u32,
        list: &DrawList,
    ) -> Result<Vec<u8>, String> {
        let (width, height) = (width.max(1), height.max(1));
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clover.snapshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SNAPSHOT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.draw(&view, SNAPSHOT_FORMAT, (width, height), list);

        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clover.readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| err.to_string())?;
        let mapped = slice.get_mapped_range().map_err(|err| err.to_string())?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in mapped.chunks(padded_row as usize).take(height as usize) {
            pixels.extend_from_slice(&row[..(width * 4) as usize]);
        }
        Ok(pixels)
    }
}
