use clover_core::layout::{Error, Grid, Layout, STYLE_FIELDS, Track};
use mlua::{Buffer, Function, Lua, UserData, UserDataMethods, Value};

struct Handle {
    layout: Layout,
    buffer: Option<Buffer>,
}

fn track(value: &Value) -> mlua::Result<Track> {
    let parsed = match value {
        Value::Integer(pixels) => Some(Track::Length(*pixels as f32)),
        Value::Number(pixels) => Some(Track::Length(*pixels as f32)),
        Value::String(text) => Track::parse(&text.to_str()?),
        _ => None,
    };
    parsed.ok_or_else(|| {
        mlua::Error::runtime(format!(
            "a grid track is a number of pixels, \"auto\", \"1fr\" or \"50%\", not {value:?}"
        ))
    })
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

fn style_of(buffer: &Buffer) -> mlua::Result<[f32; STYLE_FIELDS]> {
    if buffer.len() < STYLE_FIELDS * 4 {
        return Err(mlua::Error::runtime(format!(
            "style buffer must be at least {} bytes",
            STYLE_FIELDS * 4
        )));
    }
    let bytes = buffer.read_bytes::<{ STYLE_FIELDS * 4 }>(0);
    Ok(core::array::from_fn(|index| {
        let at = index * 4;
        f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    }))
}

fn runtime(result: Result<(), String>) -> mlua::Result<()> {
    result.map_err(mlua::Error::runtime)
}

impl UserData for Handle {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("create", |_, this, text: bool| {
            this.layout.create(text).map_err(mlua::Error::runtime)
        });
        methods.add_method_mut("style", |_, this, (slot, buffer): (u32, Buffer)| {
            runtime(this.layout.style(slot, style_of(&buffer)?))
        });
        methods.add_method_mut(
            "margins",
            |_, this, (slot, top, right, bottom, left): (u32, f32, f32, f32, f32)| {
                runtime(this.layout.margins(slot, [top, right, bottom, left]))
            },
        );
        methods.add_method_mut(
            "margin",
            |_, this, (slot, edge, value): (u32, usize, f32)| {
                runtime(this.layout.margin(slot, edge, value))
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
                runtime(this.layout.grid(slot, Some(grid)))
            },
        );
        methods.add_method_mut("flex", |_, this, slot: u32| {
            runtime(this.layout.grid(slot, None))
        });
        methods.add_method_mut(
            "place",
            |_, this, (slot, column, columns, row, rows): (u32, i16, i16, i16, i16)| {
                runtime(this.layout.place(slot, [column, columns, row, rows]))
            },
        );
        methods.add_method_mut("dirty", |_, this, slot: u32| {
            runtime(this.layout.mark_dirty(slot))
        });
        methods.add_method_mut(
            "insert",
            |_, this, (parent, child, index): (u32, u32, usize)| {
                runtime(this.layout.insert(parent, child, index))
            },
        );
        methods.add_method_mut("detach", |_, this, (parent, child): (u32, u32)| {
            runtime(this.layout.detach(parent, child))
        });
        methods.add_method_mut("free", |_, this, slot: u32| {
            this.layout.remove(slot);
            Ok(())
        });
        methods.add_method_mut(
            "compute",
            |lua: &Lua, this, (root, width, height, measure): (u32, f32, f32, Function)| {
                this.layout
                    .compute(root, width, height, |asked| {
                        measure.call::<(f32, f32)>((
                            asked.slot,
                            asked.width,
                            asked.width_mode,
                            asked.height,
                            asked.height_mode,
                        ))
                    })
                    .map_err(|error| match error {
                        Error::Layout(message) => mlua::Error::runtime(message),
                        Error::Measure(error) => error,
                    })?;
                let output = this.layout.output();
                let buffer = match &this.buffer {
                    Some(buffer) if buffer.len() >= output.len() => buffer.clone(),
                    _ => {
                        let buffer = lua.create_buffer_with_capacity(output.len())?;
                        this.buffer = Some(buffer.clone());
                        buffer
                    }
                };
                buffer.write_bytes(0, output);
                Ok(buffer)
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
        lua.create_function(|_, scale: f32| {
            Ok(Handle {
                layout: Layout::new(scale),
                buffer: None,
            })
        })?,
    )
}
