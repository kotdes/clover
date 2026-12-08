use crate::raster::Region;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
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
    for (row, line) in pixels.chunks_exact(region.width()).enumerate() {
        let y = region.y0 as usize + row;
        for (column, [r, g, b, _]) in line.iter().enumerate() {
            let x = region.x0 as usize + column;
            let at = match rotation {
                Rotation::None => y * width + x,
                Rotation::Quarter => x * height + (height - 1 - y),
                Rotation::Half => (height - 1 - y) * width + (width - 1 - x),
                Rotation::ThreeQuarters => (width - 1 - x) * height + y,
            };
            frame[at] = (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3);
        }
    }
}
