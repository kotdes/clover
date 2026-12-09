use alloc::{vec, vec::Vec};

use libm::{ceilf, cosf, exp, fabsf, floorf, powf, roundf, sinf};

use crate::drawlist::{DrawList, Item, Kind, NONE, unpack};

pub struct Bitmap<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub colour: bool,
    pub data: &'a [u8],
}

pub struct Picture<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

pub trait Resources {
    /// `sub` holds the quarter-pixel offsets: x in bits 0 and 1, y in bits 2 and 3.
    fn glyph(&mut self, font: u32, glyph: u32, size: f32, sub: u8) -> Option<Bitmap<'_>>;
    fn picture(&mut self, id: u32) -> Option<Picture<'_>>;
    /// How much of a glyph's coverage shows, for text that needs `power`. A host that draws many strips can
    /// keep what this returns, because it depends only on `power`.
    fn gamma(&mut self, power: f32) -> [f32; 256] {
        gamma_curve(power)
    }
    
    fn linear(&self, _font: u32) -> bool {
        false
    }
    /// Whether gradients are dithered, for a screen that has fewer than 8 bits for each colour.
    fn dither(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Region {
    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0).max(0) as usize
    }

    pub fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0).max(0) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn intersect(&self, other: Region) -> Region {
        Region::new(
            self.x0.max(other.x0),
            self.y0.max(other.y0),
            self.x1.min(other.x1),
            self.y1.min(other.y1),
        )
    }

    pub fn union(&self, other: Region) -> Region {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return *self;
        }
        Region::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }

    pub(crate) fn around(x0: f32, y0: f32, x1: f32, y1: f32) -> Region {
        Region::new(
            floorf(x0) as i32,
            floorf(y0) as i32,
            ceilf(x1) as i32,
            ceilf(y1) as i32,
        )
    }
}

type Colour = [f32; 4];

struct Surface {
    region: Region,
    pixels: Vec<[u8; 4]>,
    dither: bool,
}

/// The 4 by 4 ordered dither pattern, from -0.5 to just under 0.5.
fn dither_at(x: f32, y: f32) -> f32 {
    const BAYER: [f32; 16] = [
        0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
    ];
    let column = (round_down(x) & 3) as usize;
    let row = (round_down(y) & 3) as usize;
    (BAYER[row * 4 + column] + 0.5) / 16.0 - 0.5
}

/// The chip (the only RISC-V target) has a square root instruction, and its answer is the correctly rounded one that libm gives too.
#[cfg(target_arch = "riscv32")]
fn sqrtf(x: f32) -> f32 {
    let root: f32;
    // SAFETY: a single floating point instruction that touches no memory.
    unsafe {
        core::arch::asm!("fsqrt.s {0}, {1}", out(freg) root, in(freg) x, options(pure, nomem, nostack));
    }
    root
}

#[cfg(not(target_arch = "riscv32"))]
fn sqrtf(x: f32) -> f32 {
    libm::sqrtf(x)
}

/// `floorf(x) as i32`, without a library call.
fn round_down(x: f32) -> i32 {
    let truncated = x as i32;
    if (truncated as f32) > x { truncated - 1 } else { truncated }
}

impl Surface {
    fn blend(&mut self, x: i32, y: i32, source: Colour) {
        if source[3] <= 0.0 && source[0] <= 0.0 && source[1] <= 0.0 && source[2] <= 0.0 {
            return;
        }
        let at =
            (y - self.region.y0) as usize * self.region.width() + (x - self.region.x0) as usize;
        let target = &mut self.pixels[at];
        let keep = 1.0 - source[3];
        if keep == 0.0 {
            // Nothing shows through: what was below is multiplied by zero.
            *target = source.map(|channel| (channel * 255.0 + 0.5).clamp(0.0, 255.0) as u8);
            return;
        }
        for channel in 0..4 {
            let value = source[channel] * 255.0 + f32::from(target[channel]) * keep;
            target[channel] = (value + 0.5).clamp(0.0, 255.0) as u8;
        }
    }

    fn blend_span(&mut self, x0: i32, x1: i32, y: i32, source: Colour) {
        if x1 <= x0 || source.iter().all(|channel| *channel <= 0.0) {
            return;
        }
        let start =
            (y - self.region.y0) as usize * self.region.width() + (x0 - self.region.x0) as usize;
        let span = &mut self.pixels[start..start + (x1 - x0) as usize];
        let keep = 1.0 - source[3];
        let over = |below: [u8; 4]| -> [u8; 4] {
            core::array::from_fn(|channel| {
                let value = source[channel] * 255.0 + f32::from(below[channel]) * keep;
                (value + 0.5).clamp(0.0, 255.0) as u8
            })
        };
        if keep == 0.0 {
            span.fill(over([0; 4]));
            return;
        }
        let mut below = span[0];
        let mut result = over(below);
        for pixel in span {
            if *pixel != below {
                below = *pixel;
                result = over(below);
            }
            *pixel = result;
        }
    }
}

#[derive(Clone, Copy)]
struct Inverse {
    m: [f32; 6],
    width: f32,
}

impl Inverse {
    const IDENTITY: Inverse = Inverse {
        m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        width: 1.0,
    };

    fn of(list: &DrawList, item: &Item) -> Option<Inverse> {
        let index = item.transform();
        if index == 0 {
            return Some(Self::IDENTITY);
        }
        let [a, b, c, d, tx, ty] = list.transforms[index as usize - 1];
        let det = a * d - b * c;
        if fabsf(det) < 1.0e-8 {
            return None;
        }
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Some(Inverse {
            m: [ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)],
            width: 1.0 / sqrtf(fabsf(det)),
        })
    }

    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, tx, ty] = self.m;
        (a * x + c * y + tx, b * x + d * y + ty)
    }
}

pub(crate) fn placed_bounds(list: &DrawList, item: &Item, rect: [f32; 4], pad: f32) -> Region {
    let [x, y, w, h] = rect;
    let corners = [
        (x - pad, y - pad),
        (x + w + pad, y - pad),
        (x - pad, y + h + pad),
        (x + w + pad, y + h + pad),
    ];
    let index = item.transform();
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (px, py) in corners {
        let (px, py) = if index == 0 {
            (px, py)
        } else {
            let [a, b, c, d, tx, ty] = list.transforms[index as usize - 1];
            (a * px + c * py + tx, b * px + d * py + ty)
        };
        bounds = [
            bounds[0].min(px),
            bounds[1].min(py),
            bounds[2].max(px),
            bounds[3].max(py),
        ];
    }
    Region::around(bounds[0], bounds[1], bounds[2], bounds[3])
}

pub(crate) fn shadow_pad(item: &Item) -> f32 {
    if item.kind == Kind::Shadow {
        f32::from_bits(item.a).max(0.0) * 1.5 + f32::from_bits(item.b).max(0.0) + 1.0
    } else {
        1.0
    }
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

#[derive(Clone, Copy)]
struct Shape {
    centre: (f32, f32),
    half: (f32, f32),
    radii: [f32; 4],
    smoothing: f32,
}

impl Shape {
    fn new(rect: [f32; 4], radii: [f32; 4], smoothing: f32) -> Self {
        let [x, y, w, h] = rect;
        Self {
            centre: (x + w * 0.5, y + h * 0.5),
            half: (w * 0.5, h * 0.5),
            radii: clamp_radii(radii, w, h),
            smoothing,
        }
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        let (px, py) = (x - self.centre.0, y - self.centre.1);
        let [tl, tr, br, bl] = self.radii;
        let radius = match (px > 0.0, py > 0.0) {
            (false, false) => tl,
            (true, false) => tr,
            (true, true) => br,
            (false, true) => bl,
        };
        let radius = (radius * (1.0 + 0.35 * self.smoothing)).min(self.half.0.min(self.half.1));
        let qx = fabsf(px) - self.half.0 + radius;
        let qy = fabsf(py) - self.half.1 + radius;
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        let corner = if ox <= 0.0 || oy <= 0.0 {
            ox + oy
        } else if self.smoothing > 0.001 {
            let n = 2.0 + 3.0 * self.smoothing;
            powf(powf(ox, n) + powf(oy, n), 1.0 / n)
        } else {
            sqrtf(ox * ox + oy * oy)
        };
        qx.max(qy).min(0.0) + corner - radius
    }
}

impl Shape {
    fn run(&self, y: f32, inset: f32) -> (f32, f32) {
        let [tl, tr, br, bl] = self.radii;
        let lower = y - self.centre.1 > 0.0;
        let (left, right) = if lower { (bl, br) } else { (tl, tr) };
        let limit = self.half.0.min(self.half.1);
        // How far in from the edge the pixels of this row stop depending on where along the row they are.
        let reach = |radius: f32| {
            let radius = (radius * (1.0 + 0.35 * self.smoothing)).min(limit);
            if self.smoothing > 0.001 {
                return radius + inset;
            }
            // How far this row is from the middle of the corner's circle, when it is level with the corner.
            let across = if lower {
                y - (self.centre.1 + self.half.1 - radius)
            } else {
                (self.centre.1 - self.half.1 + radius) - y
            };
            let safe = radius - inset;
            if across <= 0.0 {
                inset
            } else if safe > across {
                // Up to this circle's edge, inset, the pixels of the row are all inside the shape.
                radius - sqrtf(safe * safe - across * across)
            } else {
                radius + inset
            }
        };
        (
            self.centre.0 - self.half.0 + reach(left),
            self.centre.0 + self.half.0 - reach(right),
        )
    }
}

fn pixel_after(x: f32) -> i32 {
    floorf(x - 0.5) as i32 + 1
}

fn coverage(distance: f32, width: f32) -> f32 {
    (0.5 - distance / width).clamp(0.0, 1.0)
}

struct Clipping {
    bounds: Region,
    exact: [f32; 4],
    rounded: Vec<Shape>,
}

fn clipping(list: &DrawList, index: u32) -> Clipping {
    let mut exact = [-1.0e9_f32, -1.0e9, 1.0e9, 1.0e9];
    let mut rounded = Vec::new();
    let mut next = index;
    while next != NONE {
        let clip = &list.clips[next as usize];
        let [x, y, w, h] = clip.rect;
        exact = [
            exact[0].max(x),
            exact[1].max(y),
            exact[2].min(x + w),
            exact[3].min(y + h),
        ];
        if clip.radii.iter().sum::<f32>() > 0.0 {
            rounded.push(Shape::new(clip.rect, clip.radii, clip.smoothing));
        }
        next = clip.parent;
    }
    Clipping {
        bounds: Region::around(exact[0], exact[1], exact[2], exact[3]),
        exact,
        rounded,
    }
}

impl Clipping {
    fn at(&self, x: f32, y: f32) -> f32 {
        let [x0, y0, x1, y1] = self.exact;
        if x < x0 || y < y0 || x > x1 || y > y1 {
            return 0.0;
        }
        let mut alpha = 1.0_f32;
        for shape in &self.rounded {
            alpha *= coverage(shape.distance(x, y), 1.0);
            if alpha <= 0.0 {
                return 0.0;
            }
        }
        alpha
    }
}

fn premultiplied(colour: u32) -> Colour {
    let [r, g, b, a] = unpack(colour);
    [r * a, g * a, b * a, a]
}

fn scaled(colour: Colour, by: f32) -> Colour {
    colour.map(|channel| channel * by)
}

fn each(
    surface: &mut Surface,
    area: Region,
    clip: &Clipping,
    inverse: Inverse,
    mut shade: impl FnMut(f32, f32) -> Colour,
) {
    let area = area.intersect(surface.region).intersect(clip.bounds);
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let inside = clip.at(px, py);
            if inside <= 0.0 {
                continue;
            }
            let (lx, ly) = inverse.apply(px, py);
            surface.blend(x, y, scaled(shade(lx, ly), inside));
        }
    }
}

fn each_flat(
    surface: &mut Surface,
    area: Region,
    clip: &Clipping,
    shape: &Shape,
    inset: f32,
    shade: impl Fn(f32, f32) -> Colour,
    interior: Option<(impl Fn(f32, f32) -> Colour, impl Fn(f32, f32) -> bool)>,
) {
    let area = area.intersect(surface.region).intersect(clip.bounds);
    if area.is_empty() {
        return;
    }
    let mut cuts: Vec<i32> = clip
        .rounded
        .iter()
        .chain([shape])
        .map(|shape| pixel_after(shape.centre.0))
        .collect();
    cuts.sort_unstable();
    for y in area.y0..area.y1 {
        let py = y as f32 + 0.5;
        let (mut from, mut to) = shape.run(py, inset);
        for other in &clip.rounded {
            let run = other.run(py, 1.0);
            (from, to) = (from.max(run.0), to.min(run.1));
        }
        (from, to) = (from.max(clip.exact[0]), to.min(clip.exact[2]));
        let start = (ceilf(from - 0.5) as i32).clamp(area.x0, area.x1);
        let end = pixel_after(to).clamp(start, area.x1);
        let colour_at = |x: i32| {
            let px = x as f32 + 0.5;
            let inside = clip.at(px, py);
            if inside <= 0.0 {
                [0.0; 4]
            } else {
                scaled(shade(px, py), inside)
            }
        };
        for x in (area.x0..start).chain(end..area.x1) {
            surface.blend(x, y, colour_at(x));
        }
        let mut x = start;
        for &cut in cuts.iter().chain([&end]) {
            let cut = cut.min(end);
            if cut > x {
                if let Some((filled, solid)) = &interior {
                    // A gradient changes from pixel to pixel, but where the shape is fully there it is only the fill.
                    let first = x as f32 + 0.5;
                    if clip.at(first, py) == 1.0 && solid(first, py) {
                        for column in x..cut {
                            surface.blend(column, y, filled(column as f32 + 0.5, py));
                        }
                    } else {
                        for column in x..cut {
                            surface.blend(column, y, colour_at(column));
                        }
                    }
                } else {
                    surface.blend_span(x, cut, y, colour_at(x));
                }
                x = cut;
            }
        }
    }
}

fn erf(x: f32) -> f32 {
    let a = fabsf(x);
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly =
        ((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_8) * t - 0.284_496_72) * t + 0.254_829_6;
    let y = 1.0 - poly * t * exp(f64::from(-a * a)) as f32;
    if x < 0.0 { -y } else { y }
}

fn rect(surface: &mut Surface, list: &DrawList, item: &Item, clip: &Clipping, inverse: Inverse) {
    let shape = Shape::new(item.rect, item.radii, item.smoothing());
    let fill = premultiplied(item.fill);
    let stroke = premultiplied(item.stroke);
    let stroke_width = item.stroke_width.max(0.0);
    let gradient = (item.flags & 2 != 0).then(|| {
        let angle = f32::from_bits(item.b).to_radians();
        let (dx, dy) = (cosf(angle), sinf(angle));
        let reach = (fabsf(dx) * shape.half.0 + fabsf(dy) * shape.half.1).max(0.0001);
        (premultiplied(item.a), dx, dy, reach)
    });
    let area = placed_bounds(list, item, item.rect, 1.0);
    let dither = surface.dither;
    let filled = |x: f32, y: f32| {
        let mut base = fill;
        if let Some((end, dx, dy, reach)) = gradient {
            let along = (x - shape.centre.0) * dx + (y - shape.centre.1) * dy;
            let t = (along / reach * 0.5 + 0.5).clamp(0.0, 1.0);
            for channel in 0..4 {
                base[channel] = fill[channel] + (end[channel] - fill[channel]) * t;
            }
            if dither {
                // One step of a 5 or 6 bit channel, so that the steps of a long gradient blend into each other.
                let noise = dither_at(x, y);
                base[0] += noise * (8.0 / 255.0);
                base[1] += noise * (4.0 / 255.0);
                base[2] += noise * (8.0 / 255.0);
            }
        }
        base
    };
    let shade = |x: f32, y: f32| {
        let distance = shape.distance(x, y);
        let covered = coverage(distance, inverse.width);
        if covered <= 0.0 {
            return [0.0; 4];
        }
        let mut colour = scaled(filled(x, y), covered);
        if stroke_width > 0.0 {
            let inner = coverage(distance + stroke_width, inverse.width);
            let band = (covered - inner).max(0.0);
            for channel in 0..4 {
                colour[channel] =
                    stroke[channel] * band + colour[channel] * (1.0 - stroke[3] * band);
            }
        }
        colour
    };
    if item.transform() == 0 {
        let solid = |x: f32, y: f32| {
            let distance = shape.distance(x, y);
            coverage(distance, inverse.width) == 1.0
                && (stroke_width <= 0.0 || coverage(distance + stroke_width, inverse.width) == 1.0)
        };
        let interior = gradient.is_some().then_some((filled, solid));
        each_flat(surface, area, clip, &shape, stroke_width + 1.0, shade, interior);
    } else {
        each(surface, area, clip, inverse, shade);
    }
}

fn shadow(surface: &mut Surface, list: &DrawList, item: &Item, clip: &Clipping, inverse: Inverse) {
    let shape = Shape::new(item.rect, item.radii, item.smoothing());
    let fill = premultiplied(item.fill);
    let sigma = (f32::from_bits(item.a).max(0.0) * 0.5).max(0.01);
    let spread = f32::from_bits(item.b);
    let area = placed_bounds(list, item, item.rect, shadow_pad(item));
    each(surface, area, clip, inverse, |x, y| {
        let grown = shape.distance(x, y) - spread;
        scaled(
            fill,
            0.5 * (1.0 - erf(grown / (sigma * core::f32::consts::SQRT_2))),
        )
    });
}

fn sample(
    data: &[u8],
    width: u32,
    height: u32,
    channels: usize,
    u: f32,
    v: f32,
    linear: bool,
) -> Colour {
    let texel = |x: i32, y: i32| -> Colour {
        let x = x.clamp(0, width as i32 - 1) as usize;
        let y = y.clamp(0, height as i32 - 1) as usize;
        let at = (y * width as usize + x) * channels;
        core::array::from_fn(|channel| f32::from(data[at + channel.min(channels - 1)]) / 255.0)
    };
    if !linear {
        return texel(floorf(u) as i32, floorf(v) as i32);
    }
    let (u, v) = (u - 0.5, v - 0.5);
    let (x, y) = (floorf(u), floorf(v));
    let (fx, fy) = (u - x, v - y);
    let (x, y) = (x as i32, y as i32);
    let (a, b, c, d) = (
        texel(x, y),
        texel(x + 1, y),
        texel(x, y + 1),
        texel(x + 1, y + 1),
    );
    core::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fy
    })
}

fn quarter(value: f32) -> (i32, i32) {
    let whole = floorf(value);
    let fraction = roundf((value - whole) * 4.0) as i32;
    if fraction == 4 {
        (whole as i32 + 1, 0)
    } else {
        (whole as i32, fraction)
    }
}

pub fn gamma_curve(power: f32) -> [f32; 256] {
    core::array::from_fn(|i| {
        let alpha = i as f32 / 255.0;
        if power == 1.0 { alpha } else { powf(alpha, power) }
    })
}

fn text(
    surface: &mut Surface,
    list: &DrawList,
    item: &Item,
    clip: &Clipping,
    inverse: Inverse,
    resources: &mut dyn Resources,
) {
    let colour = premultiplied(item.fill);
    let straight = unpack(item.fill);
    let luminance = 0.2126 * straight[0] + 0.7152 * straight[1] + 0.0722 * straight[2];
    let light = ((luminance - 0.5) / 0.3).clamp(0.0, 1.0);
    let light = light * light * (3.0 - 2.0 * light);
    let linear = list
        .glyphs
        .get(item.a as usize)
        .is_some_and(|glyph| resources.linear(glyph.font));
    let power = if linear { 1.0 } else { 1.0 + (1.0 / 2.2 - 1.0) * light };
    let curve = resources.gamma(power);
    let transformed = item.transform() != 0;
    let first = item.a as usize;
    for glyph in &list.glyphs[first..first + item.b as usize] {
        let (left, sub) = quarter(glyph.x);
        let (baseline, sub_y) = if item.flags & 1 != 0 {
            quarter(glyph.y)
        } else {
            (roundf(glyph.y) as i32, 0)
        };
        let key = (sub | (sub_y << 2)) as u8;
        let Some(bitmap) = resources.glyph(glyph.font, glyph.glyph, glyph.size, key) else {
            continue;
        };
        if bitmap.width == 0 || bitmap.height == 0 {
            continue;
        }
        let x = (left + bitmap.left) as f32;
        let y = (baseline - bitmap.top) as f32;
        let (w, h) = (bitmap.width as f32, bitmap.height as f32);
        let area = placed_bounds(list, item, [x, y, w, h], 0.0);
        if !transformed && !bitmap.colour {
            mask(surface, area, clip, &bitmap, (x as i32, y as i32), |alpha| {
                scaled(colour, curve[alpha as usize])
            });
            continue;
        }
        each(surface, area, clip, inverse, |px, py| {
            let (u, v) = (px - x, py - y);
            if !(u >= 0.0 && v >= 0.0 && u < w && v < h) {
                return [0.0; 4];
            }
            let channels = if bitmap.colour { 4 } else { 1 };
            let texel = sample(
                bitmap.data,
                bitmap.width,
                bitmap.height,
                channels,
                u,
                v,
                transformed,
            );
            if bitmap.colour {
                scaled(texel, colour[3])
            } else {
                scaled(colour, curve[(texel[0] * 255.0 + 0.5) as usize])
            }
        });
    }
}

fn mask(
    surface: &mut Surface,
    area: Region,
    clip: &Clipping,
    bitmap: &Bitmap<'_>,
    origin: (i32, i32),
    shade: impl Fn(u8) -> Colour,
) {
    let own = Region::new(
        origin.0,
        origin.1,
        origin.0 + bitmap.width as i32,
        origin.1 + bitmap.height as i32,
    );
    let area = area
        .intersect(own)
        .intersect(surface.region)
        .intersect(clip.bounds);
    for y in area.y0..area.y1 {
        let row = (y - origin.1) as usize * bitmap.width as usize;
        for x in area.x0..area.x1 {
            let alpha = bitmap.data[row + (x - origin.0) as usize];
            if alpha == 0 {
                continue;
            }
            let inside = clip.at(x as f32 + 0.5, y as f32 + 0.5);
            if inside > 0.0 {
                surface.blend(x, y, scaled(shade(alpha), inside));
            }
        }
    }
}

fn picture(
    surface: &mut Surface,
    list: &DrawList,
    item: &Item,
    clip: &Clipping,
    inverse: Inverse,
    resources: &mut dyn Resources,
) {
    let Some(source) = resources.picture(item.a) else {
        return;
    };
    let [x, y, width, height] = item.rect;
    let (iw, ih) = (source.width as f32, source.height as f32);
    if width <= 0.0 || height <= 0.0 || iw <= 0.0 || ih <= 0.0 {
        return;
    }
    let (shown_w, shown_h) = match item.flags & 7 {
        0 => (width, height),
        1 => {
            let factor = (width / iw).min(height / ih);
            (iw * factor, ih * factor)
        }
        2 => {
            let factor = (width / iw).max(height / ih);
            (iw * factor, ih * factor)
        }
        _ => (iw * list.scale, ih * list.scale),
    };
    let (left, top) = (x + (width - shown_w) * 0.5, y + (height - shown_h) * 0.5);
    let shape = Shape::new(item.rect, item.radii, item.smoothing());
    let tint = premultiplied(item.fill);
    let mask = item.flags & 8 != 0;
    let linear = item.flags & 16 == 0;
    let area = placed_bounds(list, item, item.rect, 1.0);
    each(surface, area, clip, inverse, |px, py| {
        let u = (px - left) / shown_w;
        let v = (py - top) / shown_h;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return [0.0; 4];
        }
        let covered = coverage(shape.distance(px, py), inverse.width);
        let texel = sample(
            source.data,
            source.width,
            source.height,
            4,
            u * iw,
            v * ih,
            linear,
        );
        let colour = if mask {
            scaled(tint, texel[3])
        } else {
            core::array::from_fn(|i| texel[i] * tint[i])
        };
        scaled(colour, covered)
    });
}

fn composite(surface: &mut Surface, list: &DrawList, item: &Item, layer: &Surface) {
    let Some(inverse) = Inverse::of(list, item) else {
        return;
    };
    let clip = clipping(list, item.clip);
    let shape = Shape::new(item.rect, item.radii, item.smoothing());
    let opacity = f32::from_bits(item.a).clamp(0.0, 1.0);
    let area = placed_bounds(list, item, item.rect, 1.0);
    let (w, h) = (layer.region.width() as u32, layer.region.height() as u32);
    if w == 0 || h == 0 {
        return;
    }
    let linear = item.transform() != 0;
    let bytes = layer.pixels.as_flattened();
    each(surface, area, &clip, inverse, |x, y| {
        let covered = coverage(shape.distance(x, y), inverse.width);
        if covered <= 0.0 {
            return [0.0; 4];
        }
        let u = x - layer.region.x0 as f32;
        let v = y - layer.region.y0 as f32;
        scaled(sample(bytes, w, h, 4, u, v, linear), covered * opacity)
    });
}

pub fn render(
    list: &DrawList,
    region: Region,
    resources: &mut dyn Resources,
    out: &mut Vec<[u8; 4]>,
) -> bool {
    let clear = list.clear;
    let clear = [
        clear[0] * clear[3],
        clear[1] * clear[3],
        clear[2] * clear[3],
        clear[3],
    ]
    .map(|channel| (channel * 255.0 + 0.5) as u8);
    out.clear();
    out.resize(region.width() * region.height(), clear);
    let dither = resources.dither();
    let mut stack = vec![Surface {
        region,
        pixels: core::mem::take(out),
        dither,
    }];
    let mut layers: Vec<&Item> = Vec::new();
    let mut complete = true;
    let screen = Region::around(0.0, 0.0, list.width, list.height);
    for item in &list.items {
        match item.kind {
            Kind::LayerBegin => {
                let [x, y, w, h] = item.rect;
                let own = Region::around(x, y, x + w, y + h).intersect(screen);
                stack.push(Surface {
                    region: own,
                    pixels: vec![[0; 4]; own.width() * own.height()],
                    dither,
                });
                layers.push(item);
                continue;
            }
            Kind::LayerEnd => {
                if let Some(begin) = layers.pop()
                    && let Some(layer) = stack.pop()
                    && let Some(below) = stack.last_mut()
                {
                    composite(below, list, begin, &layer);
                }
                continue;
            }
            _ => {}
        }
        let Some(surface) = stack.last_mut() else {
            break;
        };
        if crate::damage::bounds(list, item)
            .intersect(surface.region)
            .is_empty()
        {
            continue;
        }
        let Some(inverse) = Inverse::of(list, item) else {
            continue;
        };
        let clip = clipping(list, item.clip);
        match item.kind {
            Kind::Rect => rect(surface, list, item, &clip, inverse),
            Kind::Shadow => shadow(surface, list, item, &clip, inverse),
            Kind::Text => text(surface, list, item, &clip, inverse, resources),
            Kind::Image => picture(surface, list, item, &clip, inverse, resources),
            Kind::BackdropBlur => {
                complete = false;
                let tint = Item {
                    kind: Kind::Rect,
                    flags: item.flags & !0xFF,
                    stroke_width: 0.0,
                    ..*item
                };
                rect(surface, list, &tint, &clip, inverse);
            }
            Kind::LayerBegin | Kind::LayerEnd => {}
        }
    }
    stack.truncate(1);
    if let Some(screen) = stack.pop() {
        *out = screen.pixels;
    }
    complete
}
