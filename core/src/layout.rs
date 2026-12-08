use alloc::{format, string::String, vec::Vec};

use libm::{fabsf, floorf};
use taffy::{
    AlignContent, AlignItems, AvailableSpace, Dimension, Display, FlexDirection, FlexWrap,
    GridPlacement, GridTemplateComponent, LengthPercentage, LengthPercentageAuto, Line, NodeId,
    Position, Rect, Size, Style, TaffyTree, TrackSizingFunction, TraversePartialTree,
    compute_leaf_layout,
    prelude::{auto, fr, length, line, percent},
};

pub const STYLE_FIELDS: usize = 32;
const SLOT_FLOATS: usize = 8;
const EPSILON: f32 = 0.0001;

struct Context {
    slot: u32,
    text: bool,
}

struct Data {
    id: NodeId,
    raw: [f32; STYLE_FIELDS],
    margin: [f32; 4],
    grid: Option<Grid>,
    place: [i16; 4],
}

#[derive(Clone, PartialEq, Debug)]
pub struct Grid {
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    pub auto_rows: Vec<Track>,
    pub gap: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Track {
    Auto,
    Length(f32),
    Percent(f32),
    Fraction(f32),
}

impl Track {
    /// `"auto"`, a fraction such as `"1fr"`, or a percentage such as `"50%"`.
    pub fn parse(text: &str) -> Option<Track> {
        let number = |part: &str| part.parse::<f32>().ok();
        if text == "auto" {
            Some(Track::Auto)
        } else if let Some(part) = text.strip_suffix("fr").and_then(number) {
            Some(Track::Fraction(part))
        } else {
            text.strip_suffix('%')
                .and_then(number)
                .map(|part| Track::Percent(part / 100.0))
        }
    }
}

/// What the text measure function is told. A mode is 0 for unbounded, 1 for exact and 2 for at most.
#[derive(Clone, Copy, Debug)]
pub struct Measure {
    pub slot: u32,
    pub width: f32,
    pub width_mode: u32,
    pub height: f32,
    pub height_mode: u32,
}

#[derive(Debug)]
pub enum Error<E> {
    Layout(String),
    Measure(E),
}

fn failed(error: taffy::TaffyError) -> String {
    format!("layout: {error}")
}

fn sizing(track: &Track) -> TrackSizingFunction {
    match *track {
        Track::Auto => auto(),
        Track::Length(value) => length(value),
        Track::Percent(value) => percent(value),
        Track::Fraction(value) => fr(value),
    }
}

fn apply_grid(style: &mut Style, grid: Option<&Grid>, place: [i16; 4]) {
    let at = |start: i16, span: i16| Line {
        start: if start == 0 {
            GridPlacement::Auto
        } else {
            line(start)
        },
        end: GridPlacement::Span(span.max(1) as u16),
    };
    style.grid_column = at(place[0], place[1]);
    style.grid_row = at(place[2], place[3]);
    let Some(grid) = grid else {
        return;
    };
    if style.display != Display::None {
        style.display = Display::Grid;
    }
    let template = |list: &[Track]| {
        list.iter()
            .map(|entry| GridTemplateComponent::Single(sizing(entry)))
            .collect()
    };
    style.grid_template_columns = template(&grid.columns);
    style.grid_template_rows = template(&grid.rows);
    style.grid_auto_rows = grid.auto_rows.iter().map(sizing).collect();
    style.gap = Size {
        width: LengthPercentage::length(grid.gap.0),
        height: LengthPercentage::length(grid.gap.1),
    };
    style.justify_content = AlignContent::STRETCH;
    style.align_content = AlignContent::FLEX_START;
}

impl Data {
    fn style(&self) -> Style {
        let mut style = build(&self.raw, &self.margin);
        apply_grid(&mut style, self.grid.as_ref(), self.place);
        style
    }
}

pub struct Layout {
    tree: TaffyTree<Context>,
    nodes: Vec<Option<Data>>,
    free: Vec<u32>,
    scale: f32,
    dirty: bool,
    out: Vec<u8>,
}

fn dimension(kind: f32, value: f32) -> Dimension {
    match kind as i32 {
        1 => Dimension::length(value),
        2 => Dimension::percent(value),
        _ => Dimension::auto(),
    }
}

fn bound(kind: f32, value: f32, unset: LengthPercentageAuto) -> LengthPercentageAuto {
    match kind as i32 {
        1 => LengthPercentageAuto::length(value),
        2 => LengthPercentageAuto::percent(value),
        _ => unset,
    }
}

fn inset(value: f32) -> LengthPercentageAuto {
    if value.is_nan() {
        LengthPercentageAuto::auto()
    } else {
        LengthPercentageAuto::length(value)
    }
}

#[allow(clippy::field_reassign_with_default)]
fn build(raw: &[f32; STYLE_FIELDS], margin: &[f32; 4]) -> Style {
    let mut style = Style::default();
    style.display = if raw[6] != 0.0 {
        Display::None
    } else {
        Display::Flex
    };
    style.box_sizing = taffy::BoxSizing::BorderBox;
    style.flex_direction = if raw[0] != 0.0 {
        FlexDirection::Row
    } else {
        FlexDirection::Column
    };
    style.align_items = match raw[1] as i32 {
        1 => AlignItems::FLEX_START,
        2 => AlignItems::CENTER,
        3 => AlignItems::FLEX_END,
        _ => AlignItems::STRETCH,
    };
    style.justify_content = match raw[2] as i32 {
        1 => AlignContent::CENTER,
        2 => AlignContent::FLEX_END,
        3 => AlignContent::SPACE_BETWEEN,
        4 => AlignContent::SPACE_AROUND,
        5 => AlignContent::SPACE_EVENLY,
        _ => AlignContent::FLEX_START,
    };
    style.align_content = AlignContent::FLEX_START;
    style.flex_wrap = if raw[3] != 0.0 {
        FlexWrap::Wrap
    } else {
        FlexWrap::NoWrap
    };
    style.align_self = match raw[4] as i32 {
        1 => Some(AlignItems::FLEX_START),
        2 => Some(AlignItems::CENTER),
        3 => Some(AlignItems::FLEX_END),
        4 => Some(AlignItems::STRETCH),
        _ => None,
    };
    style.position = if raw[5] != 0.0 {
        Position::Absolute
    } else {
        Position::Relative
    };
    style.size = Size {
        width: dimension(raw[7], raw[8]),
        height: dimension(raw[9], raw[10]),
    };
    style.flex_grow = raw[11];
    style.flex_shrink = raw[12];
    style.flex_basis = dimension(raw[13], raw[14]);
    let zero = LengthPercentageAuto::length(0.0);
    let auto = LengthPercentageAuto::auto();
    style.min_size = Size {
        width: bound(raw[15], raw[16], zero),
        height: bound(raw[17], raw[18], zero),
    };
    style.max_size = Size {
        width: bound(raw[19], raw[20], auto),
        height: bound(raw[21], raw[22], auto),
    };
    style.aspect_ratio = if raw[23].is_nan() {
        None
    } else {
        Some(raw[23])
    };
    style.padding = Rect {
        top: LengthPercentage::length(raw[24]),
        right: LengthPercentage::length(raw[25]),
        bottom: LengthPercentage::length(raw[26]),
        left: LengthPercentage::length(raw[27]),
    };
    style.inset = Rect {
        left: inset(raw[28]),
        top: inset(raw[29]),
        right: inset(raw[30]),
        bottom: inset(raw[31]),
    };
    style.margin = Rect {
        top: LengthPercentageAuto::length(margin[0]),
        right: LengthPercentageAuto::length(margin[1]),
        bottom: LengthPercentageAuto::length(margin[2]),
        left: LengthPercentageAuto::length(margin[3]),
    };
    style
}

fn same(a: &[f32; STYLE_FIELDS], b: &[f32; STYLE_FIELDS]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| x == y || (x.is_nan() && y.is_nan()))
}

fn round_value(value: f32, scale: f32) -> f32 {
    let scaled = value * scale;
    let fraction = scaled - floorf(scaled);
    let rounded = if fabsf(fraction) < EPSILON {
        scaled - fraction
    } else if fraction > 0.5 || fabsf(fraction - 0.5) < EPSILON {
        scaled - fraction + 1.0
    } else {
        scaled - fraction
    };
    rounded / scale
}

impl Layout {
    pub fn new(scale: f32) -> Self {
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        Self {
            tree,
            nodes: Vec::new(),
            free: Vec::new(),
            scale: if scale > 0.0 { scale } else { 1.0 },
            dirty: true,
            out: Vec::new(),
        }
    }

    /// Eight little-endian floats for each slot: left, top, width, height, then the paddings left, right, top
    /// and bottom. Filled by `compute`.
    pub fn output(&self) -> &[u8] {
        &self.out
    }

    fn id(&self, slot: u32) -> Result<NodeId, String> {
        match self.nodes.get(slot as usize) {
            Some(Some(data)) => Ok(data.id),
            _ => Err(format!("no layout node {slot}")),
        }
    }

    fn release(&mut self, slot: u32) {
        let Some(id) = self.nodes[slot as usize].as_ref().map(|data| data.id) else {
            return;
        };
        let children: Vec<NodeId> = self.tree.child_ids(id).collect();
        for child in children {
            if let Some(context) = self.tree.get_node_context(child) {
                let slot = context.slot;
                self.release(slot);
            }
        }
        let _ = self.tree.remove(id);
        self.nodes[slot as usize] = None;
        self.free.push(slot);
    }

    /// Applies a change to a node, and marks the tree only if its style is different afterwards.
    fn restyle(&mut self, slot: u32, change: impl FnOnce(&mut Data)) -> Result<(), String> {
        let id = self.id(slot)?;
        let data = self.nodes[slot as usize].as_mut().unwrap();
        let before = (data.raw, data.margin, data.grid.clone(), data.place);
        change(data);
        if same(&before.0, &data.raw)
            && before.1 == data.margin
            && before.2 == data.grid
            && before.3 == data.place
        {
            return Ok(());
        }
        let style = data.style();
        self.tree.set_style(id, style).map_err(failed)?;
        self.dirty = true;
        Ok(())
    }

    pub fn create(&mut self, text: bool) -> Result<u32, String> {
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                self.nodes.push(None);
                (self.nodes.len() - 1) as u32
            }
        };
        let mut raw = [0.0; STYLE_FIELDS];
        raw[23] = f32::NAN;
        raw[28..32].fill(f32::NAN);
        let margin = [0.0; 4];
        let id = self
            .tree
            .new_leaf_with_context(build(&raw, &margin), Context { slot, text })
            .map_err(failed)?;
        self.nodes[slot as usize] = Some(Data {
            id,
            raw,
            margin,
            grid: None,
            place: [0, 1, 0, 1],
        });
        self.dirty = true;
        Ok(slot)
    }

    pub fn style(&mut self, slot: u32, raw: [f32; STYLE_FIELDS]) -> Result<(), String> {
        self.restyle(slot, |data| data.raw = raw)
    }

    /// Top, right, bottom, left.
    pub fn margins(&mut self, slot: u32, margin: [f32; 4]) -> Result<(), String> {
        self.restyle(slot, |data| data.margin = margin)
    }

    pub fn margin(&mut self, slot: u32, edge: usize, value: f32) -> Result<(), String> {
        self.restyle(slot, |data| {
            if let Some(margin) = data.margin.get_mut(edge) {
                *margin = value;
            }
        })
    }

    /// `None` turns a grid back into a flex box.
    pub fn grid(&mut self, slot: u32, grid: Option<Grid>) -> Result<(), String> {
        self.restyle(slot, |data| data.grid = grid)
    }

    /// Column start and span, then row start and span. A start of 0 is the next free place.
    pub fn place(&mut self, slot: u32, place: [i16; 4]) -> Result<(), String> {
        self.restyle(slot, |data| data.place = place)
    }

    pub fn mark_dirty(&mut self, slot: u32) -> Result<(), String> {
        let id = self.id(slot)?;
        self.tree.mark_dirty(id).map_err(failed)?;
        self.dirty = true;
        Ok(())
    }

    /// `index` counts from 1, as in Luau.
    pub fn insert(&mut self, parent: u32, child: u32, index: usize) -> Result<(), String> {
        let (parent, child) = (self.id(parent)?, self.id(child)?);
        self.tree
            .insert_child_at_index(parent, index.saturating_sub(1), child)
            .map_err(failed)?;
        self.dirty = true;
        Ok(())
    }

    pub fn detach(&mut self, parent: u32, child: u32) -> Result<(), String> {
        let (parent, child) = (self.id(parent)?, self.id(child)?);
        self.tree.remove_child(parent, child).map_err(failed)?;
        self.dirty = true;
        Ok(())
    }

    /// Frees a node and everything below it.
    pub fn remove(&mut self, slot: u32) {
        if self.nodes.get(slot as usize).is_some_and(Option::is_some) {
            self.release(slot);
            self.dirty = true;
        }
    }

    pub fn compute<E>(
        &mut self,
        root: u32,
        width: f32,
        height: f32,
        mut measure: impl FnMut(Measure) -> Result<(f32, f32), E>,
    ) -> Result<(), Error<E>> {
        let id = self.id(root).map_err(Error::Layout)?;
        let needed = self.nodes.len() * SLOT_FLOATS * 4;
        if self.out.len() < needed {
            let size = needed.max(self.out.len() * 2).max(2048);
            self.out.resize(size, 0);
            self.dirty = true;
        }
        self.restyle(root, |data| {
            data.raw[7] = 1.0;
            data.raw[8] = width;
            data.raw[9] = 1.0;
            data.raw[10] = height;
        })
        .map_err(Error::Layout)?;
        if !self.dirty {
            return Ok(());
        }
        let mut failure: Option<E> = None;
        let available = Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::Definite(height),
        };
        let _ =
            self.tree
                .compute_layout_with_measure(id, available, |inputs, _, context, style| {
                    let slot = context.as_ref().map_or(0, |c| c.slot);
                    let text = context.as_ref().is_some_and(|c| c.text);
                    compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |known, space| {
                            if !text || failure.is_some() {
                                return Size::ZERO;
                            }
                            let mode = |known: Option<f32>, space| match (known, space) {
                                (Some(value), _) => (1, value),
                                (None, AvailableSpace::Definite(value)) => (2, value),
                                _ => (0, 0.0),
                            };
                            let (width_mode, width) = mode(known.width, space.width);
                            let (height_mode, height) = mode(known.height, space.height);
                            match measure(Measure {
                                slot,
                                width,
                                width_mode,
                                height,
                                height_mode,
                            }) {
                                Ok((width, height)) => Size { width, height },
                                Err(error) => {
                                    failure = Some(error);
                                    Size::ZERO
                                }
                            }
                        },
                    )
                });
        if let Some(error) = failure {
            return Err(Error::Measure(error));
        }
        self.write(id, (0.0, 0.0));
        self.dirty = false;
        Ok(())
    }

    fn write(&mut self, id: NodeId, absolute: (f32, f32)) {
        let layout = *self.tree.unrounded_layout(id);
        let Some(slot) = self.tree.get_node_context(id).map(|context| context.slot) else {
            return;
        };
        let scale = self.scale;
        let left = layout.location.x;
        let top = layout.location.y;
        let width = layout.size.width;
        let height = layout.size.height;
        let absolute_left = absolute.0 + left;
        let absolute_top = absolute.1 + top;
        let right = round_value(absolute_left + width, scale);
        let bottom = round_value(absolute_top + height, scale);
        let values = [
            round_value(left, scale),
            round_value(top, scale),
            right - round_value(absolute_left, scale),
            bottom - round_value(absolute_top, scale),
            layout.padding.left,
            layout.padding.right,
            layout.padding.top,
            layout.padding.bottom,
        ];
        let at = slot as usize * SLOT_FLOATS * 4;
        for (index, value) in values.iter().enumerate() {
            self.out[at + index * 4..at + index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let children: Vec<NodeId> = self.tree.child_ids(id).collect();
        for child in children {
            self.write(child, (absolute_left, absolute_top));
        }
    }
}
