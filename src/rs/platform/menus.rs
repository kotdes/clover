#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::str::FromStr;

use mlua::{Lua, Table};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use muda::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, MenuItemKind, PredefinedMenuItem,
    Submenu, accelerator::Accelerator,
};
use winit::event_loop::EventLoopProxy;

use crate::system::UserEvent;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::system::HostEvent;

#[derive(Clone, Debug)]
pub enum Entry {
    Item {
        id: String,
        title: String,
        shortcut: Option<String>,
        checked: Option<bool>,
        enabled: bool,
    },
    Submenu {
        title: String,
        role: Option<String>,
        items: Vec<Entry>,
    },
    Separator,
    Role {
        role: String,
        title: Option<String>,
    },
}

pub type PopupMenuSlot =
    std::rc::Rc<std::cell::RefCell<Option<(Vec<Entry>, Option<(f64, f64)>)>>>;

const MAX_MENU_DEPTH: usize = 16;

pub fn parse(list: &Table) -> mlua::Result<Vec<Entry>> {
    parse_depth(list, 0)
}

fn parse_depth(list: &Table, depth: usize) -> mlua::Result<Vec<Entry>> {
    if depth >= MAX_MENU_DEPTH {
        return Err(mlua::Error::runtime("menu nesting is too deep"));
    }
    let mut out = Vec::new();
    for entry in list.sequence_values::<Table>() {
        let entry = entry?;
        if entry.get::<Option<bool>>("Separator")?.unwrap_or(false) {
            out.push(Entry::Separator);
        } else if let Some(items) = entry.get::<Option<Table>>("Items")? {
            out.push(Entry::Submenu {
                title: entry.get::<Option<String>>("Title")?.unwrap_or_default(),
                role: entry.get::<Option<String>>("Role")?,
                items: parse_depth(&items, depth + 1)?,
            });
        } else if let Some(role) = entry.get::<Option<String>>("Role")? {
            out.push(Entry::Role {
                role,
                title: entry.get::<Option<String>>("Title")?,
            });
        } else {
            out.push(Entry::Item {
                id: entry.get::<String>("Id")?,
                title: entry.get::<String>("Title")?,
                shortcut: entry.get::<Option<String>>("Shortcut")?,
                checked: entry.get::<Option<bool>>("Checked")?,
                enabled: entry.get::<Option<bool>>("Enabled")?.unwrap_or(true),
            });
        }
    }
    Ok(out)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn accelerator(shortcut: &Option<String>) -> Result<Option<Accelerator>, String> {
    match shortcut {
        None => Ok(None),
        Some(text) => Accelerator::from_str(text)
            .map(Some)
            .map_err(|err| format!("the shortcut \"{text}\" is not valid: {err}")),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn predefined(role: &str, title: Option<&str>) -> Result<PredefinedMenuItem, String> {
    Ok(match role {
        "About" => PredefinedMenuItem::about(title, None),
        "Services" => PredefinedMenuItem::services(title),
        "Hide" => PredefinedMenuItem::hide(title),
        "HideOthers" => PredefinedMenuItem::hide_others(title),
        "ShowAll" => PredefinedMenuItem::show_all(title),
        "Quit" => PredefinedMenuItem::quit(title),
        "Minimize" => PredefinedMenuItem::minimize(title),
        "Zoom" => PredefinedMenuItem::zoom(title),
        "Fullscreen" => PredefinedMenuItem::fullscreen(title),
        "CloseWindow" => PredefinedMenuItem::close_window(title),
        "BringAllToFront" => PredefinedMenuItem::bring_all_to_front(title),
        "EmojiAndSymbols" => PredefinedMenuItem::emoji_and_symbols(title),
        other => return Err(format!("there is no menu role named \"{other}\"")),
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn as_item(kind: &MenuItemKind) -> &dyn IsMenuItem {
    match kind {
        MenuItemKind::MenuItem(item) => item,
        MenuItemKind::Submenu(item) => item,
        MenuItemKind::Predefined(item) => item,
        MenuItemKind::Check(item) => item,
        MenuItemKind::Icon(item) => item,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_items(entries: &[Entry]) -> Result<Vec<MenuItemKind>, String> {
    let mut out = Vec::new();
    for entry in entries {
        out.push(match entry {
            Entry::Separator => MenuItemKind::Predefined(PredefinedMenuItem::separator()),
            Entry::Role { role, title } => {
                MenuItemKind::Predefined(predefined(role, title.as_deref())?)
            }
            Entry::Item {
                id,
                title,
                shortcut,
                checked,
                enabled,
            } => {
                let accelerator = accelerator(shortcut)?;
                match checked {
                    Some(checked) => MenuItemKind::Check(CheckMenuItem::with_id(
                        id.as_str(),
                        title,
                        *enabled,
                        *checked,
                        accelerator,
                    )),
                    None => MenuItemKind::MenuItem(MenuItem::with_id(
                        id.as_str(),
                        title,
                        *enabled,
                        accelerator,
                    )),
                }
            }
            Entry::Submenu { title, items, role } => {
                let submenu = Submenu::new(title, true);
                for item in build_items(items)? {
                    submenu
                        .append(as_item(&item))
                        .map_err(|err| err.to_string())?;
                }
                #[cfg(target_os = "macos")]
                match role.as_deref() {
                    Some("Window") => submenu.set_as_windows_menu_for_nsapp(),
                    Some("Help") => submenu.set_as_help_menu_for_nsapp(),
                    _ => {}
                }
                #[cfg(not(target_os = "macos"))]
                let _ = role;
                MenuItemKind::Submenu(submenu)
            }
        });
    }
    Ok(out)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct Menus {
    current: Option<Menu>,
    context_menu: Option<Menu>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Menus {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let _ = proxy.send_event(UserEvent::Host(HostEvent {
                name: "MenuAction".into(),
                text: Some(event.id.0),
                ..HostEvent::default()
            }));
        }));
        Self {
            current: None,
            context_menu: None,
        }
    }

    pub fn apply(&mut self, entries: &[Entry]) -> Result<(), String> {
        let menu = Menu::new();
        for item in build_items(entries)? {
            menu.append(as_item(&item)).map_err(|err| err.to_string())?;
        }
        #[cfg(target_os = "macos")]
        menu.init_for_nsapp();
        self.current = Some(menu);
        Ok(())
    }

    pub fn popup(
        &mut self,
        entries: &[Entry],
        window: &winit::window::Window,
        position: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let menu = Menu::new();
        for item in build_items(entries)? {
            menu.append(as_item(&item)).map_err(|err| err.to_string())?;
        }
        #[cfg(target_os = "macos")]
        {
            use muda::ContextMenu;
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

            let Ok(handle) = window.window_handle() else {
                return Err("cannot get window handle for context menu".to_string());
            };
            let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
                return Err("context menu requires an AppKit window".to_string());
            };
            let pos = position
                .map(|(x, y)| muda::dpi::Position::Logical(muda::dpi::LogicalPosition::new(x, y)));
            unsafe {
                menu.show_context_menu_for_nsview(handle.ns_view.as_ptr(), pos);
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (window, position);
        self.context_menu = Some(menu);
        Ok(())
    }
}

pub fn register_set(
    lua: &Lua,
    clover: &Table,
    pending: std::rc::Rc<std::cell::RefCell<Option<Vec<Entry>>>>,
    pending_popup: std::rc::Rc<std::cell::RefCell<Option<(Vec<Entry>, Option<(f64, f64)>)>>>,
) -> mlua::Result<()> {
    let menus = lua.create_table()?;
    menus.set(
        "set",
        lua.create_function(move |_, list: Table| {
            *pending.borrow_mut() = Some(parse(&list)?);
            Ok(())
        })?,
    )?;
    menus.set(
        "popup",
        lua.create_function(move |_, (list, x, y): (Table, Option<f64>, Option<f64>)| {
            let pos = match (x, y) {
                (Some(px), Some(py)) => Some((px, py)),
                _ => None,
            };
            *pending_popup.borrow_mut() = Some((parse(&list)?, pos));
            Ok(())
        })?,
    )?;
    clover.set("menus", menus)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub struct Menus;

#[cfg(any(target_os = "android", target_os = "ios"))]
impl Menus {
    pub fn new(_proxy: EventLoopProxy<UserEvent>) -> Self {
        Self
    }

    pub fn apply(&mut self, _entries: &[Entry]) -> Result<(), String> {
        Ok(())
    }

    pub fn popup(
        &mut self,
        _entries: &[Entry],
        _window: &winit::window::Window,
        _position: Option<(f64, f64)>,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;

    #[test]
    fn settings_shortcut_parses() {
        assert!(accelerator(&Some("CmdOrCtrl+Comma".into())).is_ok());
    }
}
