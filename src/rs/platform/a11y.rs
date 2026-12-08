use std::{cell::RefCell, rc::Rc};

use mlua::{Lua, Table};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: u64,
    pub role: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub value: Option<String>,
    pub bounds: [f64; 4],
    pub focused: bool,
    pub focusable: bool,
    pub disabled: bool,
    pub checked: Option<String>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub heading_level: Option<u32>,
    pub live: Option<String>,
    pub parent: Option<u64>,
    pub children: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub root: Option<u64>,
    pub focused: Option<u64>,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Announcement {
    pub message: String,
    pub assertive: bool,
}

#[derive(Default)]
pub struct Accessibility {
    tree: Tree,
    pending_announcements: Vec<Announcement>,
    history: Vec<Announcement>,
    dirty: bool,
    last_focused: Option<u64>,
}

impl Accessibility {
    pub fn update(&mut self, tree: Tree) {
        self.tree = tree;
        self.dirty = true;
    }

    pub fn announce(&mut self, message: String, assertive: bool) {
        if message.is_empty() {
            return;
        }
        let item = Announcement { message, assertive };
        self.pending_announcements.push(item.clone());
        self.history.push(item);
        if self.history.len() > 32 {
            self.history.remove(0);
        }
    }

    #[cfg(test)]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    #[cfg(test)]
    pub fn announcements(&self) -> &[Announcement] {
        &self.history
    }

    pub fn sync_window(&mut self, window: &winit::window::Window) {
        #[cfg(target_os = "macos")]
        {
            self.sync_macos(window);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
            self.dirty = false;
            self.pending_announcements.clear();
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_macos(&mut self, window: &winit::window::Window) {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::{
            NSAccessibility, NSAccessibilityAnnouncementKey,
            NSAccessibilityAnnouncementRequestedNotification, NSAccessibilityElement,
            NSAccessibilityFocusedUIElementChangedNotification, NSAccessibilityPostNotification,
            NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey,
            NSAccessibilityRole, NSView,
        };
        use objc2_foundation::{
            MainThreadMarker, NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString,
        };
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

        if MainThreadMarker::new().is_none() {
            return;
        }
        if !self.dirty && self.pending_announcements.is_empty() {
            return;
        }
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        let Some(ns_window) = view.window() else {
            return;
        };
        let content_height = view.frame().size.height;

        if self.dirty {
            let mut elements: Vec<Retained<NSAccessibilityElement>> =
                Vec::with_capacity(self.tree.nodes.len());
            let mut focused_element: Option<Retained<NSAccessibilityElement>> = None;

            for node in &self.tree.nodes {
                if !node.bounds.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let cocoa = logical_to_cocoa_rect(node.bounds, content_height);
                let view_rect = NSRect::new(
                    NSPoint::new(cocoa[0], cocoa[1]),
                    NSSize::new(cocoa[2].max(0.0), cocoa[3].max(0.0)),
                );
                let win_rect = view.convertRect_toView(view_rect, None);
                let screen_rect = ns_window.convertRectToScreen(win_rect);

                let role_str = NSString::from_str(macos_role_name(&node.role));
                let role: &NSAccessibilityRole = &role_str;
                let label_str = NSString::from_str(node.label.as_deref().unwrap_or(""));
                let parent_obj: &AnyObject = view.as_ref();

                let element_obj = unsafe {
                    NSAccessibilityElement::accessibilityElementWithRole_frame_label_parent(
                        role,
                        screen_rect,
                        Some(&label_str),
                        Some(parent_obj),
                    )
                };
                let Ok(element) = element_obj.downcast::<NSAccessibilityElement>() else {
                    continue;
                };
                element.setAccessibilityElement(true);
                element.setAccessibilityEnabled(!node.disabled);
                if let Some(desc) = &node.description {
                    let help = NSString::from_str(desc);
                    element.setAccessibilityHelp(Some(&help));
                }
                if let Some(val) = &node.value {
                    let val_str = NSString::from_str(val);
                    unsafe {
                        element.setAccessibilityValue(Some(val_str.as_ref()));
                    }
                } else if let Some(checked) = &node.checked {
                    let num = NSNumber::new_isize(match checked.as_str() {
                        "true" => 1,
                        "mixed" => 2,
                        _ => 0,
                    });
                    unsafe {
                        element.setAccessibilityValue(Some(num.as_ref()));
                    }
                }
                if let Some(selected) = node.selected {
                    element.setAccessibilitySelected(selected);
                }
                if let Some(expanded) = node.expanded {
                    element.setAccessibilityExpanded(expanded);
                }
                if node.focused {
                    element.setAccessibilityFocused(true);
                    focused_element = Some(element.clone());
                }
                elements.push(element);
            }

            let refs: Vec<&AnyObject> = elements.iter().map(|el| el.as_ref()).collect();
            let array = NSArray::from_slice(&refs);
            unsafe {
                view.setAccessibilityChildren(Some(&array));
            }
            if self.tree.focused != self.last_focused {
                let target: &AnyObject = match &focused_element {
                    Some(el) => el.as_ref(),
                    None => view.as_ref(),
                };
                unsafe {
                    NSAccessibilityPostNotification(
                        target,
                        NSAccessibilityFocusedUIElementChangedNotification,
                    );
                }
                self.last_focused = self.tree.focused;
            }
            self.dirty = false;
        }

        for announcement in self.pending_announcements.drain(..) {
            let msg = NSString::from_str(&announcement.message);
            let priority: isize = if announcement.assertive { 90 } else { 50 };
            let priority_num = NSNumber::new_isize(priority);
            let keys: [&NSString; 2] =
                unsafe { [NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey] };
            let objs: [&AnyObject; 2] = [msg.as_ref(), priority_num.as_ref()];
            let info = NSDictionary::from_slices(&keys, &objs);
            let target: &AnyObject = ns_window.as_ref();
            unsafe {
                NSAccessibilityPostNotificationWithUserInfo(
                    target,
                    NSAccessibilityAnnouncementRequestedNotification,
                    Some(&info),
                );
            }
        }
    }
}

pub fn logical_to_cocoa_rect(bounds: [f64; 4], content_height: f64) -> [f64; 4] {
    [
        bounds[0],
        content_height - bounds[1] - bounds[3],
        bounds[2],
        bounds[3],
    ]
}

pub fn macos_role_name(role: &str) -> &'static str {
    match role {
        "Button" => "AXButton",
        "Text" | "Heading" => "AXStaticText",
        "TextInput" => "AXTextField",
        "CheckBox" | "Switch" => "AXCheckBox",
        "RadioButton" | "Tab" => "AXRadioButton",
        "Slider" => "AXSlider",
        "Image" => "AXImage",
        "Link" => "AXLink",
        "List" => "AXList",
        "ProgressBar" => "AXProgressIndicator",
        "TabList" => "AXTabGroup",
        "ScrollArea" => "AXScrollArea",
        "Menu" => "AXMenu",
        "MenuItem" => "AXMenuItem",
        _ => "AXGroup",
    }
}

fn parse_tree(table: &Table) -> mlua::Result<Tree> {
    let root = table.get::<Option<u64>>("Root")?;
    let focused = table.get::<Option<u64>>("Focused")?;
    let mut nodes = Vec::new();
    if let Some(list) = table.get::<Option<Table>>("Nodes")? {
        for entry in list.sequence_values::<Table>() {
            let entry = entry?;
            let bounds_tbl = entry.get::<Option<Table>>("Bounds")?;
            let bounds = if let Some(b) = bounds_tbl {
                [
                    b.get::<Option<f64>>("X")?.unwrap_or(0.0),
                    b.get::<Option<f64>>("Y")?.unwrap_or(0.0),
                    b.get::<Option<f64>>("Width")?.unwrap_or(0.0),
                    b.get::<Option<f64>>("Height")?.unwrap_or(0.0),
                ]
            } else {
                [0.0; 4]
            };
            let checked = match entry.get::<mlua::Value>("Checked")? {
                mlua::Value::Boolean(b) => Some(if b { "true" } else { "false" }.to_string()),
                mlua::Value::String(s) => Some(s.to_str()?.to_string()),
                _ => None,
            };
            let mut children = Vec::new();
            if let Some(c) = entry.get::<Option<Table>>("Children")? {
                for id in c.sequence_values::<u64>() {
                    children.push(id?);
                }
            }
            nodes.push(Node {
                id: entry.get::<u64>("Id")?,
                role: entry
                    .get::<Option<String>>("Role")?
                    .unwrap_or_else(|| "Group".to_string()),
                label: entry.get::<Option<String>>("Label")?,
                description: entry.get::<Option<String>>("Description")?,
                value: entry.get::<Option<String>>("Value")?,
                bounds,
                focused: entry.get::<Option<bool>>("Focused")?.unwrap_or(false),
                focusable: entry.get::<Option<bool>>("Focusable")?.unwrap_or(false),
                disabled: entry.get::<Option<bool>>("Disabled")?.unwrap_or(false),
                checked,
                selected: entry.get::<Option<bool>>("Selected")?,
                expanded: entry.get::<Option<bool>>("Expanded")?,
                heading_level: entry.get::<Option<u32>>("HeadingLevel")?,
                live: entry.get::<Option<String>>("Live")?,
                parent: entry.get::<Option<u64>>("Parent")?,
                children,
            });
        }
    }
    Ok(Tree {
        root,
        focused,
        nodes,
    })
}

pub fn register(lua: &Lua, clover: &Table, state: Rc<RefCell<Accessibility>>) -> mlua::Result<()> {
    let a11y = lua.create_table()?;

    let updater = state.clone();
    a11y.set(
        "update",
        lua.create_function(move |_, table: Table| {
            let tree = parse_tree(&table)?;
            updater.borrow_mut().update(tree);
            Ok(())
        })?,
    )?;

    let announcer = state.clone();
    a11y.set(
        "announce",
        lua.create_function(move |_, (message, assertive): (String, Option<bool>)| {
            announcer
                .borrow_mut()
                .announce(message, assertive.unwrap_or(false));
            Ok(())
        })?,
    )?;

    a11y.set(
        "snapshot",
        lua.create_function(move |lua, ()| {
            let borrowed = state.borrow();
            let out = lua.create_table()?;
            out.set("NodeCount", borrowed.tree.nodes.len())?;
            out.set("Focused", borrowed.tree.focused)?;

            let nodes = lua.create_table()?;
            for (i, node) in borrowed.tree.nodes.iter().enumerate() {
                let n = lua.create_table()?;
                n.set("Id", node.id)?;
                n.set("Role", node.role.as_str())?;
                n.set("Label", node.label.as_deref())?;
                n.set("Value", node.value.as_deref())?;
                n.set("Focused", node.focused)?;
                n.set("Disabled", node.disabled)?;
                nodes.set(i + 1, n)?;
            }
            out.set("Nodes", nodes)?;

            let announcements = lua.create_table()?;
            for (i, item) in borrowed.history.iter().enumerate() {
                let a = lua.create_table()?;
                a.set("Message", item.message.as_str())?;
                a.set("Assertive", item.assertive)?;
                announcements.set(i + 1, a)?;
            }
            out.set("Announcements", announcements)?;
            Ok(out)
        })?,
    )?;

    clover.set("a11y", a11y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_to_cocoa_flips_y_axis() {
        assert_eq!(
            logical_to_cocoa_rect([10.0, 20.0, 100.0, 40.0], 600.0),
            [10.0, 540.0, 100.0, 40.0]
        );
    }

    #[test]
    fn macos_roles_map_cleanly() {
        assert_eq!(macos_role_name("Button"), "AXButton");
        assert_eq!(macos_role_name("TextInput"), "AXTextField");
        assert_eq!(macos_role_name("ScrollArea"), "AXScrollArea");
        assert_eq!(macos_role_name("UnknownRole"), "AXGroup");
    }

    #[test]
    fn store_updates_and_announces() {
        let mut a11y = Accessibility::default();
        a11y.update(Tree {
            root: Some(1),
            focused: Some(2),
            nodes: vec![
                Node {
                    id: 1,
                    role: "Region".into(),
                    children: vec![2],
                    ..Node::default()
                },
                Node {
                    id: 2,
                    role: "Button".into(),
                    label: Some("Save".into()),
                    focused: true,
                    ..Node::default()
                },
            ],
        });
        assert_eq!(a11y.tree().nodes.len(), 2);
        assert_eq!(a11y.tree().focused, Some(2));
        a11y.announce("Saved".into(), true);
        assert_eq!(a11y.announcements().len(), 1);
        assert!(a11y.announcements()[0].assertive);
    }
}
