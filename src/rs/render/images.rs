use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

const MAX_SIDE: u32 = 8192;
const MAX_LOADED_SIDE: u32 = 1024;

fn limit(width: u32, height: u32, pixels: Vec<u8>, side: u32) -> (u32, u32, Vec<u8>) {
    if width.max(height) <= side {
        return (width, height, pixels);
    }
    let Some(source) = image::RgbaImage::from_raw(width, height, pixels) else {
        return (0, 0, Vec::new());
    };
    let small = image::DynamicImage::ImageRgba8(source)
        .resize(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    (small.width(), small.height(), small.into_raw())
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub images: u32,
    pub cpu_bytes: usize,
    pub gpu_bytes: usize,
}

struct Uploaded {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

pub struct AnimFrame {
    pub pixels: Vec<u8>,
    pub delay_secs: f32,
}

struct Animation {
    frames: Vec<AnimFrame>,
    current: usize,
    elapsed: f32,
    dirty: bool,
}

pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub palette: Vec<[f32; 4]>,
    pub frames: Option<Vec<AnimFrame>>,
}

struct Entry {
    width: u32,
    height: u32,
    pixels: Option<Vec<u8>>,
    uploaded: Option<Uploaded>,
    palette: Vec<[f32; 4]>,
    source: Option<PathBuf>,
    animation: Option<Animation>,
    last_used: u64,
}

pub struct Images {
    entries: Vec<Option<Entry>>,
    by_path: HashMap<PathBuf, u32>,
    gpu: Option<Shared>,
    frame_tick: u64,
    gpu_budget: usize,
}

impl Default for Images {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_path: HashMap::new(),
            gpu: None,
            frame_tick: 0,
            gpu_budget: 128 * 1024 * 1024,
        }
    }
}

struct Shared {
    layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
}

fn premultiply(data: &mut [u8]) {
    for pixel in data.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        pixel[0] = ((u32::from(pixel[0]) * alpha + 127) / 255) as u8;
        pixel[1] = ((u32::from(pixel[1]) * alpha + 127) / 255) as u8;
        pixel[2] = ((u32::from(pixel[2]) * alpha + 127) / 255) as u8;
    }
}

fn half(width: u32, height: u32, data: &[u8]) -> (u32, u32, Vec<u8>) {
    let next_width = (width / 2).max(1);
    let next_height = (height / 2).max(1);
    let mut out = Vec::with_capacity((next_width * next_height * 4) as usize);
    for y in 0..next_height {
        for x in 0..next_width {
            let x0 = (x * 2).min(width - 1);
            let x1 = (x * 2 + 1).min(width - 1);
            let y0 = (y * 2).min(height - 1);
            let y1 = (y * 2 + 1).min(height - 1);
            for channel in 0..4 {
                let sum: u32 = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
                    .iter()
                    .map(|(px, py)| u32::from(data[((py * width + px) * 4 + channel) as usize]))
                    .sum();
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    (next_width, next_height, out)
}

pub fn build_cover(source: image::RgbaImage, side: u32) -> (u32, u32, Vec<u8>) {
    let side = side.clamp(4, MAX_SIDE);
    let (width, height) = source.dimensions();
    let tall =
        ((side as f64 * height as f64 / width.max(1) as f64).round() as u32).clamp(8, side * 2);
    let out = image::DynamicImage::ImageRgba8(source)
        .resize_exact(side, tall, image::imageops::FilterType::Triangle)
        .to_rgba8()
        .into_raw();
    (side, tall, out)
}

pub fn build_veil(source: image::RgbaImage, side: u32, fade: [u8; 3]) -> (u32, u32, Vec<u8>) {
    let side = side.clamp(8, MAX_SIDE);
    let sharp = image::DynamicImage::ImageRgba8(source)
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let blurred = image::imageops::blur(&sharp, side as f32 / 14.0);
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let art_rows = ((side as f32 * 0.62) as u32).max(2);
    let extension = ((side as f32 * 0.3) as u32).max(1);
    let first = side - art_rows;
    let height = art_rows + extension;
    let mut out = Vec::with_capacity((side * height * 4) as usize);
    for row in 0..height {
        let (source_row, toward_fade, alpha) = if row < art_rows {
            let v = row as f32 / (art_rows - 1) as f32;
            let alpha = 0.92 * smooth(v / 0.45) + 0.06 * smooth((v - 0.5) / 0.5);
            (first + row, 0.5 * smooth((v - 0.35) / 0.65), alpha)
        } else {
            let t = (row - art_rows) as f32 / extension as f32;
            (side - 1, 0.5 + 0.5 * smooth(t), 0.98 * (1.0 - smooth(t)))
        };
        for x in 0..side {
            let pixel = blurred.get_pixel(x, source_row).0;
            for channel in 0..3 {
                let blurred_value = f32::from(pixel[channel]);
                let colour =
                    blurred_value + (f32::from(fade[channel]) - blurred_value) * toward_fade;
                out.push((colour * alpha).round().clamp(0.0, 255.0) as u8);
            }
            out.push((alpha * 255.0).round() as u8);
        }
    }
    (side, height, out)
}

pub fn thumbnail(width: u32, height: u32, pixels: Vec<u8>, side: u32) -> Option<Vec<u8>> {
    let source = image::RgbaImage::from_raw(width, height, pixels)?;
    Some(
        image::DynamicImage::ImageRgba8(source)
            .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
            .to_rgba8()
            .into_raw(),
    )
}

pub fn extract_palette(data: &[u8], width: u32, height: u32, count: usize) -> Vec<[f32; 4]> {
    let step = (((width * height) as f32 / 4096.0).sqrt().ceil() as usize).max(1);
    let mut points: Vec<[f32; 3]> = Vec::new();
    for y in (0..height as usize).step_by(step) {
        for x in (0..width as usize).step_by(step) {
            let index = (y * width as usize + x) * 4;
            let alpha = f32::from(data[index + 3]);
            if alpha < 128.0 {
                continue;
            }
            let scale = 255.0 / alpha;
            points.push([
                (f32::from(data[index]) * scale).min(255.0) / 255.0,
                (f32::from(data[index + 1]) * scale).min(255.0) / 255.0,
                (f32::from(data[index + 2]) * scale).min(255.0) / 255.0,
            ]);
        }
    }
    if points.is_empty() || count == 0 {
        return Vec::new();
    }
    let distance = |a: &[f32; 3], b: &[f32; 3]| -> f32 {
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
    };
    let mut centres = vec![points[0]];
    while centres.len() < count {
        let mut best = (0.0_f32, 0);
        for (index, point) in points.iter().enumerate() {
            let nearest = centres
                .iter()
                .map(|centre| distance(point, centre))
                .fold(f32::MAX, f32::min);
            if nearest > best.0 {
                best = (nearest, index);
            }
        }
        if best.0 <= 0.0 {
            break;
        }
        centres.push(points[best.1]);
    }
    let mut sizes = vec![0_usize; centres.len()];
    for _ in 0..8 {
        let mut sums = vec![[0.0_f32; 3]; centres.len()];
        sizes.iter_mut().for_each(|size| *size = 0);
        for point in &points {
            let nearest = (0..centres.len())
                .min_by(|&a, &b| {
                    distance(point, &centres[a])
                        .partial_cmp(&distance(point, &centres[b]))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            sizes[nearest] += 1;
            for channel in 0..3 {
                sums[nearest][channel] += point[channel];
            }
        }
        for (index, centre) in centres.iter_mut().enumerate() {
            if sizes[index] > 0 {
                for channel in 0..3 {
                    centre[channel] = sums[index][channel] / sizes[index] as f32;
                }
            }
        }
    }
    let total = points.len() as f32;
    let mut palette: Vec<[f32; 4]> = centres
        .iter()
        .zip(&sizes)
        .filter(|(_, size)| **size > 0)
        .map(|(centre, size)| {
            [
                centre[0] * 255.0,
                centre[1] * 255.0,
                centre[2] * 255.0,
                *size as f32 / total,
            ]
        })
        .collect();
    let score = |entry: &[f32; 4]| -> f32 {
        let high = entry[0].max(entry[1]).max(entry[2]);
        let low = entry[0].min(entry[1]).min(entry[2]);
        let saturation = if high > 0.0 { (high - low) / high } else { 0.0 };
        entry[3] * (0.25 + saturation)
    };
    palette.sort_by(|a, b| {
        score(b)
            .partial_cmp(&score(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    palette
}

pub fn decode(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let reader = image::ImageReader::open(path)
        .map_err(|err| format!("cannot open {}: {err}", path.display()))?
        .with_guessed_format()
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let mut decoded = reader
        .decode()
        .map_err(|err| format!("cannot decode {}: {err}", path.display()))?;
    if decoded.width().max(decoded.height()) > MAX_SIDE {
        decoded = decoded.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let rgba = decoded.into_rgba8();
    let (width, height) = rgba.dimensions();
    let mut data = rgba.into_raw();
    premultiply(&mut data);
    Ok((width, height, data))
}

pub fn decode_for_upload(path: &Path) -> Result<DecodedImage, String> {
    use image::AnimationDecoder;

    let reader = image::ImageReader::open(path)
        .map_err(|err| format!("cannot open {}: {err}", path.display()))?
        .with_guessed_format()
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let format = reader.format();

    let decode_frames = |frames: image::Frames<'_>| -> Result<(u32, u32, Vec<AnimFrame>), String> {
        let mut out = Vec::new();
        let (mut width, mut height) = (0, 0);
        for frame in frames {
            let frame =
                frame.map_err(|err| format!("cannot decode frame {}: {err}", path.display()))?;
            let (numer, denom) = frame.delay().numer_denom_ms();
            let delay_secs = (numer as f32 / denom.max(1) as f32 / 1000.0).max(0.02);
            let rgba = frame.into_buffer();
            let (fw, fh) = rgba.dimensions();
            let mut raw = rgba.into_raw();
            premultiply(&mut raw);
            let (lw, lh, limited) = limit(fw, fh, raw, MAX_LOADED_SIDE);
            width = lw;
            height = lh;
            out.push(AnimFrame {
                pixels: limited,
                delay_secs,
            });
        }
        Ok((width, height, out))
    };

    if format == Some(image::ImageFormat::Gif) {
        let file = std::fs::File::open(path)
            .map_err(|err| format!("cannot open {}: {err}", path.display()))?;
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
            .map_err(|err| format!("cannot decode {}: {err}", path.display()))?;
        let (width, height, frames) = decode_frames(decoder.into_frames())?;
        if frames.len() > 1 {
            let pixels = frames[0].pixels.clone();
            let palette = extract_palette(&pixels, width, height, 6);
            return Ok(DecodedImage {
                width,
                height,
                pixels,
                palette,
                frames: Some(frames),
            });
        }
    } else if format == Some(image::ImageFormat::WebP) {
        let file = std::fs::File::open(path)
            .map_err(|err| format!("cannot open {}: {err}", path.display()))?;
        if let Ok(decoder) = image::codecs::webp::WebPDecoder::new(std::io::BufReader::new(file))
            && decoder.has_animation()
        {
            let (width, height, frames) = decode_frames(decoder.into_frames())?;
            if frames.len() > 1 {
                let pixels = frames[0].pixels.clone();
                let palette = extract_palette(&pixels, width, height, 6);
                return Ok(DecodedImage {
                    width,
                    height,
                    pixels,
                    palette,
                    frames: Some(frames),
                });
            }
        }
    }

    let (width, height, pixels) = decode(path)?;
    let (width, height, pixels) = limit(width, height, pixels, MAX_LOADED_SIDE);
    let palette = extract_palette(&pixels, width, height, 6);
    Ok(DecodedImage {
        width,
        height,
        pixels,
        palette,
        frames: None,
    })
}

impl Images {
    pub fn load(&mut self, path: &Path) -> Result<(u32, u32, u32), String> {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(&id) = self.by_path.get(&key)
            && let Some(Some(entry)) = self.entries.get_mut(id as usize - 1)
        {
            if entry.width > 0 {
                return Ok((id, entry.width, entry.height));
            }
            let decoded = decode_for_upload(path)?;
            let (width, height) = (decoded.width, decoded.height);
            entry.width = width;
            entry.height = height;
            entry.pixels = Some(decoded.pixels);
            entry.palette = decoded.palette;
            entry.animation = decoded.frames.map(|frames| Animation {
                frames,
                current: 0,
                elapsed: 0.0,
                dirty: false,
            });
            return Ok((id, width, height));
        }
        let decoded = decode_for_upload(path)?;
        let (width, height) = (decoded.width, decoded.height);
        let animation = decoded.frames.map(|frames| Animation {
            frames,
            current: 0,
            elapsed: 0.0,
            dirty: false,
        });
        self.entries.push(Some(Entry {
            width,
            height,
            pixels: Some(decoded.pixels),
            uploaded: None,
            palette: decoded.palette,
            source: Some(key.clone()),
            animation,
            last_used: self.frame_tick,
        }));
        let id = self.entries.len() as u32;
        self.by_path.insert(key, id);
        Ok((id, width, height))
    }

    pub fn reserve(&mut self, path: PathBuf) -> (u32, Option<(u32, u32)>, bool) {
        let key = path.canonicalize().unwrap_or(path);
        if let Some(&id) = self.by_path.get(&key)
            && let Some(Some(entry)) = self.entries.get(id as usize - 1)
        {
            let size = (entry.width > 0).then_some((entry.width, entry.height));
            return (id, size, false);
        }
        self.entries.push(Some(Entry {
            width: 0,
            height: 0,
            pixels: None,
            uploaded: None,
            palette: Vec::new(),
            source: Some(key.clone()),
            animation: None,
            last_used: self.frame_tick,
        }));
        let id = self.entries.len() as u32;
        self.by_path.insert(key, id);
        (id, None, true)
    }

    pub fn finish_async(&mut self, id: u32, decoded: DecodedImage) -> bool {
        let Some(Some(entry)) = self.entries.get_mut((id as usize).wrapping_sub(1)) else {
            return false;
        };
        entry.width = decoded.width;
        entry.height = decoded.height;
        entry.pixels = Some(decoded.pixels);
        entry.palette = decoded.palette;
        entry.animation = decoded.frames.map(|frames| Animation {
            frames,
            current: 0,
            elapsed: 0.0,
            dirty: false,
        });
        true
    }

    pub fn fail_async(&mut self, id: u32) {
        if let Some(slot) = self.entries.get_mut((id as usize).wrapping_sub(1)) {
            *slot = None;
            self.by_path.retain(|_, value| *value != id);
        }
    }

    pub fn advance_all(&mut self, dt: f32) -> bool {
        if !dt.is_finite() || dt <= 0.0 {
            return false;
        }
        let dt = dt.min(10.0);
        let mut changed = false;
        for entry in self.entries.iter_mut().flatten() {
            if let Some(anim) = &mut entry.animation
                && anim.frames.len() > 1
            {
                anim.elapsed += dt;
                while anim.elapsed >= anim.frames[anim.current].delay_secs {
                    anim.elapsed -= anim.frames[anim.current].delay_secs;
                    anim.current = (anim.current + 1) % anim.frames.len();
                    anim.dirty = true;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn info(&self, id: u32) -> Option<(u32, u32, usize, bool)> {
        let entry = self.entries.get((id as usize).wrapping_sub(1))?.as_ref()?;
        let (frames, animated) = match &entry.animation {
            Some(anim) => (anim.frames.len(), anim.frames.len() > 1),
            None => (1, false),
        };
        Some((entry.width, entry.height, frames, animated))
    }

    pub fn cpu_pixels(&self, id: u32) -> Option<(u32, u32, Vec<u8>)> {
        let entry = self.entries.get((id as usize).wrapping_sub(1))?.as_ref()?;
        if let Some(anim) = &entry.animation {
            let frame = anim.frames.get(anim.current)?;
            return Some((entry.width, entry.height, frame.pixels.clone()));
        }
        if let Some(pixels) = &entry.pixels {
            return Some((entry.width, entry.height, pixels.clone()));
        }
        let decoded = decode_for_upload(entry.source.as_ref()?).ok()?;
        Some((decoded.width, decoded.height, decoded.pixels))
    }

    pub fn begin_frame(&mut self) {
        self.frame_tick += 1;
    }

    pub fn set_budget(&mut self, bytes: usize) {
        self.gpu_budget = bytes;
        self.evict_to_budget();
    }

    pub fn evict_to_budget(&mut self) {
        let mut total: usize = self
            .entries
            .iter()
            .flatten()
            .filter(|e| e.uploaded.is_some())
            .map(|e| (e.width as usize * e.height as usize * 4) * 4 / 3)
            .sum();
        while total > self.gpu_budget {
            let candidate = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(idx, slot)| {
                    let entry = slot.as_ref()?;
                    if entry.uploaded.is_some()
                        && entry.last_used < self.frame_tick
                        && (entry.source.is_some() || entry.animation.is_some())
                    {
                        Some((idx, entry.last_used))
                    } else {
                        None
                    }
                })
                .min_by_key(|&(_, tick)| tick);
            let Some((idx, _)) = candidate else {
                break;
            };
            if let Some(Some(entry)) = self.entries.get_mut(idx) {
                entry.uploaded = None;
                if let Some(anim) = &mut entry.animation {
                    anim.dirty = true;
                }
                total = total
                    .saturating_sub((entry.width as usize * entry.height as usize * 4) * 4 / 3);
            }
        }
    }

    pub fn create_mesh(
        &mut self,
        columns: usize,
        rows: usize,
        colours: &[[f32; 3]],
        fade_top: f32,
    ) -> Result<(u32, u32, u32), String> {
        if columns < 2 || rows < 2 || columns.checked_mul(rows) != Some(colours.len()) {
            return Err(format!(
                "a mesh gradient of {columns} by {rows} needs {} colours",
                columns * rows
            ));
        }
        const SIDE: u32 = 96;
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            let alpha = if fade_top > 0.0 {
                smooth((y as f32 / (SIDE - 1) as f32 / fade_top).clamp(0.0, 1.0))
            } else {
                1.0
            };
            let gy = y as f32 / (SIDE - 1) as f32 * (rows - 1) as f32;
            let row = (gy.floor() as usize).min(rows - 2);
            let ty = smooth(gy - row as f32);
            for x in 0..SIDE {
                let gx = x as f32 / (SIDE - 1) as f32 * (columns - 1) as f32;
                let column = (gx.floor() as usize).min(columns - 2);
                let tx = smooth(gx - column as f32);
                let at = |c: usize, r: usize| colours[r * columns + c];
                for channel in 0..3 {
                    let top =
                        at(column, row)[channel] * (1.0 - tx) + at(column + 1, row)[channel] * tx;
                    let bottom = at(column, row + 1)[channel] * (1.0 - tx)
                        + at(column + 1, row + 1)[channel] * tx;
                    let value = top * (1.0 - ty) + bottom * ty;
                    pixels.push((value * alpha).round().clamp(0.0, 255.0) as u8);
                }
                pixels.push((alpha * 255.0).round() as u8);
            }
        }
        self.entries.push(Some(Entry {
            width: SIDE,
            height: SIDE,
            pixels: Some(pixels),
            uploaded: None,
            palette: Vec::new(),
            source: None,
            animation: None,
            last_used: self.frame_tick,
        }));
        Ok((self.entries.len() as u32, SIDE, SIDE))
    }

    pub fn create_cover(&mut self, id: u32, side: u32) -> Result<(u32, u32, u32), String> {
        let entry = self
            .entries
            .get((id as usize).wrapping_sub(1))
            .and_then(|slot| slot.as_ref())
            .ok_or_else(|| format!("there is no image {id}"))?;
        let (width, height, pixels) = match &entry.pixels {
            Some(pixels) => (entry.width, entry.height, pixels.clone()),
            None => {
                let path = entry
                    .source
                    .clone()
                    .ok_or_else(|| "the image has no source to make a cover from".to_string())?;
                decode(&path)?
            }
        };
        let source = image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "the image has the wrong size".to_string())?;
        let (cover_width, cover_height, out) = build_cover(source, side);
        self.entries.push(Some(Entry {
            width: cover_width,
            height: cover_height,
            pixels: Some(out),
            uploaded: None,
            palette: Vec::new(),
            source: None,
            animation: None,
            last_used: self.frame_tick,
        }));
        Ok((self.entries.len() as u32, cover_width, cover_height))
    }

    pub fn create_veil(
        &mut self,
        id: u32,
        side: u32,
        fade: [u8; 3],
    ) -> Result<(u32, u32, u32), String> {
        let entry = self
            .entries
            .get((id as usize).wrapping_sub(1))
            .and_then(|slot| slot.as_ref())
            .ok_or_else(|| format!("there is no image {id}"))?;
        let (width, height, pixels) = match &entry.pixels {
            Some(pixels) => (entry.width, entry.height, pixels.clone()),
            None => {
                let path = entry
                    .source
                    .clone()
                    .ok_or_else(|| "the image has no source to make a cover from".to_string())?;
                decode(&path)?
            }
        };
        let source = image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "the image has the wrong size".to_string())?;
        let (veil_width, veil_height, out) = build_veil(source, side, fade);
        self.entries.push(Some(Entry {
            width: veil_width,
            height: veil_height,
            pixels: Some(out),
            uploaded: None,
            palette: Vec::new(),
            source: None,
            animation: None,
            last_used: self.frame_tick,
        }));
        Ok((self.entries.len() as u32, veil_width, veil_height))
    }

    pub fn add_raw(&mut self, width: u32, height: u32, pixels: Vec<u8>) -> u32 {
        self.entries.push(Some(Entry {
            width,
            height,
            pixels: Some(pixels),
            uploaded: None,
            palette: Vec::new(),
            source: None,
            animation: None,
            last_used: self.frame_tick,
        }));
        self.entries.len() as u32
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::default();
        for entry in self.entries.iter().flatten() {
            stats.images += 1;
            stats.cpu_bytes += entry.pixels.as_ref().map_or(0, Vec::len);
            if entry.uploaded.is_some() {
                stats.gpu_bytes += (entry.width as usize * entry.height as usize * 4) * 4 / 3;
            }
        }
        stats
    }

    pub fn unload(&mut self, id: u32) {
        if let Some(slot) = self.entries.get_mut((id as usize).wrapping_sub(1)) {
            *slot = None;
            self.by_path.retain(|_, value| *value != id);
        }
    }

    pub fn palette(&self, id: u32) -> Option<&[[f32; 4]]> {
        self.entries
            .get((id as usize).wrapping_sub(1))?
            .as_ref()
            .map(|entry| entry.palette.as_slice())
    }

    pub fn size(&self, id: u32) -> Option<(u32, u32)> {
        self.entries
            .get((id as usize).wrapping_sub(1))?
            .as_ref()
            .map(|entry| (entry.width, entry.height))
    }

    pub fn layout(&mut self, device: &wgpu::Device) -> &wgpu::BindGroupLayout {
        &self.shared(device).layout
    }

    fn shared(&mut self, device: &wgpu::Device) -> &Shared {
        self.gpu.get_or_insert_with(|| {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("clover.images"),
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
                label: Some("clover.images.linear"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            });
            let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("clover.images.nearest"),
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            });
            Shared {
                layout,
                linear,
                nearest,
            }
        })
    }

    pub fn ensure(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, id: u32) -> bool {
        let index = (id as usize).wrapping_sub(1);
        let tick = self.frame_tick;
        enum Action {
            Ready,
            UpdateAnim(u32, u32, Vec<u8>),
            Upload,
        }
        let action = match self.entries.get_mut(index) {
            Some(Some(entry)) => {
                entry.last_used = tick;
                if entry.uploaded.is_some() {
                    if let Some(anim) = &mut entry.animation
                        && anim.dirty
                    {
                        anim.dirty = false;
                        Action::UpdateAnim(
                            entry.width,
                            entry.height,
                            anim.frames[anim.current].pixels.clone(),
                        )
                    } else {
                        Action::Ready
                    }
                } else {
                    Action::Upload
                }
            }
            _ => return false,
        };
        match action {
            Action::Ready => return true,
            Action::UpdateAnim(w, h, pixels) => {
                let Some(Some(entry)) = self.entries.get(index) else {
                    return false;
                };
                let Some(uploaded) = &entry.uploaded else {
                    return false;
                };
                let levels = 32 - w.max(h).leading_zeros();
                let (mut width, mut height, mut data) = (w, h, pixels);
                for level in 0..levels {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &uploaded.texture,
                            mip_level: level,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        &data,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width * 4),
                            rows_per_image: Some(height),
                        },
                        wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                    );
                    if level + 1 < levels {
                        (width, height, data) = half(width, height, &data);
                    }
                }
                return true;
            }
            Action::Upload => {}
        }
        self.shared(device);
        let shared = self.gpu.as_ref().expect("shared bindings were just made");
        let Some(Some(entry)) = self.entries.get_mut(index) else {
            return false;
        };
        if entry.width == 0 || entry.height == 0 {
            return false;
        }
        let pixels = if let Some(pixels) = entry.pixels.take() {
            pixels
        } else if let Some(anim) = &entry.animation {
            anim.frames[anim.current].pixels.clone()
        } else if let Some(source) = &entry.source {
            let Ok(decoded) = decode_for_upload(source) else {
                return false;
            };
            if decoded.width != entry.width || decoded.height != entry.height {
                entry.width = decoded.width;
                entry.height = decoded.height;
            }
            decoded.pixels
        } else {
            return false;
        };
        let levels = 32 - entry.width.max(entry.height).leading_zeros();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clover.image"),
            size: wgpu::Extent3d {
                width: entry.width,
                height: entry.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (mut width, mut height, mut data) = (entry.width, entry.height, pixels);
        for level in 0..levels {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            if level + 1 < levels {
                (width, height, data) = half(width, height, &data);
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clover.image"),
            layout: &shared.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shared.linear),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shared.nearest),
                },
            ],
        });
        entry.uploaded = Some(Uploaded {
            texture,
            bind_group,
        });
        self.evict_to_budget();
        true
    }

    pub fn bind_group(&self, id: u32) -> Option<&wgpu::BindGroup> {
        self.entries
            .get((id as usize).wrapping_sub(1))?
            .as_ref()?
            .uploaded
            .as_ref()
            .map(|uploaded| &uploaded.bind_group)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn large_art_is_shrunk_and_small_art_is_kept() {
        let (width, height, pixels) = super::limit(3000, 1500, vec![7; 3000 * 1500 * 4], 1024);
        assert_eq!((width, height), (1024, 512));
        assert_eq!(pixels.len(), 1024 * 512 * 4);
        let (width, height, pixels) = super::limit(300, 200, vec![1; 300 * 200 * 4], 1024);
        assert_eq!((width, height, pixels.len()), (300, 200, 300 * 200 * 4));
    }

    use super::*;

    #[test]
    fn a_cover_can_be_made_after_the_image_was_uploaded() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/images/gradient.png");
        let mut images = Images::default();
        let (id, source_width, source_height) = images.load(&path).expect("load the test image");
        images.entries[id as usize - 1]
            .as_mut()
            .expect("the entry exists")
            .pixels
            .take();
        let (cover, width, height) = images.create_cover(id, 64).expect("make a cover");
        assert_ne!(cover, id);
        // The whole picture, 64 wide and as high as its own proportions make it.
        assert_eq!(width, 64);
        assert_eq!(
            height,
            (64.0 * source_height as f64 / source_width as f64).round() as u32
        );
        let pixels = images.entries[cover as usize - 1]
            .as_ref()
            .and_then(|entry| entry.pixels.as_ref())
            .expect("the cover has pixels");
        assert_eq!(pixels[3], 255);
        assert_eq!(pixels[((height - 1) * 64 * 4 + 3) as usize], 255);
    }

    #[test]
    fn a_cover_keeps_the_proportions_of_the_picture() {
        let wide = image::RgbaImage::from_pixel(160, 90, image::Rgba([10, 20, 30, 255]));
        let (width, height, pixels) = build_cover(wide, 64);
        assert_eq!((width, height), (64, 36));
        assert_eq!(pixels.len(), 64 * 36 * 4);
        let tall = image::RgbaImage::from_pixel(50, 100, image::Rgba([1, 2, 3, 255]));
        assert_eq!(build_cover(tall, 64).1, 128);
        // A very tall picture is limited to twice its width.
        let strip = image::RgbaImage::from_pixel(10, 100, image::Rgba([1, 2, 3, 255]));
        assert_eq!(build_cover(strip, 64).1, 128);
        let square = image::RgbaImage::from_pixel(80, 80, image::Rgba([1, 2, 3, 255]));
        assert_eq!(build_cover(square, 64).0, 64);
    }

    #[test]
    fn animation_advances_and_wraps() {
        let mut images = Images::default();
        let (id, _, _) = images.reserve(PathBuf::from("anim.gif"));
        assert!(images.finish_async(
            id,
            DecodedImage {
                width: 2,
                height: 2,
                pixels: vec![0; 16],
                palette: Vec::new(),
                frames: Some(vec![
                    AnimFrame {
                        pixels: vec![1; 16],
                        delay_secs: 0.1,
                    },
                    AnimFrame {
                        pixels: vec![2; 16],
                        delay_secs: 0.1,
                    },
                ]),
            }
        ));
        assert!(!images.advance_all(0.05));
        assert!(images.advance_all(0.06));
        assert_eq!(images.info(id), Some((2, 2, 2, true)));
        assert!(images.advance_all(0.1));
    }

    #[test]
    fn reserve_and_fail_async_cleans_up() {
        let mut images = Images::default();
        let (id, size, _) = images.reserve(PathBuf::from("missing.png"));
        assert_eq!(size, None);
        images.fail_async(id);
        assert_eq!(images.info(id), None);
    }
}
