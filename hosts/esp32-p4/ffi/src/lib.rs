#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

#[cfg(target_os = "none")]
mod runtime;
mod text;

use alloc::{boxed::Box, vec::Vec};

mod media;
mod svg;

use media::Media;

pub use text::*;
use text::{Aligned, Brush, Fonts, Painter};
use core::{
    ffi::c_void,
    slice,
    sync::atomic::{AtomicI32, Ordering},
};

use clover_core::{
    damage::damage,
    drawlist::{self, DrawList},
    layout::{Grid, Layout, STYLE_FIELDS, Track},
    raster::{Region, render},
    rgb565::{Rotation, blit},
};

const BAND: i32 = 32;
const SHARED_BAND: i32 = 16;

type Measure = unsafe extern "C" fn(
    context: *mut c_void,
    slot: u32,
    width: f32,
    width_mode: u32,
    height: f32,
    height_mode: u32,
    out_width: *mut f32,
    out_height: *mut f32,
);

#[unsafe(no_mangle)]
pub extern "C" fn clover_layout_new(scale: f32) -> *mut Layout {
    Box::into_raw(Box::new(Layout::new(scale)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_delete(layout: *mut Layout) {
    if !layout.is_null() {
        drop(unsafe { Box::from_raw(layout) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_create(layout: *mut Layout, text: bool) -> i32 {
    unsafe { &mut *layout }
        .create(text)
        .map_or(-1, |slot| slot as i32)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_style(
    layout: *mut Layout,
    slot: u32,
    style: *const f32,
) -> bool {
    let mut raw = [0.0; STYLE_FIELDS];
    raw.copy_from_slice(unsafe { slice::from_raw_parts(style, STYLE_FIELDS) });
    unsafe { &mut *layout }.style(slot, raw).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_insert(
    layout: *mut Layout,
    parent: u32,
    child: u32,
    index: u32,
) -> bool {
    unsafe { &mut *layout }
        .insert(parent, child, index as usize)
        .is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_margins(
    layout: *mut Layout,
    slot: u32,
    margin: *const f32,
) -> bool {
    let mut values = [0.0; 4];
    values.copy_from_slice(unsafe { slice::from_raw_parts(margin, 4) });
    unsafe { &mut *layout }.margins(slot, values).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_margin(
    layout: *mut Layout,
    slot: u32,
    edge: u32,
    value: f32,
) -> bool {
    unsafe { &mut *layout }
        .margin(slot, edge as usize, value)
        .is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_dirty(layout: *mut Layout, slot: u32) -> bool {
    unsafe { &mut *layout }.mark_dirty(slot).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_detach(
    layout: *mut Layout,
    parent: u32,
    child: u32,
) -> bool {
    unsafe { &mut *layout }.detach(parent, child).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_remove(layout: *mut Layout, slot: u32) {
    unsafe { &mut *layout }.remove(slot);
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CloverTrack {
    kind: u32,
    value: f32,
}

unsafe fn tracks(list: *const CloverTrack, count: usize) -> Vec<Track> {
    if count == 0 {
        return Vec::new();
    }
    unsafe { slice::from_raw_parts(list, count) }
        .iter()
        .map(|track| match track.kind {
            1 => Track::Length(track.value),
            2 => Track::Percent(track.value),
            3 => Track::Fraction(track.value),
            _ => Track::Auto,
        })
        .collect()
}

/// # Safety
/// `layout` is live, and each list holds as many tracks as its count says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_grid(
    layout: *mut Layout,
    slot: u32,
    columns: *const CloverTrack,
    column_count: usize,
    rows: *const CloverTrack,
    row_count: usize,
    auto_rows: *const CloverTrack,
    auto_row_count: usize,
    column_gap: f32,
    row_gap: f32,
) -> bool {
    let grid = unsafe {
        Grid {
            columns: tracks(columns, column_count),
            rows: tracks(rows, row_count),
            auto_rows: tracks(auto_rows, auto_row_count),
            gap: (column_gap, row_gap),
        }
    };
    unsafe { &mut *layout }.grid(slot, Some(grid)).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_flex(layout: *mut Layout, slot: u32) -> bool {
    unsafe { &mut *layout }.grid(slot, None).is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_place(
    layout: *mut Layout,
    slot: u32,
    column: i16,
    columns: i16,
    row: i16,
    rows: i16,
) -> bool {
    unsafe { &mut *layout }
        .place(slot, [column, columns, row, rows])
        .is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_compute(
    layout: *mut Layout,
    root: u32,
    width: f32,
    height: f32,
    measure: Option<Measure>,
    context: *mut c_void,
) -> bool {
    unsafe { &mut *layout }
        .compute(root, width, height, |asked| {
            let (mut width, mut height) = (0.0, 0.0);
            if let Some(measure) = measure {
                unsafe {
                    measure(
                        context,
                        asked.slot,
                        asked.width,
                        asked.width_mode,
                        asked.height,
                        asked.height_mode,
                        &mut width,
                        &mut height,
                    )
                };
            }
            Ok::<_, ()>((width, height))
        })
        .is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_layout_output(
    layout: *const Layout,
    length: *mut usize,
) -> *const u8 {
    let output = unsafe { &*layout }.output();
    unsafe { *length = output.len() };
    output.as_ptr()
}

fn on_panel(area: Region, width: i32, height: i32, rotation: Rotation) -> Region {
    let Region { x0, y0, x1, y1 } = area;
    match rotation {
        Rotation::None => area,
        Rotation::Quarter => Region::new(height - y1, x0, height - y0, x1),
        Rotation::Half => Region::new(width - x1, height - y1, width - x0, height - y0),
        Rotation::ThreeQuarters => Region::new(y0, width - x1, y1, width - x0),
    }
}

struct Strips<'a> {
    list: &'a DrawList,
    area: Region,
    rows: i32,
    fonts: &'a Fonts,
    media: &'a Media,
    painters: *mut Painter,
    size: (usize, usize),
    rotation: Rotation,
    turns: u32,
    turn: Option<Turn>,
    upright: *mut Aligned,
    frame: *mut u16,
    pixels: usize,
    next: AtomicI32,
}

unsafe extern "C" fn draw_strips(context: *mut c_void, part: u32) {
    let strips = unsafe { &*context.cast::<Strips>() };
    let painter = unsafe { &mut *strips.painters.add(part as usize) };
    let mut band = core::mem::take(&mut painter.band);
    let (width, height) = strips.size;
    let frame = unsafe { slice::from_raw_parts_mut(strips.frame, strips.pixels) };
    let area = strips.area;
    loop {
        let top = area.y0 + strips.rows * strips.next.fetch_add(1, Ordering::Relaxed);
        if top >= area.y1 {
            break;
        }
        let region = Region::new(area.x0, top, area.x1, (top + strips.rows).min(area.y1));
        let mut brush = Brush {
            fonts: strips.fonts,
            media: strips.media,
            painter: &mut *painter,
        };
        render(strips.list, region, &mut brush, &mut band);
        let turned = strips.rotation != Rotation::None
            && strips.turn.is_some_and(|turn| {
                let strip = Region::new(0, 0, region.width() as i32, region.height() as i32);
                let size = (region.width(), region.height());
                let upright = unsafe { &mut *strips.upright }.pixels(size.0 * size.1);
                blit(&band, strip, size, Rotation::None, upright);
                let at = on_panel(region, width as i32, height as i32, strips.rotation);
                unsafe {
                    turn(
                        upright.as_ptr(),
                        size.0 as u32,
                        size.1 as u32,
                        at.x0 as u32,
                        at.y0 as u32,
                        strips.turns,
                    )
                }
            });
        if !turned {
            blit(&band, region, strips.size, strips.rotation, frame);
        }
    }
    painter.band = band;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clover_render(
    text: *mut Text,
    bytes: *const u8,
    length: usize,
    turns: u32,
    frame: *mut u16,
    pixels: usize,
    drawn: *mut i32,
) -> i32 {
    let Ok(list) = drawlist::parse(unsafe { slice::from_raw_parts(bytes, length) }) else {
        return -1;
    };
    let (width, height) = (list.width as usize, list.height as usize);
    if width == 0 || height == 0 || width.checked_mul(height).is_none_or(|size| size > pixels) {
        return -1;
    }
    let rotation = match turns % 4 {
        0 => Rotation::None,
        1 => Rotation::Quarter,
        2 => Rotation::Half,
        _ => Rotation::ThreeQuarters,
    };
    let frame = unsafe { slice::from_raw_parts_mut(frame, pixels) };
    let mut none = Text::default();
    let text = unsafe { text.as_mut() }.unwrap_or(&mut none);
    let screen = Region::new(0, 0, width as i32, height as i32);
    let area = text
        .last
        .as_ref()
        .map_or(screen, |last| damage(last, &list).intersect(screen));
    let pair = text
        .pair
        .filter(|_| text.turn.is_none() && area.height() > SHARED_BAND as usize);
    let rows = if pair.is_some() { SHARED_BAND } else { BAND };
    for painter in &mut text.painters[..if pair.is_some() { 2 } else { 1 }] {
        let needed = width * rows.max(BAND) as usize;
        if painter.band.capacity() < needed {
            painter.band = Vec::new();
            #[cfg(target_os = "none")]
            runtime::internal(|| painter.band.reserve_exact(needed));
        }
    }
    let Text {
        fonts,
        media,
        painters,
        turn,
        upright,
        ..
    } = text;
    let strips = Strips {
        list: &list,
        area: if area.is_empty() {
            Region::default()
        } else {
            area
        },
        rows,
        fonts,
        media,
        painters: painters.as_mut_ptr(),
        size: (width, height),
        rotation,
        turns: turns % 4,
        turn: *turn,
        upright,
        frame: frame.as_mut_ptr(),
        pixels,
        next: AtomicI32::new(0),
    };
    let context = (&raw const strips).cast_mut().cast();
    match pair {
        Some(pair) => unsafe { pair(draw_strips, context) },
        None => unsafe { draw_strips(context, 0) },
    }
    text.last = Some(list);
    if area.is_empty() {
        return 0;
    }
    if !drawn.is_null() {
        let panel = on_panel(area, width as i32, height as i32, rotation);
        unsafe { slice::from_raw_parts_mut(drawn, 4) }
            .copy_from_slice(&[panel.x0, panel.y0, panel.x1, panel.y1]);
    }
    1
}
