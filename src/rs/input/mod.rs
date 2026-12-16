use std::path::PathBuf;

use mlua::{Lua, Table};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::CursorIcon,
};

pub const LINE_PIXELS: f64 = 40.0;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl From<ModifiersState> for Modifiers {
    fn from(state: ModifiersState) -> Self {
        Self {
            shift: state.shift_key(),
            ctrl: state.control_key(),
            alt: state.alt_key(),
            meta: state.super_key(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    PointerMove {
        x: f64,
        y: f64,
    },
    PointerButton {
        x: f64,
        y: f64,
        button: u16,
        pressed: bool,
    },
    PointerLeave,
    Touch {
        phase: &'static str,
        x: f64,
        y: f64,
    },
    Scroll {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        line: bool,
    },
    Pinch {
        x: f64,
        y: f64,
        delta: f64,
    },
    Key {
        key: String,
        code: String,
        pressed: bool,
        repeat: bool,
    },
    Text(String),
    Composition {
        text: String,
        start: Option<usize>,
        end: Option<usize>,
    },
    WindowFocus(bool),
    FilesDropped(Vec<PathBuf>),
    Host(crate::system::HostEvent),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InputEvent {
    pub kind: Kind,
    pub time: f64,
    pub modifiers: Modifiers,
    pub buttons: u32,
}

pub fn button_number(button: MouseButton) -> u16 {
    match button {
        MouseButton::Left => 1,
        MouseButton::Right => 2,
        MouseButton::Middle => 3,
        MouseButton::Back => 4,
        MouseButton::Forward => 5,
        MouseButton::Other(number) => 6 + number,
    }
}

pub fn button_bit(button: u16) -> u32 {
    if (1..=31).contains(&button) {
        1 << (button - 1)
    } else {
        0
    }
}

pub fn pressed(state: ElementState) -> bool {
    state == ElementState::Pressed
}

pub fn key_name(key: &Key) -> String {
    match key {
        Key::Character(text) => text.to_string(),
        Key::Named(NamedKey::Space) => " ".to_string(),
        Key::Named(NamedKey::Super) | Key::Named(NamedKey::Meta) => "Meta".to_string(),
        Key::Named(named) => format!("{named:?}"),
        Key::Dead(_) => "Dead".to_string(),
        Key::Unidentified(_) => "Unidentified".to_string(),
    }
}

pub fn code_name(key: &PhysicalKey) -> String {
    match key {
        PhysicalKey::Code(KeyCode::SuperLeft) => "MetaLeft".to_string(),
        PhysicalKey::Code(KeyCode::SuperRight) => "MetaRight".to_string(),
        PhysicalKey::Code(code) => format!("{code:?}"),
        PhysicalKey::Unidentified(_) => "Unidentified".to_string(),
    }
}

pub const CURSORS: [(&str, CursorIcon); 24] = [
    ("default", CursorIcon::Default),
    ("pointer", CursorIcon::Pointer),
    ("text", CursorIcon::Text),
    ("grab", CursorIcon::Grab),
    ("grabbing", CursorIcon::Grabbing),
    ("crosshair", CursorIcon::Crosshair),
    ("not-allowed", CursorIcon::NotAllowed),
    ("no-drop", CursorIcon::NoDrop),
    ("move", CursorIcon::Move),
    ("wait", CursorIcon::Wait),
    ("progress", CursorIcon::Progress),
    ("help", CursorIcon::Help),
    ("context-menu", CursorIcon::ContextMenu),
    ("cell", CursorIcon::Cell),
    ("alias", CursorIcon::Alias),
    ("copy", CursorIcon::Copy),
    ("zoom-in", CursorIcon::ZoomIn),
    ("zoom-out", CursorIcon::ZoomOut),
    ("ew-resize", CursorIcon::EwResize),
    ("ns-resize", CursorIcon::NsResize),
    ("nesw-resize", CursorIcon::NeswResize),
    ("nwse-resize", CursorIcon::NwseResize),
    ("col-resize", CursorIcon::ColResize),
    ("row-resize", CursorIcon::RowResize),
];

pub fn cursor_icon(name: &str) -> Option<CursorIcon> {
    CURSORS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, icon)| *icon)
}

pub fn is_text(text: &str, modifiers: Modifiers) -> bool {
    if modifiers.ctrl || modifiers.meta {
        return false;
    }
    !text.is_empty() && text.chars().any(|ch| !ch.is_control())
}

fn modifiers_table(lua: &Lua, modifiers: Modifiers) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.set("Shift", modifiers.shift)?;
    table.set("Ctrl", modifiers.ctrl)?;
    table.set("Alt", modifiers.alt)?;
    table.set("Meta", modifiers.meta)?;
    Ok(table)
}

impl InputEvent {
    pub fn to_lua(&self, lua: &Lua) -> mlua::Result<Table> {
        let table = lua.create_table()?;
        table.set("Time", self.time)?;
        table.set("Modifiers", modifiers_table(lua, self.modifiers)?)?;
        table.set("Buttons", self.buttons)?;
        match &self.kind {
            Kind::PointerMove { x, y } => {
                table.set("Kind", "PointerMove")?;
                table.set("X", *x)?;
                table.set("Y", *y)?;
            }
            Kind::PointerButton {
                x,
                y,
                button,
                pressed,
            } => {
                table.set("Kind", if *pressed { "PointerDown" } else { "PointerUp" })?;
                table.set("X", *x)?;
                table.set("Y", *y)?;
                table.set("Button", *button)?;
            }
            Kind::PointerLeave => table.set("Kind", "PointerLeave")?,
            Kind::Touch { phase, x, y } => {
                table.set("Kind", "Touch")?;
                table.set("Phase", *phase)?;
                table.set("X", *x)?;
                table.set("Y", *y)?;
            }
            Kind::Scroll { x, y, dx, dy, line } => {
                table.set("Kind", "Scroll")?;
                table.set("X", *x)?;
                table.set("Y", *y)?;
                table.set("DeltaX", *dx)?;
                table.set("DeltaY", *dy)?;
                table.set("Unit", if *line { "Line" } else { "Pixel" })?;
            }
            Kind::Pinch { x, y, delta } => {
                table.set("Kind", "Pinch")?;
                table.set("X", *x)?;
                table.set("Y", *y)?;
                table.set("Delta", *delta)?;
            }
            Kind::Key {
                key,
                code,
                pressed,
                repeat,
            } => {
                table.set("Kind", if *pressed { "KeyDown" } else { "KeyUp" })?;
                table.set("Key", key.as_str())?;
                table.set("Code", code.as_str())?;
                table.set("Repeat", *repeat)?;
            }
            Kind::Text(text) => {
                table.set("Kind", "TextInput")?;
                table.set("Text", text.as_str())?;
            }
            Kind::Composition { text, start, end } => {
                table.set("Kind", "Composition")?;
                table.set("Text", text.as_str())?;
                table.set("CursorStart", *start)?;
                table.set("CursorEnd", *end)?;
            }
            Kind::WindowFocus(focused) => {
                table.set("Kind", "WindowFocus")?;
                table.set("Focused", *focused)?;
            }
            Kind::Host(host) => {
                table.set("Kind", "Host")?;
                table.set("Name", host.name.as_str())?;
                table.set("Id", host.id)?;
                if let Some(text) = &host.text {
                    table.set("Text", text.as_str())?;
                }
                if let Some(flag) = host.flag {
                    table.set("Flag", flag)?;
                }
                let list = lua.create_table()?;
                for (index, item) in host.items.iter().enumerate() {
                    list.set(index + 1, item.as_str())?;
                }
                table.set("Items", list)?;
            }
            Kind::FilesDropped(paths) => {
                table.set("Kind", "FilesDropped")?;
                let list = lua.create_table()?;
                for (index, path) in paths.iter().enumerate() {
                    list.set(index + 1, path.to_string_lossy().into_owned())?;
                }
                table.set("Paths", list)?;
            }
        }
        Ok(table)
    }
}

pub fn push(pending: &mut Vec<InputEvent>, event: InputEvent) {
    match (&event.kind, pending.last_mut()) {
        (Kind::PointerMove { .. }, Some(last)) if matches!(last.kind, Kind::PointerMove { .. }) => {
            *last = event;
        }
        (Kind::FilesDropped(paths), Some(last)) if matches!(last.kind, Kind::FilesDropped(_)) => {
            if let Kind::FilesDropped(existing) = &mut last.kind {
                existing.extend(paths.iter().cloned());
            }
        }
        (
            Kind::Scroll {
                x,
                y,
                dx,
                dy,
                line,
            },
            Some(last),
        ) if matches!(last.kind, Kind::Scroll { line: prev_line, .. } if prev_line == *line)
            && last.modifiers == event.modifiers
            && last.buttons == event.buttons =>
        {
            if let Kind::Scroll {
                x: previous_pos_x,
                y: previous_pos_y,
                dx: previous_x,
                dy: previous_y,
                ..
            } = &mut last.kind
            {
                *previous_pos_x = *x;
                *previous_pos_y = *y;
                *previous_x += dx;
                *previous_y += dy;
            }
            last.time = event.time;
        }
        (Kind::Pinch { x, y, delta }, Some(last))
            if matches!(last.kind, Kind::Pinch { .. })
                && last.modifiers == event.modifiers
                && last.buttons == event.buttons =>
        {
            if let Kind::Pinch {
                x: previous_x,
                y: previous_y,
                delta: previous,
            } = &mut last.kind
            {
                *previous_x = *x;
                *previous_y = *y;
                *previous = (1.0 + *previous) * (1.0 + delta) - 1.0;
            }
            last.time = event.time;
        }
        _ => pending.push(event),
    }
}

pub fn parse_replay(text: &str) -> Result<Vec<InputEvent>, String> {
    let mut events = Vec::new();
    let mut buttons = 0u32;
    let mut modifiers = Modifiers::default();
    for (number, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let fail = |message: &str| format!("replay line {}: {message}: {raw}", number + 1);
        let parts: Vec<&str> = line.split_whitespace().collect();
        let time: f64 = parts[0].parse().map_err(|_| fail("bad time"))?;
        let word = *parts.get(1).ok_or_else(|| fail("missing event"))?;
        let args = &parts[2..];
        let float = |index: usize| -> Result<f64, String> {
            args.get(index)
                .ok_or_else(|| fail("missing argument"))?
                .parse()
                .map_err(|_| fail("bad number"))
        };
        let kind = match word {
            "move" => Kind::PointerMove {
                x: float(0)?,
                y: float(1)?,
            },
            "down" | "up" => {
                let button = if args.len() > 2 { float(2)? as u16 } else { 1 };
                let pressed = word == "down";
                if pressed {
                    buttons |= button_bit(button);
                } else {
                    buttons &= !button_bit(button);
                }
                Kind::PointerButton {
                    x: float(0)?,
                    y: float(1)?,
                    button,
                    pressed,
                }
            }
            "leave" => Kind::PointerLeave,
            "scroll" => Kind::Scroll {
                x: float(0)?,
                y: float(1)?,
                dx: float(2)?,
                dy: float(3)?,
                line: false,
            },
            "pinch" => Kind::Pinch {
                x: float(0)?,
                y: float(1)?,
                delta: float(2)?,
            },
            "keydown" | "keyup" => Kind::Key {
                code: args
                    .first()
                    .ok_or_else(|| fail("missing code"))?
                    .to_string(),
                key: args.get(1).unwrap_or(&args[0]).replace("Space", " "),
                pressed: word == "keydown",
                repeat: false,
            },
            "text" => Kind::Text(args.join(" ")),
            "focus" => Kind::WindowFocus(float(0)? != 0.0),
            "mods" => {
                modifiers = Modifiers {
                    shift: args.contains(&"shift"),
                    ctrl: args.contains(&"ctrl"),
                    alt: args.contains(&"alt"),
                    meta: args.contains(&"meta"),
                };
                continue;
            }
            other => return Err(fail(&format!("unknown event {other}"))),
        };
        events.push(InputEvent {
            kind,
            time,
            modifiers,
            buttons,
        });
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_are_their_text() {
        assert_eq!(key_name(&Key::Character("a".into())), "a");
        assert_eq!(key_name(&Key::Character("A".into())), "A");
        assert_eq!(key_name(&Key::Character("é".into())), "é");
    }

    #[test]
    fn space_is_a_space() {
        assert_eq!(key_name(&Key::Named(NamedKey::Space)), " ");
    }

    #[test]
    fn named_keys_use_dom_names() {
        assert_eq!(key_name(&Key::Named(NamedKey::Enter)), "Enter");
        assert_eq!(key_name(&Key::Named(NamedKey::ArrowLeft)), "ArrowLeft");
        assert_eq!(key_name(&Key::Named(NamedKey::Escape)), "Escape");
        assert_eq!(key_name(&Key::Named(NamedKey::Backspace)), "Backspace");
        assert_eq!(key_name(&Key::Named(NamedKey::Tab)), "Tab");
        assert_eq!(key_name(&Key::Named(NamedKey::F5)), "F5");
        assert_eq!(key_name(&Key::Named(NamedKey::PageDown)), "PageDown");
        assert_eq!(key_name(&Key::Named(NamedKey::Delete)), "Delete");
        assert_eq!(key_name(&Key::Named(NamedKey::Shift)), "Shift");
        assert_eq!(key_name(&Key::Named(NamedKey::Control)), "Control");
    }

    #[test]
    fn the_super_key_is_meta() {
        assert_eq!(key_name(&Key::Named(NamedKey::Super)), "Meta");
        assert_eq!(key_name(&Key::Named(NamedKey::Meta)), "Meta");
        assert_eq!(
            code_name(&PhysicalKey::Code(KeyCode::SuperLeft)),
            "MetaLeft"
        );
        assert_eq!(
            code_name(&PhysicalKey::Code(KeyCode::SuperRight)),
            "MetaRight"
        );
    }

    #[test]
    fn physical_keys_use_dom_codes() {
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::KeyA)), "KeyA");
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::Digit1)), "Digit1");
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::Enter)), "Enter");
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::Space)), "Space");
        assert_eq!(
            code_name(&PhysicalKey::Code(KeyCode::ShiftLeft)),
            "ShiftLeft"
        );
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::ArrowUp)), "ArrowUp");
        assert_eq!(
            code_name(&PhysicalKey::Code(KeyCode::BracketLeft)),
            "BracketLeft"
        );
        assert_eq!(code_name(&PhysicalKey::Code(KeyCode::Numpad5)), "Numpad5");
    }

    #[test]
    fn cursor_names_are_css_names() {
        assert_eq!(cursor_icon("pointer"), Some(CursorIcon::Pointer));
        assert_eq!(cursor_icon("text"), Some(CursorIcon::Text));
        assert_eq!(cursor_icon("ew-resize"), Some(CursorIcon::EwResize));
        assert_eq!(cursor_icon("not-allowed"), Some(CursorIcon::NotAllowed));
        assert_eq!(cursor_icon("nonsense"), None);
        let mut names: Vec<&str> = CURSORS.iter().map(|(name, _)| *name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), CURSORS.len());
    }

    #[test]
    fn buttons_are_numbered_from_one() {
        assert_eq!(button_number(MouseButton::Left), 1);
        assert_eq!(button_number(MouseButton::Right), 2);
        assert_eq!(button_number(MouseButton::Middle), 3);
        assert_eq!(button_number(MouseButton::Back), 4);
        assert_eq!(button_number(MouseButton::Forward), 5);
        assert_eq!(button_bit(1), 1);
        assert_eq!(button_bit(2), 2);
        assert_eq!(button_bit(3), 4);
    }

    #[test]
    fn control_characters_are_not_text() {
        let none = Modifiers::default();
        assert!(is_text("a", none));
        assert!(is_text("é", none));
        assert!(!is_text("\r", none));
        assert!(!is_text("\u{7f}", none));
        assert!(!is_text("", none));
        assert!(!is_text("c", Modifiers { ctrl: true, ..none }));
        assert!(!is_text("c", Modifiers { meta: true, ..none }));
        assert!(is_text(
            "C",
            Modifiers {
                shift: true,
                ..none
            }
        ));
    }

    fn at(kind: Kind, time: f64) -> InputEvent {
        InputEvent {
            kind,
            time,
            modifiers: Modifiers::default(),
            buttons: 0,
        }
    }

    #[test]
    fn consecutive_moves_are_merged() {
        let mut pending = Vec::new();
        push(&mut pending, at(Kind::PointerMove { x: 1.0, y: 1.0 }, 0.1));
        push(&mut pending, at(Kind::PointerMove { x: 2.0, y: 2.0 }, 0.2));
        push(&mut pending, at(Kind::PointerMove { x: 3.0, y: 3.0 }, 0.3));
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, Kind::PointerMove { x: 3.0, y: 3.0 });
    }

    #[test]
    fn a_move_is_never_merged_across_a_button() {
        let mut pending = Vec::new();
        push(&mut pending, at(Kind::PointerMove { x: 1.0, y: 1.0 }, 0.1));
        push(
            &mut pending,
            at(
                Kind::PointerButton {
                    x: 1.0,
                    y: 1.0,
                    button: 1,
                    pressed: true,
                },
                0.2,
            ),
        );
        push(&mut pending, at(Kind::PointerMove { x: 5.0, y: 5.0 }, 0.3));
        assert_eq!(pending.len(), 3);
    }

    #[test]
    fn a_move_is_never_merged_across_a_key() {
        let mut pending = Vec::new();
        push(&mut pending, at(Kind::PointerMove { x: 1.0, y: 1.0 }, 0.1));
        push(
            &mut pending,
            at(
                Kind::Key {
                    key: "a".into(),
                    code: "KeyA".into(),
                    pressed: true,
                    repeat: false,
                },
                0.2,
            ),
        );
        push(&mut pending, at(Kind::PointerMove { x: 5.0, y: 5.0 }, 0.3));
        assert_eq!(pending.len(), 3);
    }

    #[test]
    fn scrolls_are_added_together() {
        let mut pending = Vec::new();
        let scroll = |dy: f64| Kind::Scroll {
            x: 1.0,
            y: 1.0,
            dx: 0.0,
            dy,
            line: false,
        };
        push(&mut pending, at(scroll(10.0), 0.1));
        push(&mut pending, at(scroll(15.0), 0.2));
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, scroll(25.0));
    }

    #[test]
    fn dropped_files_are_gathered() {
        let mut pending = Vec::new();
        push(&mut pending, at(Kind::FilesDropped(vec!["a".into()]), 0.1));
        push(&mut pending, at(Kind::FilesDropped(vec!["b".into()]), 0.1));
        assert_eq!(
            pending[0].kind,
            Kind::FilesDropped(vec!["a".into(), "b".into()])
        );
    }

    #[test]
    fn a_replay_file_is_parsed() {
        let events = parse_replay(
            "# a comment\n0.1 move 30 30\n0.2 down 30 30\n0.3 up 30 30 2\n0.4 keydown KeyA a\n0.5 text hello world\n",
        )
        .unwrap();
        assert_eq!(events.len(), 5);
        assert_eq!(events[0].kind, Kind::PointerMove { x: 30.0, y: 30.0 });
        assert_eq!(events[1].buttons, 1);
        assert_eq!(events[2].buttons, 1);
        assert_eq!(events[4].kind, Kind::Text("hello world".into()));
        assert!(parse_replay("0.1 nonsense").is_err());
        assert!(parse_replay("x move 1 1").is_err());
        assert!(parse_replay("0.1 move 1").is_err());
    }
}
