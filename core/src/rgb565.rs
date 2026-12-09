use crate::raster::Region;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

// Rounded, not truncated: dropping the low bits turns the cool greys pink.
fn nearest(value: u8, levels: u16) -> u16 {
    (u16::from(value) * levels + 127) / 255
}

pub fn blit(
    pixels: &[[u8; 4]],
    region: Region,
    size: (usize, usize),
    rotation: Rotation,
    frame: &mut [u16],
) {
    let (width, height) = size;
    if region.is_empty()
        || width == 0
        || height == 0
        || region.x0 < 0
        || region.y0 < 0
        || region.x1 as usize > width
        || region.y1 as usize > height
        || frame.len() < width * height
    {
        return;
    }
    let mut last = [0u8; 4];
    let mut converted = 0u16;
    for (row, line) in pixels.chunks_exact(region.width()).enumerate() {
        let (x, y) = (region.x0 as usize, region.y0 as usize + row);
        let (mut at, step) = match rotation {
            Rotation::None => (y * width + x, 1),
            Rotation::Quarter => (x * height + (height - 1 - y), height as isize),
            Rotation::Half => ((height - 1 - y) * width + (width - 1 - x), -1),
            Rotation::ThreeQuarters => ((width - 1 - x) * height + y, -(height as isize)),
        };
        for &pixel in line {
            if pixel != last {
                let [r, g, b, _] = pixel;
                converted = (nearest(r, 31) << 11) | (nearest(g, 63) << 5) | nearest(b, 31);
                last = pixel;
            }
            frame[at] = converted;
            at = at.wrapping_add_signed(step);
        }
    }
}
