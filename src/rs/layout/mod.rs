use mlua::{Buffer, Function, Lua, UserData, UserDataMethods, Value};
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

#[derive(Clone, PartialEq)]
struct Grid {
    columns: Vec<Track>,
    rows: Vec<Track>,
    auto_rows: Vec<Track>,
    gap: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Track {
    Auto,
    Length(f32),
    Percent(f32),
    Fraction(f32),
}

fn track(value: &Value) -> mlua::Result<Track> {
    let text = match value {
        Value::Integer(pixels) => return Ok(Track::Length(*pixels as f32)),
        Value::Number(pixels) => return Ok(Track::Length(*pixels as f32)),
        Value::String(text) => text.to_str()?.to_owned(),
        _ => String::new(),
    };
    let number = |part: &str| part.parse::<f32>().ok();
    if text == "auto" {
        Ok(Track::Auto)
    } else if let Some(part) = text.strip_suffix("fr").and_then(number) {
        Ok(Track::Fraction(part))
    } else if let Some(part) = text.strip_suffix('%').and_then(number) {
        Ok(Track::Percent(part / 100.0))
    } else {
        Err(mlua::Error::runtime(format!(
            "a grid track is a number of pixels, \"auto\", \"1fr\" or \"50%\", not {value:?}"
        )))
    }
}

fn tracks(value: &Value) -> mlua::Result<Vec<Track>> {
    match value {
        Value::Nil => Ok(Vec::new()),
        Value::Integer(count) => Ok(vec![Track::Fraction(1.0); (*count).clamp(0, 1000) as usize]),
        Value::Number(count) => Ok(vec![
            Track::Fraction(1.0);
            count.clamp(0.0, 1000.0) as usize
        ]),
        Value::Table(list) => list
            .clone()
            .sequence_values::<Value>()
            .map(|entry| track(&entry?))
            .collect(),
        _ => Ok(vec![track(value)?]),
    }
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
    buffer: Option<Buffer>,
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
    let fraction = scaled.rem_euclid(1.0);
    let rounded = if fraction.abs() < EPSILON {
        scaled - fraction
    } else if fraction > 0.5 || (fraction - 0.5).abs() < EPSILON {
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
            buffer: None,
        }
    }

    fn id(&self, slot: u32) -> mlua::Result<NodeId> {
        match self.nodes.get(slot as usize) {
            Some(Some(data)) => Ok(data.id),
            _ => Err(mlua::Error::runtime(format!("no layout node {slot}"))),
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

    fn restyle(&mut self, slot: u32, change: impl FnOnce(&mut Data)) -> mlua::Result<()> {
        let id = self.id(slot)?;
        let data = self.nodes[slot as usize].as_mut().unwrap();
        let before = (data.grid.clone(), data.place);
        change(data);
        if before == (data.grid.clone(), data.place) {
            return Ok(());
        }
        let style = data.style();
        self.tree
            .set_style(id, style)
            .map_err(mlua::Error::external)?;
        self.dirty = true;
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

fn vec_to_array(values: &[u8]) -> [f32; STYLE_FIELDS] {
    let mut raw = [0.0; STYLE_FIELDS];
    for (index, chunk) in values.chunks_exact(4).take(STYLE_FIELDS).enumerate() {
        raw[index] = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    raw
}

impl UserData for Layout {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("create", |_, this, text: bool| {
            let slot = match this.free.pop() {
                Some(slot) => slot,
                None => {
                    this.nodes.push(None);
                    (this.nodes.len() - 1) as u32
                }
            };
            let mut raw = [0.0; STYLE_FIELDS];
            raw[23] = f32::NAN;
            raw[28] = f32::NAN;
            raw[29] = f32::NAN;
            raw[30] = f32::NAN;
            raw[31] = f32::NAN;
            let margin = [0.0; 4];
            let id = this
                .tree
                .new_leaf_with_context(build(&raw, &margin), Context { slot, text })
                .map_err(mlua::Error::external)?;
            this.nodes[slot as usize] = Some(Data {
                id,
                raw,
                margin,
                grid: None,
                place: [0, 1, 0, 1],
            });
            this.dirty = true;
            Ok(slot)
        });

        methods.add_method_mut("style", |_, this, (slot, buffer): (u32, Buffer)| {
            if buffer.len() < STYLE_FIELDS * 4 {
                return Err(mlua::Error::runtime(format!(
                    "style buffer must be at least {} bytes",
                    STYLE_FIELDS * 4
                )));
            }
            let bytes = buffer.read_bytes::<{ STYLE_FIELDS * 4 }>(0);
            let raw = vec_to_array(&bytes);
            let id = this.id(slot)?;
            let data = this.nodes[slot as usize].as_mut().unwrap();
            if same(&data.raw, &raw) {
                return Ok(());
            }
            data.raw = raw;
            let style = data.style();
            this.tree
                .set_style(id, style)
                .map_err(mlua::Error::external)?;
            this.dirty = true;
            Ok(())
        });

        methods.add_method_mut(
            "margins",
            |_, this, (slot, top, right, bottom, left): (u32, f32, f32, f32, f32)| {
                let id = this.id(slot)?;
                let data = this.nodes[slot as usize].as_mut().unwrap();
                let margin = [top, right, bottom, left];
                if data.margin == margin {
                    return Ok(());
                }
                data.margin = margin;
                let style = data.style();
                this.tree
                    .set_style(id, style)
                    .map_err(mlua::Error::external)?;
                this.dirty = true;
                Ok(())
            },
        );

        methods.add_method_mut(
            "margin",
            |_, this, (slot, edge, value): (u32, usize, f32)| {
                let id = this.id(slot)?;
                let data = this.nodes[slot as usize].as_mut().unwrap();
                if edge > 3 || data.margin[edge] == value {
                    return Ok(());
                }
                data.margin[edge] = value;
                let style = data.style();
                this.tree
                    .set_style(id, style)
                    .map_err(mlua::Error::external)?;
                this.dirty = true;
                Ok(())
            },
        );

        methods.add_method_mut(
            "grid",
            |_,
             this,
             (slot, columns, rows, auto_rows, column_gap, row_gap): (
                u32,
                Value,
                Value,
                Value,
                f32,
                f32,
            )| {
                let grid = Grid {
                    columns: tracks(&columns)?,
                    rows: tracks(&rows)?,
                    auto_rows: tracks(&auto_rows)?,
                    gap: (column_gap, row_gap),
                };
                this.restyle(slot, |data| data.grid = Some(grid))
            },
        );

        methods.add_method_mut("flex", |_, this, slot: u32| {
            this.restyle(slot, |data| data.grid = None)
        });

        methods.add_method_mut(
            "place",
            |_, this, (slot, column, columns, row, rows): (u32, i16, i16, i16, i16)| {
                this.restyle(slot, |data| data.place = [column, columns, row, rows])
            },
        );

        methods.add_method_mut("dirty", |_, this, slot: u32| {
            let id = this.id(slot)?;
            this.tree.mark_dirty(id).map_err(mlua::Error::external)?;
            this.dirty = true;
            Ok(())
        });

        methods.add_method_mut(
            "insert",
            |_, this, (parent, child, index): (u32, u32, usize)| {
                let parent = this.id(parent)?;
                let child = this.id(child)?;
                this.tree
                    .insert_child_at_index(parent, index.saturating_sub(1), child)
                    .map_err(mlua::Error::external)?;
                this.dirty = true;
                Ok(())
            },
        );

        methods.add_method_mut("detach", |_, this, (parent, child): (u32, u32)| {
            let parent = this.id(parent)?;
            let child = this.id(child)?;
            this.tree
                .remove_child(parent, child)
                .map_err(mlua::Error::external)?;
            this.dirty = true;
            Ok(())
        });

        methods.add_method_mut("free", |_, this, slot: u32| {
            if this.nodes.get(slot as usize).is_some_and(Option::is_some) {
                this.release(slot);
                this.dirty = true;
            }
            Ok(())
        });

        methods.add_method_mut(
            "compute",
            |lua: &Lua, this, (root, width, height, measure): (u32, f32, f32, Function)| {
                let id = this.id(root)?;
                let slots = this.nodes.len();
                let needed = slots * SLOT_FLOATS * 4;
                let capacity = this.buffer.as_ref().map_or(0, Buffer::len);
                if capacity < needed {
                    let size = needed.max(capacity * 2).max(2048);
                    this.buffer = Some(lua.create_buffer_with_capacity(size)?);
                    this.out.resize(size, 0);
                    this.dirty = true;
                }
                let data = this.nodes[root as usize].as_mut().unwrap();
                let mut raw = data.raw;
                raw[7] = 1.0;
                raw[8] = width;
                raw[9] = 1.0;
                raw[10] = height;
                if !same(&data.raw, &raw) {
                    data.raw = raw;
                    let style = data.style();
                    this.tree
                        .set_style(id, style)
                        .map_err(mlua::Error::external)?;
                    this.dirty = true;
                }
                if this.dirty {
                    let mut failure: Option<mlua::Error> = None;
                    let available = Size {
                        width: AvailableSpace::Definite(width),
                        height: AvailableSpace::Definite(height),
                    };
                    let _ = this.tree.compute_layout_with_measure(
                        id,
                        available,
                        |inputs, _, context, style| {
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
                                    let (width_mode, width) = match (known.width, space.width) {
                                        (Some(value), _) => (1, value),
                                        (None, AvailableSpace::Definite(value)) => (2, value),
                                        _ => (0, 0.0),
                                    };
                                    let (height_mode, height) = match (known.height, space.height) {
                                        (Some(value), _) => (1, value),
                                        (None, AvailableSpace::Definite(value)) => (2, value),
                                        _ => (0, 0.0),
                                    };
                                    match measure.call::<(f32, f32)>((
                                        slot,
                                        width,
                                        width_mode,
                                        height,
                                        height_mode,
                                    )) {
                                        Ok((width, height)) => Size { width, height },
                                        Err(error) => {
                                            failure = Some(error);
                                            Size::ZERO
                                        }
                                    }
                                },
                            )
                        },
                    );
                    if let Some(error) = failure {
                        return Err(error);
                    }
                    this.write(id, (0.0, 0.0));
                    if let Some(buffer) = &this.buffer {
                        buffer.write_bytes(0, &this.out);
                    }
                    this.dirty = false;
                }
                Ok(this.buffer.clone())
            },
        );
    }
}

pub fn register(lua: &Lua, clover: &mlua::Table) -> mlua::Result<()> {
    clover.set(
        "layoutEngine",
        std::env::var("CLOVER_LAYOUT").unwrap_or_else(|_| "native".to_string()),
    )?;
    clover.set(
        "newLayout",
        lua.create_function(|_, scale: f32| Ok(Layout::new(scale)))?,
    )
}
