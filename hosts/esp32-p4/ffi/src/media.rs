use alloc::vec::Vec;

use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;
use zune_png::PngDecoder;

use crate::svg::Glyph;

pub const GLYPH_BASE: u32 = 0x4000_0000;
const LARGEST: usize = 2048;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct Media {
    pub glyphs: Vec<Glyph>,
    pub images: Vec<Option<Image>>,
}

fn premultiplied(mut data: Vec<u8>) -> Vec<u8> {
    for pixel in data.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha != 255 {
            pixel[0] = ((u32::from(pixel[0]) * alpha + 127) / 255) as u8;
            pixel[1] = ((u32::from(pixel[1]) * alpha + 127) / 255) as u8;
            pixel[2] = ((u32::from(pixel[2]) * alpha + 127) / 255) as u8;
        }
    }
    data
}

fn png(bytes: &[u8]) -> Option<Image> {
    let options = DecoderOptions::default()
        .png_set_strip_to_8bit(true)
        .set_max_width(LARGEST)
        .set_max_height(LARGEST);
    let mut decoder = PngDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.dimensions()?;
    let space = decoder.colorspace()?;
    let raw = decoder.decode_raw().ok()?;
    let count = width * height;
    let mut data = Vec::with_capacity(count * 4);
    match space {
        ColorSpace::RGBA => data = raw,
        ColorSpace::RGB => {
            for pixel in raw.chunks_exact(3) {
                data.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        ColorSpace::Luma => {
            for &value in &raw {
                data.extend_from_slice(&[value, value, value, 255]);
            }
        }
        ColorSpace::LumaA => {
            for pixel in raw.chunks_exact(2) {
                data.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        _ => return None,
    }
    if data.len() != count * 4 {
        return None;
    }
    Some(Image {
        width: width as u32,
        height: height as u32,
        data: premultiplied(data),
    })
}

fn jpeg(bytes: &[u8]) -> Option<Image> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .set_max_width(LARGEST)
        .set_max_height(LARGEST);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    let (width, height) = (usize::from(info.width), usize::from(info.height));
    let data = decoder.decode().ok()?;
    if data.len() != width * height * 4 {
        return None;
    }
    Some(Image {
        width: width as u32,
        height: height as u32,
        data,
    })
}

pub fn decode(bytes: &[u8]) -> Option<Image> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        png(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes)
    } else {
        None
    }
}
