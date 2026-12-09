use alloc::vec::Vec;

use crate::{
    drawlist::{DrawList, Item, Kind, NONE},
    raster::{Region, placed_bounds, shadow_pad},
};

struct Entry {
    key: Vec<u32>,
    bounds: Region,
}

fn entries(list: &DrawList) -> Vec<Entry> {
    let mut layers: Vec<Region> = Vec::new();
    list.items
        .iter()
        .map(|item| {
            let own = bounds(list, item);
            // Inside a layer an item can be moved by the layer's transform, so the whole layer is redrawn.
            let shown = layers.first().copied().unwrap_or(own);
            match item.kind {
                Kind::LayerBegin => layers.push(shown),
                Kind::LayerEnd => {
                    layers.pop();
                }
                _ => {}
            }
            Entry {
                key: key(list, item),
                bounds: shown,
            }
        })
        .collect()
}

pub(crate) fn bounds(list: &DrawList, item: &Item) -> Region {
    let mut rect = item.rect;
    let pad = if item.kind == Kind::Text {
        let [mut x0, mut y0, w, h] = rect;
        let (mut x1, mut y1) = (x0 + w, y0 + h);
        for glyph in &list.glyphs[item.a as usize..(item.a + item.b) as usize] {
            (x0, x1) = (x0.min(glyph.x - glyph.size), x1.max(glyph.x + 2.0 * glyph.size));
            (y0, y1) = (y0.min(glyph.y - 2.0 * glyph.size), y1.max(glyph.y + glyph.size));
        }
        rect = [x0, y0, x1 - x0, y1 - y0];
        1.0
    } else {
        shadow_pad(item)
    };
    placed_bounds(list, item, rect, pad)
}

fn key(list: &DrawList, item: &Item) -> Vec<u32> {
    let mut key = Vec::with_capacity(24);
    key.extend([
        item.kind as u32,
        item.flags & 0xFFFF,
        item.fill,
        item.stroke,
    ]);
    key.push(item.stroke_width.to_bits());
    key.extend(item.rect.map(f32::to_bits));
    key.extend(item.radii.map(f32::to_bits));
    if item.transform() != 0 {
        key.extend(list.transforms[item.transform() as usize - 1].map(f32::to_bits));
    }
    let mut clip = item.clip;
    while clip != NONE {
        let shape = &list.clips[clip as usize];
        key.extend(shape.rect.map(f32::to_bits));
        key.extend(shape.radii.map(f32::to_bits));
        key.push(shape.smoothing.to_bits());
        clip = shape.parent;
    }
    match item.kind {
        Kind::Text => {
            for glyph in &list.glyphs[item.a as usize..(item.a + item.b) as usize] {
                key.extend([glyph.font, glyph.glyph]);
                key.extend([glyph.size, glyph.x, glyph.y].map(f32::to_bits));
            }
        }
        // A layer's `b` repeats its transform index, which is already in the key by value.
        Kind::LayerBegin => key.push(item.a),
        _ => key.extend([item.a, item.b]),
    }
    key
}

pub fn damage(previous: &DrawList, next: &DrawList) -> Region {
    let screen = Region::around(0.0, 0.0, next.width, next.height);
    if previous.width != next.width
        || previous.height != next.height
        || previous.scale != next.scale
        || previous.clear != next.clear
    {
        return screen;
    }
    let old = entries(previous);
    let new = entries(next);
    let same = |a: &Entry, b: &Entry| a.key == b.key && a.bounds == b.bounds;
    let head = old.iter().zip(&new).take_while(|(a, b)| same(a, b)).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| same(a, b))
        .count();
    let changed_old = &old[head..old.len() - tail];
    let changed_new = &new[head..new.len() - tail];
    let aligned = changed_old.len() == changed_new.len();
    let mut region = Region::default();
    for (index, entry) in changed_old.iter().enumerate() {
        if !(aligned && same(entry, &changed_new[index])) {
            region = region.union(entry.bounds);
        }
    }
    for (index, entry) in changed_new.iter().enumerate() {
        if !(aligned && same(entry, &changed_old[index])) {
            region = region.union(entry.bounds);
        }
    }
    region.intersect(screen)
}
