pub mod package;
pub mod require;
pub mod watch;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
};

use mlua::{Function, Lua, RegistryKey, Table, Value};

pub type ReloadStore = Rc<RefCell<HashMap<String, String>>>;

#[derive(Default, Clone)]
pub struct LoadOptions {
    pub watch_paths: Option<Arc<Mutex<HashSet<PathBuf>>>>,
    pub reload_store: Option<ReloadStore>,
    pub reload_count: u32,
    pub watch_enabled: bool,
}

use crate::{
    drawlist::{self, DrawList},
    fonts::{self, Fonts, Paragraph, ShapeOptions},
    input::{self, InputEvent},
};

#[derive(Clone)]
pub struct Window {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub insets: crate::chrome::Insets,
    pub dark: bool,
    pub reduced_motion: bool,
    pub a11y: crate::chrome::AccessibilityPrefs,
    pub accent: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImeRequest {
    pub enabled: bool,
    pub area: Option<(f64, f64, f64, f64)>,
}

#[derive(Clone, Debug)]
pub enum WindowAction {
    SetTitle(String),
    SetPosition(f64, f64),
    SetVisible(bool),
    SetFullscreen(bool),
    SetResizable(bool),
    Minimize,
    Maximize(bool),
    Focus,
    SetVibrancy(Option<String>),
    SetBadge(Option<String>),
}

#[derive(Default, Clone)]
pub struct Requests {
    frame: Rc<Cell<bool>>,
    after: Rc<Cell<Option<f64>>>,
    cursor: Rc<RefCell<Option<String>>>,
    ime: Rc<RefCell<Option<ImeRequest>>>,
    exit: Rc<Cell<bool>>,
    menus: Rc<RefCell<Option<Vec<crate::menus::Entry>>>>,
    popup_menu: Rc<RefCell<Option<(Vec<crate::menus::Entry>, Option<(f64, f64)>)>>>,
    window_actions: Rc<RefCell<Vec<WindowAction>>>,
    chrome: Rc<Cell<Option<crate::chrome::ChromeRequest>>>,
    lights: Rc<Cell<Option<(f64, f64)>>>,
    drag: Rc<RefCell<crate::chrome::DragRegions>>,
    intercept_close: Rc<Cell<bool>>,
    min_size: Rc<Cell<Option<(f64, f64)>>>,
    min_size_pending: Rc<Cell<Option<(f64, f64)>>>,
    aspect: Rc<Cell<Option<Option<(f64, f64)>>>>,
    size: Rc<Cell<Option<(f64, f64)>>>,
    transparent: Rc<Cell<bool>>,
}

impl Requests {
    pub fn transparent(&self) -> bool {
        self.transparent.get()
    }

    pub fn min_size(&self) -> Option<(f64, f64)> {
        self.min_size.get()
    }

    pub fn take_cursor(&self) -> Option<String> {
        self.cursor.borrow_mut().take()
    }

    pub fn take_ime(&self) -> Option<ImeRequest> {
        self.ime.borrow_mut().take()
    }

    pub fn take_size(&self) -> Option<(f64, f64)> {
        self.size.take()
    }

    pub fn take_min_size(&self) -> Option<(f64, f64)> {
        self.min_size_pending.take()
    }

    pub fn take_aspect(&self) -> Option<Option<(f64, f64)>> {
        self.aspect.take()
    }

    pub fn lights(&self) -> Option<(f64, f64)> {
        self.lights.get()
    }

    pub fn chrome(&self) -> Option<crate::chrome::ChromeRequest> {
        self.chrome.get()
    }

    pub fn drag_hits(&self, x: f64, y: f64) -> bool {
        self.drag.borrow().hits(x, y)
    }

    pub fn take_menus(&self) -> Option<Vec<crate::menus::Entry>> {
        self.menus.borrow_mut().take()
    }

    pub fn take_popup_menu(&self) -> Option<(Vec<crate::menus::Entry>, Option<(f64, f64)>)> {
        self.popup_menu.borrow_mut().take()
    }

    pub fn take_window_actions(&self) -> Vec<WindowAction> {
        std::mem::take(&mut *self.window_actions.borrow_mut())
    }

    pub fn take_exit(&self) -> bool {
        self.exit.replace(false)
    }

    pub fn intercepts_close(&self) -> bool {
        self.intercept_close.get()
    }

    pub fn take_frame(&self) -> bool {
        self.frame.replace(false)
    }

    pub fn take_after(&self) -> Option<f64> {
        self.after.take()
    }
}

pub struct Script {
    lua: Lua,
    window: Table,
    system: Table,
    frame: Function,
    report: Option<Function>,
    reset: Option<Function>,
    destroy: Option<Function>,
    save_hooks: Rc<RefCell<Vec<RegistryKey>>>,
    a11y: Rc<RefCell<crate::a11y::Accessibility>>,
    pub requests: Requests,
    pub on_demand: bool,
}

fn register_host(lua: &Lua, clover: &Table, requests: &Requests) -> mlua::Result<()> {
    let cursor = lua.create_table()?;
    let pending = requests.cursor.clone();
    cursor.set(
        "set",
        lua.create_function(move |_, name: String| {
            if input::cursor_icon(&name).is_none() {
                let names: Vec<&str> = input::CURSORS.iter().map(|(name, _)| *name).collect();
                return Err(mlua::Error::runtime(format!(
                    "there is no cursor named \"{name}\". The names are {}",
                    names.join(", ")
                )));
            }
            *pending.borrow_mut() = Some(name);
            Ok(())
        })?,
    )?;
    clover.set("cursor", cursor)?;

    let ime = lua.create_table()?;
    let pending = requests.ime.clone();
    ime.set(
        "set",
        lua.create_function(
            move |_,
                  (enabled, x, y, width, height): (
                bool,
                Option<f64>,
                Option<f64>,
                Option<f64>,
                Option<f64>,
            )| {
                let area = match (x, y, width, height) {
                    (Some(x), Some(y), Some(width), Some(height)) => Some((x, y, width, height)),
                    _ => None,
                };
                *pending.borrow_mut() = Some(ImeRequest { enabled, area });
                Ok(())
            },
        )?,
    )?;
    clover.set("ime", ime)?;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    register_clipboard(lua, clover)?;
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn register_clipboard(lua: &Lua, clover: &Table) -> mlua::Result<()> {
    let clipboard = lua.create_table()?;
    clipboard.set(
        "getText",
        lua.create_function(|_, ()| {
            let mut board = arboard::Clipboard::new().map_err(|err| {
                mlua::Error::runtime(format!("the clipboard is not available: {err}"))
            })?;
            Ok(board.get_text().ok())
        })?,
    )?;
    clipboard.set(
        "setText",
        lua.create_function(|_, text: String| {
            let mut board = arboard::Clipboard::new().map_err(|err| {
                mlua::Error::runtime(format!("the clipboard is not available: {err}"))
            })?;
            board.set_text(text).map_err(|err| {
                mlua::Error::runtime(format!("cannot write to the clipboard: {err}"))
            })?;
            Ok(())
        })?,
    )?;
    clover.set("clipboard", clipboard)?;
    Ok(())
}

fn register_requests(lua: &Lua, clover: &Table, requests: &Requests) -> mlua::Result<()> {
    register_host(lua, clover, requests)?;
    let frame = requests.frame.clone();
    clover.set(
        "requestFrame",
        lua.create_function(move |_, ()| {
            frame.set(true);
            Ok(())
        })?,
    )?;
    let exit = requests.exit.clone();
    clover.set(
        "exit",
        lua.create_function(move |_, ()| {
            exit.set(true);
            Ok(())
        })?,
    )?;
    let intercept = requests.intercept_close.clone();
    clover.set(
        "interceptClose",
        lua.create_function(move |_, on: bool| {
            intercept.set(on);
            Ok(())
        })?,
    )?;
    let after = requests.after.clone();
    clover.set(
        "requestFrameAfter",
        lua.create_function(move |_, seconds: f64| {
            let wanted = seconds.max(0.0);
            after.set(Some(match after.get() {
                Some(existing) => existing.min(wanted),
                None => wanted,
            }));
            Ok(())
        })?,
    )
}

fn rects(list: &Table) -> mlua::Result<Vec<crate::chrome::Rect>> {
    let mut out = Vec::new();
    for rect in list.sequence_values::<Table>() {
        let rect = rect?;
        out.push(crate::chrome::Rect {
            x: rect.get(1)?,
            y: rect.get(2)?,
            width: rect.get(3)?,
            height: rect.get(4)?,
        });
    }
    Ok(out)
}

fn register_chrome(lua: &Lua, window: &Table, requests: &Requests) -> mlua::Result<()> {
    let insets = lua.create_table()?;
    insets.set("Top", 0.0)?;
    insets.set("Left", 0.0)?;
    insets.set("ButtonCenter", 0.0)?;
    insets.set("ButtonBottom", 0.0)?;
    insets.set("Radius", 0.0)?;
    insets.set("Bottom", 0.0)?;
    window.set("Insets", insets)?;

    let lights = requests.lights.clone();
    window.set(
        "setTrafficLights",
        lua.create_function(move |_, (x, y): (f64, f64)| {
            lights.set(Some((x, y)));
            Ok(())
        })?,
    )?;

    let transparency = requests.transparent.clone();
    window.set(
        "setTransparent",
        lua.create_function(move |_, flag: bool| {
            transparency.set(flag);
            Ok(())
        })?,
    )?;

    let minimum = requests.min_size.clone();
    let minimum_pending = requests.min_size_pending.clone();
    window.set(
        "setMinSize",
        lua.create_function(move |_, (width, height): (f64, f64)| {
            minimum.set(Some((width, height)));
            minimum_pending.set(Some((width, height)));
            Ok(())
        })?,
    )?;

    let resize = requests.size.clone();
    window.set(
        "setSize",
        lua.create_function(move |_, (width, height): (f64, f64)| {
            if width >= 1.0 && height >= 1.0 {
                resize.set(Some((width, height)));
            }
            Ok(())
        })?,
    )?;

    let aspect = requests.aspect.clone();
    window.set(
        "setAspectRatio",
        lua.create_function(move |_, (width, height): (Option<f64>, Option<f64>)| {
            let ratio = match (width, height) {
                (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some((width, height)),
                _ => None,
            };
            aspect.set(Some(ratio));
            Ok(())
        })?,
    )?;

    let chrome = requests.chrome.clone();
    window.set(
        "setChrome",
        lua.create_function(move |_, options: Table| {
            let titlebar = options.get::<Option<String>>("Titlebar")?;
            chrome.set(Some(crate::chrome::ChromeRequest {
                titlebar_transparent: titlebar.as_deref() == Some("Transparent"),
                fullsize_content: options
                    .get::<Option<bool>>("FullSizeContent")?
                    .unwrap_or(false),
                title_hidden: !options.get::<Option<bool>>("TitleVisible")?.unwrap_or(true),
            }));
            Ok(())
        })?,
    )?;

    let drag = requests.drag.clone();
    window.set(
        "setDragRegions",
        lua.create_function(move |_, (regions, exclude): (Table, Table)| {
            *drag.borrow_mut() = crate::chrome::DragRegions {
                drag: rects(&regions)?,
                exclude: rects(&exclude)?,
            };
            Ok(())
        })?,
    )?;

    let push_action = |action_fn: fn() -> WindowAction| {
        let actions = requests.window_actions.clone();
        lua.create_function(move |_, ()| {
            actions.borrow_mut().push(action_fn());
            Ok(())
        })
    };
    let actions = requests.window_actions.clone();
    window.set(
        "setTitle",
        lua.create_function(move |_, title: String| {
            actions.borrow_mut().push(WindowAction::SetTitle(title));
            Ok(())
        })?,
    )?;
    let actions = requests.window_actions.clone();
    window.set(
        "setResizable",
        lua.create_function(move |_, resizable: bool| {
            actions
                .borrow_mut()
                .push(WindowAction::SetResizable(resizable));
            Ok(())
        })?,
    )?;
    let actions = requests.window_actions.clone();
    window.set(
        "setPosition",
        lua.create_function(move |_, (x, y): (f64, f64)| {
            actions.borrow_mut().push(WindowAction::SetPosition(x, y));
            Ok(())
        })?,
    )?;
    let actions = requests.window_actions.clone();
    window.set(
        "setVisible",
        lua.create_function(move |_, visible: bool| {
            actions.borrow_mut().push(WindowAction::SetVisible(visible));
            Ok(())
        })?,
    )?;
    let actions = requests.window_actions.clone();
    window.set(
        "setFullscreen",
        lua.create_function(move |_, on: bool| {
            actions.borrow_mut().push(WindowAction::SetFullscreen(on));
            Ok(())
        })?,
    )?;
    window.set("minimize", push_action(|| WindowAction::Minimize)?)?;
    let actions = requests.window_actions.clone();
    window.set(
        "maximize",
        lua.create_function(move |_, on: Option<bool>| {
            actions
                .borrow_mut()
                .push(WindowAction::Maximize(on.unwrap_or(true)));
            Ok(())
        })?,
    )?;
    window.set("focus", push_action(|| WindowAction::Focus)?)?;
    let actions = requests.window_actions.clone();
    let vibrancy_transparent = requests.transparent.clone();
    window.set(
        "setVibrancy",
        lua.create_function(move |_, material: Option<String>| {
            if material.is_some() {
                vibrancy_transparent.set(true);
            }
            actions
                .borrow_mut()
                .push(WindowAction::SetVibrancy(material));
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) static LIBRARY_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[allow(unexpected_cfgs)]
fn clover_luau_dir() -> std::path::PathBuf {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if let Some(dir) = LIBRARY_DIR.get() {
        return dir.clone();
    }
    if let Ok(dir) = std::env::var("CLOVER_LUAU") {
        return dir.into();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(contents) = exe.parent().and_then(Path::parent) {
            let candidate = contents.join("Resources/clover/luau");
            if ["ui/app.luac", "ui/app.luau"]
                .iter()
                .any(|file| candidate.join(file).is_file())
            {
                return candidate;
            }
        }
        for ancestor in exe.ancestors().skip(1).take(4) {
            let candidate = ancestor.join("src/luau");
            if candidate.join("ui/app.luau").is_file() {
                return candidate;
            }
        }
    }
    #[cfg(not(clover_bundle))]
    {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/luau");
        if source.join("ui/app.luau").is_file() {
            return source;
        }
    }
    std::path::PathBuf::from("src/luau")
}

fn install_require(
    lua: &Lua,
    watch_paths: Option<Arc<Mutex<HashSet<PathBuf>>>>,
) -> mlua::Result<()> {
    let requirer = match watch_paths {
        Some(paths) => crate::require::Requirer::with_tracker(clover_luau_dir(), paths),
        None => crate::require::Requirer::new(clover_luau_dir()),
    };
    let require = lua.create_require_function(requirer)?;
    lua.globals().set("require", require)
}

fn register_hot_reload(
    lua: &Lua,
    clover: &Table,
    store: ReloadStore,
    save_hooks: Rc<RefCell<Vec<RegistryKey>>>,
    count: u32,
    enabled: bool,
) -> mlua::Result<()> {
    let table = lua.create_table()?;
    table.set("enabled", enabled)?;
    table.set("count", count)?;
    let write_store = store.clone();
    table.set(
        "save",
        lua.create_function(move |_, (key, value): (String, Option<String>)| {
            let mut map = write_store.borrow_mut();
            match value {
                Some(v) => {
                    map.insert(key, v);
                }
                None => {
                    map.remove(&key);
                }
            }
            Ok(())
        })?,
    )?;
    let read_store = store.clone();
    table.set(
        "restore",
        lua.create_function(move |_, key: String| Ok(read_store.borrow().get(&key).cloned()))?,
    )?;
    table.set(
        "clear",
        lua.create_function(move |_, ()| {
            store.borrow_mut().clear();
            Ok(())
        })?,
    )?;
    table.set(
        "onSave",
        lua.create_function(move |lua, callback: Function| {
            let key = lua.create_registry_value(callback)?;
            save_hooks.borrow_mut().push(key);
            Ok(())
        })?,
    )?;
    clover.set("hotReload", table)
}

fn register_system_table(lua: &Lua, clover: &Table) -> mlua::Result<Table> {
    let system_table = lua.create_table()?;
    system_table.set("Theme", "Light")?;
    system_table.set("ReducedMotion", false)?;
    system_table.set("HighContrast", false)?;
    system_table.set("ReducedTransparency", false)?;
    system_table.set("DifferentiateWithoutColor", false)?;
    system_table.set("InvertColors", false)?;
    if let Some([r, g, b]) = crate::chrome::accent_color() {
        let accent = lua.create_table()?;
        accent.set("R", r)?;
        accent.set("G", g)?;
        accent.set("B", b)?;
        system_table.set("AccentColor", accent)?;
    }
    system_table.set("Platform", std::env::consts::OS)?;
    system_table.set("Locale", crate::chrome::locale())?;
    system_table.set(
        "Languages",
        lua.create_sequence_from(crate::chrome::preferred_languages())?,
    )?;
    clover.set("system", system_table.clone())?;
    Ok(system_table)
}

pub fn exec(path: &Path) -> Result<(), String> {
    let source =
        std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let lua = Lua::new();
    #[cfg(not(target_os = "ios"))]
    lua.enable_jit(true);
    install_require(&lua, None).map_err(fail)?;
    let clover = lua.create_table().map_err(fail)?;
    register_system_table(&lua, &clover).map_err(fail)?;
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    register_images(
        &lua,
        &clover,
        Rc::new(RefCell::new(crate::images::Images::default())),
        base.clone(),
        None,
    )
    .map_err(fail)?;
    register_fonts(&lua, &clover, Rc::new(RefCell::new(Fonts::default())), base).map_err(fail)?;
    crate::layout::register(&lua, &clover).map_err(fail)?;
    crate::platform::register_time(&lua, &clover).map_err(fail)?;
    crate::platform::register_fs(&lua, &clover).map_err(fail)?;
    crate::a11y::register(
        &lua,
        &clover,
        Rc::new(RefCell::new(crate::a11y::Accessibility::default())),
    )
    .map_err(fail)?;
    register_requests(&lua, &clover, &Requests::default()).map_err(fail)?;
    lua.globals().set("Clover", clover).map_err(fail)?;
    lua.globals()
        .set(
            "warn",
            lua.create_function(|_, parts: mlua::Variadic<Value>| {
                let text: Vec<String> = parts
                    .iter()
                    .map(|part| match part {
                        Value::String(text) => text.to_string_lossy(),
                        other => format!("{other:?}"),
                    })
                    .collect();
                eprintln!("warning: {}", text.join(" "));
                Ok(())
            })
            .map_err(fail)?,
        )
        .map_err(fail)?;
    lua.load(&source)
        .set_name(format!("@{}", path.display()))
        .exec()
        .map_err(fail)
}

fn fail(err: mlua::Error) -> String {
    err.to_string()
}

fn variations_from(settings: &Table, weight_axis: bool) -> mlua::Result<Vec<([u8; 4], f32)>> {
    let mut variations = Vec::new();
    if weight_axis && let Some(weight) = settings.get::<Option<f32>>("Weight")? {
        variations.push((*b"wght", weight));
    }
    if let Some(table) = settings.get::<Option<Table>>("Variations")? {
        for pair in table.pairs::<String, f32>() {
            let (name, value) = pair?;
            if let Ok(tag) = <[u8; 4]>::try_from(name.as_bytes()) {
                variations.push((tag, value));
            }
        }
    }
    Ok(variations)
}

fn register_images(
    lua: &Lua,
    clover: &Table,
    images: Rc<RefCell<crate::images::Images>>,
    base: PathBuf,
    system: Option<crate::system::System>,
) -> mlua::Result<()> {
    let loader = images.clone();
    let load_base = base.clone();
    clover.set(
        "loadImage",
        lua.create_function(move |_, path: String| {
            loader
                .borrow_mut()
                .load(&load_base.join(path))
                .map_err(mlua::Error::runtime)
        })?,
    )?;
    let describer = images.clone();
    let describe_base = base.clone();
    clover.set(
        "describeImage",
        lua.create_function(move |lua, (path, side): (String, Option<u32>)| {
            let side = side.unwrap_or(96).clamp(8, 512);
            let Ok((width, height, pixels)) = crate::images::decode(&describe_base.join(path))
            else {
                return Ok(None);
            };
            let palette = lua.create_table()?;
            for colour in crate::images::extract_palette(&pixels, width, height, 6) {
                let item = lua.create_table()?;
                item.set("R", colour[0].round() as u32)?;
                item.set("G", colour[1].round() as u32)?;
                item.set("B", colour[2].round() as u32)?;
                item.set("Weight", colour[3])?;
                palette.push(item)?;
            }
            let Some(data) = crate::images::thumbnail(width, height, pixels, side) else {
                return Ok(None);
            };
            let id = describer.borrow_mut().add_raw(side, side, data);
            let thumb = lua.create_table()?;
            thumb.set("Id", id)?;
            thumb.set("Width", side)?;
            thumb.set("Height", side)?;
            let described = lua.create_table()?;
            described.set("Thumb", thumb)?;
            described.set("Palette", palette)?;
            Ok(Some(described))
        })?,
    )?;
    let meshes = images.clone();
    clover.set(
        "createMeshGradient",
        lua.create_function(
            move |_, (columns, rows, colours, fade_top): (usize, usize, Table, Option<f32>)| {
                let mut list = Vec::new();
                for pair in colours.sequence_values::<Table>() {
                    let colour = pair?;
                    list.push([
                        colour.get::<f32>("R")?,
                        colour.get::<f32>("G")?,
                        colour.get::<f32>("B")?,
                    ]);
                }
                meshes
                    .borrow_mut()
                    .create_mesh(columns, rows, &list, fade_top.unwrap_or(0.0))
                    .map_err(mlua::Error::runtime)
            },
        )?,
    )?;
    let covers = images.clone();
    clover.set(
        "createCover",
        lua.create_function(move |_, (id, side): (u32, u32)| {
            covers
                .borrow_mut()
                .create_cover(id, side)
                .map_err(mlua::Error::runtime)
        })?,
    )?;
    let veils = images.clone();
    clover.set(
        "createVeil",
        lua.create_function(
            move |_, (id, side, red, green, blue): (u32, u32, u8, u8, u8)| {
                veils
                    .borrow_mut()
                    .create_veil(id, side, [red, green, blue])
                    .map_err(mlua::Error::runtime)
            },
        )?,
    )?;
    let palettes = images.clone();
    clover.set(
        "imagePalette",
        lua.create_function(move |lua, id: u32| {
            let list = lua.create_table()?;
            if let Some(entries) = palettes.borrow().palette(id) {
                for entry in entries {
                    let colour = lua.create_table()?;
                    colour.set("R", entry[0].round() as u32)?;
                    colour.set("G", entry[1].round() as u32)?;
                    colour.set("B", entry[2].round() as u32)?;
                    colour.set("Weight", entry[3])?;
                    list.push(colour)?;
                }
            }
            Ok(list)
        })?,
    )?;
    let counted = images.clone();
    clover.set(
        "stats",
        lua.create_function(move |lua, ()| {
            let stats = counted.borrow().stats();
            let table = lua.create_table()?;
            table.set("LuaKB", lua.used_memory() / 1024)?;
            table.set("Images", stats.images)?;
            table.set("ImageCpuKB", stats.cpu_bytes / 1024)?;
            table.set("ImageGpuKB", stats.gpu_bytes / 1024)?;
            Ok(table)
        })?,
    )?;
    let async_images = images.clone();
    let async_base = base.clone();
    let async_system = system.clone();
    clover.set(
        "loadImageAsync",
        lua.create_function(move |_, path: String| {
            let full = async_base.join(path);
            let (id, existing, should_spawn) = async_images.borrow_mut().reserve(full.clone());
            if let Some((w, h)) = existing {
                return Ok((id, Some(w), Some(h), None::<String>));
            }
            if let Some(sys) = &async_system {
                if should_spawn {
                    let proxy = sys.proxy();
                    let queue = sys.pending_images_handle();
                    std::thread::spawn(move || {
                        let result = crate::images::decode_for_upload(&full);
                        if let Ok(mut list) = queue.lock() {
                            list.push((id, result));
                        }
                        let _ = proxy.send_event(crate::system::UserEvent::Poll);
                    });
                }
                Ok((id, None, None, None))
            } else {
                match crate::images::decode_for_upload(&full) {
                    Ok(decoded) => {
                        let (w, h) = (decoded.width, decoded.height);
                        async_images.borrow_mut().finish_async(id, decoded);
                        Ok((id, Some(w), Some(h), None))
                    }
                    Err(err) => {
                        async_images.borrow_mut().fail_async(id);
                        Ok((id, None, None, Some(err)))
                    }
                }
            }
        })?,
    )?;
    let budget_images = images.clone();
    clover.set(
        "setImageBudget",
        lua.create_function(move |_, megabytes: f64| {
            let bytes = (megabytes.max(1.0) * 1024.0 * 1024.0) as usize;
            budget_images.borrow_mut().set_budget(bytes);
            Ok(())
        })?,
    )?;
    let anim_images = images.clone();
    clover.set(
        "advanceImages",
        lua.create_function(move |_, dt: f32| Ok(anim_images.borrow_mut().advance_all(dt)))?,
    )?;
    let info_images = images.clone();
    clover.set(
        "imageInfo",
        lua.create_function(move |lua, id: u32| {
            let Some((w, h, frames, animated)) = info_images.borrow().info(id) else {
                return Ok(mlua::Value::Nil);
            };
            let t = lua.create_table()?;
            t.set("Width", w)?;
            t.set("Height", h)?;
            t.set("Frames", frames)?;
            t.set("Animated", animated)?;
            Ok(mlua::Value::Table(t))
        })?,
    )?;
    clover.set(
        "unloadImage",
        lua.create_function(move |_, id: u32| {
            images.borrow_mut().unload(id);
            Ok(())
        })?,
    )
}

fn register_fonts(
    lua: &Lua,
    clover: &Table,
    fonts: Rc<RefCell<Fonts>>,
    base: PathBuf,
) -> mlua::Result<()> {
    let loader = fonts.clone();
    let icon_base = base.clone();
    clover.set(
        "loadFont",
        lua.create_function(move |lua, (source, options): (Value, Option<Table>)| {
            let (path, family, settings) = match source {
                Value::String(text) => (Some(text.to_str()?.to_string()), None, options),
                Value::Table(table) => (
                    table.get::<Option<String>>("Path")?,
                    table.get::<Option<String>>("Family")?,
                    Some(table),
                ),
                _ => {
                    return Err(mlua::Error::runtime(
                        "loadFont needs a path, or a table with Path or Family",
                    ));
                }
            };
            let settings = match settings {
                Some(settings) => settings,
                None => lua.create_table()?,
            };
            let index = settings.get::<Option<u32>>("Index")?.unwrap_or(0);
            let mut loaded = loader.borrow_mut();
            if let Some(family) = family {
                let weight = settings.get::<Option<u16>>("Weight")?.unwrap_or(400);
                let italic = settings.get::<Option<bool>>("Italic")?.unwrap_or(false);
                let variations = variations_from(&settings, false)?;
                loaded
                    .load_family(&family, weight, italic, variations)
                    .map_err(mlua::Error::runtime)
            } else if let Some(path) = path {
                let variations = variations_from(&settings, true)?;
                loaded
                    .load_file(&base.join(path), index, variations)
                    .map_err(mlua::Error::runtime)
            } else {
                Err(mlua::Error::runtime("loadFont needs a Path or a Family"))
            }
        })?,
    )?;

    let icon_loader = fonts.clone();
    clover.set(
        "loadGlyph",
        lua.create_function(move |_, path: String| {
            icon_loader
                .borrow_mut()
                .load_icon(&icon_base.join(path))
                .map_err(mlua::Error::runtime)
        })?,
    )?;

    let svg_loader = fonts.clone();
    clover.set(
        "loadGlyphSvg",
        lua.create_function(move |_, (key, svg): (String, String)| {
            svg_loader
                .borrow_mut()
                .load_icon_text(format!("svg:{key}"), &svg)
                .map_err(mlua::Error::runtime)
        })?,
    )?;

    clover.set(
        "shape",
        lua.create_function(
            move |lua, (font, size, text, options): (u32, f32, String, Option<Table>)| {
                let mut settings = ShapeOptions::default();
                if let Some(options) = options {
                    if let Some(direction) = options.get::<Option<String>>("Direction")? {
                        settings.direction = match direction.as_str() {
                            "LeftToRight" => Paragraph::LeftToRight,
                            "RightToLeft" => Paragraph::RightToLeft,
                            _ => Paragraph::Auto,
                        };
                    }
                    if let Some(chain) = options.get::<Option<Table>>("Fallback")? {
                        for id in chain.sequence_values::<u32>() {
                            settings.fallbacks.push(id?);
                        }
                    }
                    if let Some(language) = options.get::<Option<String>>("Language")? {
                        let trimmed = language.trim();
                        if !trimmed.is_empty() {
                            settings.language = trimmed.parse::<rustybuzz::Language>().ok();
                        }
                    }
                    if let Some(features) = options.get::<Option<Table>>("Features")? {
                        for pair in features.pairs::<String, Value>() {
                            let (name, value) = pair?;
                            let amount = match value {
                                Value::Boolean(flag) => u32::from(flag),
                                Value::Integer(number) => number as u32,
                                Value::Number(number) => number as u32,
                                _ => continue,
                            };
                            if let Some(feature) = fonts::feature(&name, amount) {
                                settings.features.push(feature);
                            }
                        }
                    }
                }
                let shaped = fonts
                    .borrow()
                    .shape(font, size, &text, &settings)
                    .map_err(mlua::Error::runtime)?;

                let result = lua.create_table()?;
                result.set("Glyphs", lua.create_buffer(shaped.glyph_bytes())?)?;
                result.set("Count", shaped.glyphs.len())?;
                result.set("BaseLevel", shaped.base_level)?;
                result.set("Breaks", lua.create_sequence_from(shaped.breaks)?)?;
                result.set("Hard", lua.create_sequence_from(shaped.hard)?)?;
                result.set("Ascent", shaped.ascent)?;
                result.set("Descent", shaped.descent)?;
                result.set("LineGap", shaped.line_gap)?;
                result.set("Width", shaped.width)?;
                Ok(result)
            },
        )?,
    )
}

pub struct Context<'a> {
    pub lua: &'a Lua,
    pub clover: &'a Table,
    pub proxy: winit::event_loop::EventLoopProxy<crate::system::UserEvent>,
    pub base: PathBuf,
    pub images: Rc<RefCell<crate::images::Images>>,
}

pub trait Extension {
    fn register(&self, context: &Context) -> mlua::Result<()>;

    fn window_created(&self, _window: &winit::window::Window) {}
}

impl Script {
    pub fn load(
        path: &Path,
        fonts: Rc<RefCell<Fonts>>,
        images: Rc<RefCell<crate::images::Images>>,
        system: Option<crate::system::System>,
        extensions: &[Box<dyn Extension>],
    ) -> Result<Self, String> {
        Self::load_with(
            path,
            fonts,
            images,
            system,
            extensions,
            LoadOptions::default(),
        )
    }

    pub fn load_with(
        path: &Path,
        fonts: Rc<RefCell<Fonts>>,
        images: Rc<RefCell<crate::images::Images>>,
        system: Option<crate::system::System>,
        extensions: &[Box<dyn Extension>],
        options: LoadOptions,
    ) -> Result<Self, String> {
        let source =
            std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        if let Some(watch_paths) = &options.watch_paths
            && let Ok(mut set) = watch_paths.lock()
        {
            set.insert(std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
        }
        let lua = Lua::new();
        #[cfg(not(target_os = "ios"))]
        lua.enable_jit(true);
        install_require(&lua, options.watch_paths).map_err(fail)?;
        let window = lua.create_table().map_err(fail)?;
        let clover = lua.create_table().map_err(fail)?;
        clover.set("window", window.clone()).map_err(fail)?;
        let save_hooks = Rc::new(RefCell::new(Vec::new()));
        let reload_store = options
            .reload_store
            .unwrap_or_else(|| Rc::new(RefCell::new(HashMap::new())));
        register_hot_reload(
            &lua,
            &clover,
            reload_store,
            save_hooks.clone(),
            options.reload_count,
            options.watch_enabled,
        )
        .map_err(fail)?;
        let system_table = register_system_table(&lua, &clover).map_err(fail)?;
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        register_images(&lua, &clover, images.clone(), base.clone(), system.clone())
            .map_err(fail)?;
        register_fonts(&lua, &clover, fonts, base).map_err(fail)?;
        crate::layout::register(&lua, &clover).map_err(fail)?;
        crate::platform::register_time(&lua, &clover).map_err(fail)?;
        crate::platform::register_fs(&lua, &clover).map_err(fail)?;
        let a11y = Rc::new(RefCell::new(crate::a11y::Accessibility::default()));
        crate::a11y::register(&lua, &clover, a11y.clone()).map_err(fail)?;
        let requests = Requests::default();
        register_requests(&lua, &clover, &requests).map_err(fail)?;
        if let Some(system) = &system {
            crate::system::register(&lua, &clover, system).map_err(fail)?;
            crate::platform::register(&lua, &clover).map_err(fail)?;
            let context = Context {
                lua: &lua,
                clover: &clover,
                proxy: system.proxy(),
                base: path.parent().map(Path::to_path_buf).unwrap_or_default(),
                images: images.clone(),
            };
            for extension in extensions {
                extension.register(&context).map_err(fail)?;
            }
            register_chrome(&lua, &window, &requests).map_err(fail)?;
            let badge_actions = requests.window_actions.clone();
            system_table
                .set(
                    "setBadge",
                    lua.create_function(move |_, label: Option<String>| {
                        badge_actions
                            .borrow_mut()
                            .push(WindowAction::SetBadge(label));
                        Ok(())
                    })
                    .map_err(fail)?,
                )
                .map_err(fail)?;
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            crate::menus::register_set(
                &lua,
                &clover,
                requests.menus.clone(),
                requests.popup_menu.clone(),
            )
            .map_err(fail)?;
        }
        lua.globals().set("Clover", clover).map_err(fail)?;
        lua.globals()
            .set(
                "warn",
                lua.create_function(|_, parts: mlua::Variadic<Value>| {
                    let text: Vec<String> = parts
                        .iter()
                        .map(|part| match part {
                            Value::String(text) => text.to_string_lossy(),
                            other => format!("{other:?}"),
                        })
                        .collect();
                    eprintln!("warning: {}", text.join(" "));
                    Ok(())
                })
                .map_err(fail)?,
            )
            .map_err(fail)?;
        lua.sandbox(true).map_err(fail)?;
        let module: Table = lua
            .load(&source)
            .set_name(format!("@{}", path.display()))
            .eval()
            .map_err(fail)?;
        let frame: Function = module.get("frame").map_err(|_| {
            format!(
                "{} must return a table with a frame function",
                path.display()
            )
        })?;
        let report = module.get::<Option<Function>>("report").map_err(fail)?;
        let reset = module.get::<Option<Function>>("reset").map_err(fail)?;
        let destroy = module.get::<Option<Function>>("destroy").map_err(fail)?;
        let on_demand = module
            .get::<Option<bool>>("OnDemand")
            .map_err(fail)?
            .unwrap_or(false);
        Ok(Self {
            lua,
            window,
            system: system_table,
            frame,
            report,
            reset,
            destroy,
            save_hooks,
            a11y,
            requests,
            on_demand,
        })
    }

    pub fn prepare_reload(&self) {
        let hooks = self.save_hooks.borrow();
        for key in hooks.iter() {
            if let Ok(func) = self.lua.registry_value::<Function>(key)
                && let Err(err) = func.call::<()>(())
            {
                eprintln!("warning: hot reload onSave hook failed: {err}");
            }
        }
    }

    pub fn destroy(&self) {
        if let Some(destroy) = &self.destroy {
            let _ = destroy.call::<()>(());
        }
    }

    pub fn sync_a11y(&self, window: &winit::window::Window) {
        self.a11y.borrow_mut().sync_window(window);
    }

    pub fn reset_report(&self) -> Result<(), String> {
        match &self.reset {
            Some(reset) => reset.call::<()>(()).map_err(fail),
            None => Ok(()),
        }
    }

    pub fn report(&self) -> Result<Option<String>, String> {
        match &self.report {
            Some(report) => report.call::<String>(()).map(Some).map_err(fail),
            None => Ok(None),
        }
    }

    pub fn frame(
        &self,
        dt: f64,
        window: &Window,
        input: &[InputEvent],
    ) -> Result<Option<DrawList>, String> {
        self.window.set("Width", window.width).map_err(fail)?;
        self.window.set("Height", window.height).map_err(fail)?;
        self.window.set("Scale", window.scale).map_err(fail)?;
        self.system
            .set("Theme", if window.dark { "Dark" } else { "Light" })
            .map_err(fail)?;
        self.system
            .set(
                "ReducedMotion",
                window.reduced_motion || window.a11y.reduced_motion,
            )
            .map_err(fail)?;
        self.system
            .set("HighContrast", window.a11y.high_contrast)
            .map_err(fail)?;
        self.system
            .set("ReducedTransparency", window.a11y.reduced_transparency)
            .map_err(fail)?;
        self.system
            .set(
                "DifferentiateWithoutColor",
                window.a11y.differentiate_without_color,
            )
            .map_err(fail)?;
        self.system
            .set("InvertColors", window.a11y.invert_colors)
            .map_err(fail)?;
        if let Some([r, g, b]) = window.accent {
            let accent = self.lua.create_table().map_err(fail)?;
            accent.set("R", r).map_err(fail)?;
            accent.set("G", g).map_err(fail)?;
            accent.set("B", b).map_err(fail)?;
            self.system.set("AccentColor", accent).map_err(fail)?;
        }
        if let Ok(insets) = self.window.get::<Table>("Insets") {
            insets.set("Top", window.insets.top).map_err(fail)?;
            insets.set("Left", window.insets.left).map_err(fail)?;
            insets
                .set("ButtonCenter", window.insets.button_center)
                .map_err(fail)?;
            insets
                .set("ButtonBottom", window.insets.button_bottom)
                .map_err(fail)?;
            insets.set("Radius", window.insets.radius).map_err(fail)?;
            insets.set("Bottom", window.insets.bottom).map_err(fail)?;
        }
        let events = self.lua.create_table().map_err(fail)?;
        for (index, event) in input.iter().enumerate() {
            events
                .set(index + 1, event.to_lua(&self.lua).map_err(fail)?)
                .map_err(fail)?;
        }
        let value: Value = self.frame.call((dt, events)).map_err(fail)?;
        match value {
            Value::Nil => Ok(None),
            Value::Buffer(buffer) => drawlist::parse(&buffer.to_vec()).map(Some),
            Value::Table(colour) => {
                let channel = |index: i64, fallback: f64| -> f64 {
                    colour
                        .get::<Option<f64>>(index)
                        .ok()
                        .flatten()
                        .unwrap_or(fallback)
                };
                Ok(Some(DrawList::cleared([
                    channel(1, 0.0),
                    channel(2, 0.0),
                    channel(3, 0.0),
                    channel(4, 1.0),
                ])))
            }
            other => Err(format!(
                "frame must return a draw-list buffer, a colour table or nil, not {}",
                other.type_name()
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_reload_store_and_on_save_persist_across_loads() {
        let dir = std::env::temp_dir().join("clover-hot-reload-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("main.luau");
        std::fs::write(
            &file,
            r#"
            Clover.hotReload.onSave(function()
                Clover.hotReload.save("key", "saved-value")
            end)
            return {
                frame = function()
                    local restored = Clover.hotReload.restore("key")
                    if restored == "saved-value" then
                        return { 0, 1, 0, 1 }
                    end
                    return { 1, 0, 0, 1 }
                end,
            }
            "#,
        )
        .unwrap();

        let fonts = Rc::new(RefCell::new(Fonts::default()));
        let images = Rc::new(RefCell::new(crate::images::Images::default()));
        let store: ReloadStore = Rc::new(RefCell::new(HashMap::new()));
        let s1 = Script::load_with(
            &file,
            fonts.clone(),
            images.clone(),
            None,
            &[],
            LoadOptions {
                reload_store: Some(store.clone()),
                reload_count: 0,
                watch_enabled: true,
                ..Default::default()
            },
        )
        .unwrap();
        s1.prepare_reload();

        let s2 = Script::load_with(
            &file,
            fonts,
            images,
            None,
            &[],
            LoadOptions {
                reload_store: Some(store),
                reload_count: 1,
                watch_enabled: true,
                ..Default::default()
            },
        )
        .unwrap();
        let win = Window {
            width: 100,
            height: 100,
            scale: 1.0,
            insets: Default::default(),
            dark: false,
            reduced_motion: false,
            a11y: Default::default(),
            accent: None,
        };
        let list = s2.frame(0.016, &win, &[]).unwrap().unwrap();
        assert_eq!(list.clear, [0.0, 1.0, 0.0, 1.0]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
