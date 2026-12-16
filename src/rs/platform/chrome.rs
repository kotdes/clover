use winit::window::{Window, WindowAttributes};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChromeRequest {
    pub titlebar_transparent: bool,
    pub fullsize_content: bool,
    pub title_hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub button_center: f64,
    pub button_bottom: f64,
    pub radius: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Debug, Default)]
pub struct DragRegions {
    pub drag: Vec<Rect>,
    pub exclude: Vec<Rect>,
}

impl DragRegions {
    pub fn hits(&self, x: f64, y: f64) -> bool {
        self.drag.iter().any(|rect| rect.contains(x, y))
            && !self.exclude.iter().any(|rect| rect.contains(x, y))
    }
}

#[cfg(target_os = "macos")]
pub fn attributes(attributes: WindowAttributes, request: &ChromeRequest) -> WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS;
    attributes
        .with_titlebar_transparent(request.titlebar_transparent)
        .with_fullsize_content_view(request.fullsize_content)
        .with_title_hidden(request.title_hidden)
}

#[cfg(not(target_os = "macos"))]
pub fn attributes(attributes: WindowAttributes, _request: &ChromeRequest) -> WindowAttributes {
    attributes
}

/// A view under a transparent title bar must say it does not move the window. AppKit otherwise treats a
/// press in that strip as the possible start of a window drag. The app's drag regions still move the window.
#[cfg(target_os = "macos")]
pub fn keep_title_bar_clicks(window: &Window) -> bool {
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{Encode, ffi, msg_send, sel};
    use objc2_app_kit::NSView;
    use objc2_foundation::MainThreadMarker;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Some(_marker) = MainThreadMarker::new() else {
        return false;
    };
    extern "C-unwind" fn never(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }

    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return false;
    };
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let class: *const AnyClass = view.class();
    let Ok(types) = std::ffi::CString::new(format!("{:?}@:", Bool::ENCODING)) else {
        return false;
    };
    unsafe {
        let imp: Imp =
            std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel) -> Bool, Imp>(never);
        ffi::class_addMethod(
            class.cast_mut(),
            sel!(mouseDownCanMoveWindow),
            imp,
            types.as_ptr(),
        );
        let moves: Bool = msg_send![view, mouseDownCanMoveWindow];
        !moves.as_bool()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn keep_title_bar_clicks(_window: &Window) -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn event_delay() -> Option<f64> {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    let marker = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(marker);
    let event = app.currentEvent()?;
    let stamp = event.timestamp();
    let info: Retained<AnyObject> = unsafe { msg_send![class!(NSProcessInfo), processInfo] };
    let now: f64 = unsafe { msg_send![&*info, systemUptime] };
    Some(now - stamp)
}

#[cfg(not(target_os = "macos"))]
pub fn event_delay() -> Option<f64> {
    None
}

#[cfg(target_os = "macos")]
fn window_radius(window: &objc2_app_kit::NSWindow) -> f64 {
    use objc2::{msg_send, sel};
    use objc2_app_kit::NSView;

    let Some(content) = window.contentView() else {
        return 0.0;
    };
    let frame: Option<objc2::rc::Retained<NSView>> = unsafe { msg_send![&*content, superview] };
    let Some(frame) = frame else {
        return 0.0;
    };
    let responds: bool = unsafe { msg_send![&*frame, respondsToSelector: sel!(_cornerRadius)] };
    if responds {
        let radius: f64 = unsafe { msg_send![&*frame, _cornerRadius] };
        if radius.is_finite() && radius > 0.0 {
            return radius;
        }
    }
    0.0
}

#[cfg(target_os = "macos")]
pub fn insets(window: &Window) -> Insets {
    use objc2_app_kit::{NSView, NSWindowButton, NSWindowStyleMask};
    use objc2_foundation::MainThreadMarker;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if MainThreadMarker::new().is_none() {
        return Insets::default();
    }

    let Ok(handle) = window.window_handle() else {
        return Insets::default();
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Insets::default();
    };
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(ns_window) = view.window() else {
        return Insets::default();
    };
    if ns_window
        .styleMask()
        .contains(NSWindowStyleMask::FullScreen)
    {
        return Insets::default();
    }
    let frame = ns_window.frame();
    let layout = ns_window.contentLayoutRect();
    let top = (frame.size.height - layout.size.height).max(0.0);
    let radius = window_radius(&ns_window);
    let Some(zoom) = ns_window.standardWindowButton(NSWindowButton::ZoomButton) else {
        return Insets {
            top,
            radius,
            ..Insets::default()
        };
    };
    let rect = zoom.convertRect_toView(zoom.bounds(), None);
    let content = ns_window
        .contentView()
        .map_or(frame.size.height, |view| view.frame().size.height);
    Insets {
        top,
        left: rect.origin.x + rect.size.width + 12.0,
        button_center: content - (rect.origin.y + rect.size.height / 2.0),
        button_bottom: content - rect.origin.y,
        radius,
        bottom: 0.0,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn insets(_window: &Window) -> Insets {
    Insets::default()
}

#[cfg(target_os = "macos")]
pub fn set_aspect_ratio(window: &Window, ratio: Option<(f64, f64)>) {
    use objc2_app_kit::NSView;
    use objc2_foundation::{MainThreadMarker, NSSize};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if MainThreadMarker::new().is_none() {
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
    match ratio {
        Some((width, height)) => ns_window.setContentAspectRatio(NSSize::new(width, height)),
        // Setting resize increments is what clears an aspect ratio.
        None => ns_window.setContentResizeIncrements(NSSize::new(1.0, 1.0)),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_aspect_ratio(_window: &Window, _ratio: Option<(f64, f64)>) {}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccessibilityPrefs {
    pub reduced_motion: bool,
    pub high_contrast: bool,
    pub reduced_transparency: bool,
    pub differentiate_without_color: bool,
    pub invert_colors: bool,
}

#[cfg(target_os = "macos")]
pub fn accessibility_prefs() -> AccessibilityPrefs {
    use objc2_app_kit::NSWorkspace;
    let workspace = NSWorkspace::sharedWorkspace();
    AccessibilityPrefs {
        reduced_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        high_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        reduced_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
        differentiate_without_color: workspace
            .accessibilityDisplayShouldDifferentiateWithoutColor(),
        invert_colors: workspace.accessibilityDisplayShouldInvertColors(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn accessibility_prefs() -> AccessibilityPrefs {
    AccessibilityPrefs::default()
}

#[cfg(target_os = "macos")]
pub fn accent_color() -> Option<[f64; 3]> {
    use objc2_app_kit::{NSColor, NSColorSpace};
    let srgb = NSColorSpace::sRGBColorSpace();
    let converted = NSColor::controlAccentColor().colorUsingColorSpace(&srgb)?;
    Some([
        converted.redComponent().clamp(0.0, 1.0),
        converted.greenComponent().clamp(0.0, 1.0),
        converted.blueComponent().clamp(0.0, 1.0),
    ])
}

#[cfg(not(target_os = "macos"))]
pub fn accent_color() -> Option<[f64; 3]> {
    None
}

#[cfg(target_os = "macos")]
pub fn place_buttons(window: &Window, shift: (f64, f64)) {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use objc2_app_kit::{NSView, NSWindowButton};
    use objc2_foundation::{MainThreadMarker, NSPoint};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    thread_local! {
        static APPLIED: RefCell<HashMap<usize, [Option<NSPoint>; 3]>> = RefCell::new(HashMap::new());
        static BASES: RefCell<HashMap<usize, [Option<NSPoint>; 3]>> = RefCell::new(HashMap::new());
    }

    if MainThreadMarker::new().is_none() {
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
    let win_key = (&*ns_window as *const objc2_app_kit::NSWindow) as usize;
    let kinds = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ];
    for (index, kind) in kinds.into_iter().enumerate() {
        let Some(button) = ns_window.standardWindowButton(kind) else {
            continue;
        };
        let current = button.frame().origin;
        let applied = APPLIED.with(|cell| cell.borrow().get(&win_key).and_then(|arr| arr[index]));
        let moved_by_us = applied
            .is_some_and(|a| (a.x - current.x).abs() < 0.01 && (a.y - current.y).abs() < 0.01);
        if !moved_by_us {
            BASES.with(|cell| {
                cell.borrow_mut().entry(win_key).or_insert([None; 3])[index] = Some(current);
            });
        }
        let Some(base) = BASES.with(|cell| cell.borrow().get(&win_key).and_then(|arr| arr[index])) else {
            continue;
        };
        let wanted = NSPoint::new(base.x + shift.0, base.y - shift.1);
        if (wanted.x - current.x).abs() > 0.01 || (wanted.y - current.y).abs() > 0.01 {
            button.setFrameOrigin(wanted);
        }
        APPLIED.with(|cell| {
            cell.borrow_mut().entry(win_key).or_insert([None; 3])[index] = Some(wanted);
        });
    }
}

#[cfg(not(target_os = "macos"))]
pub fn place_buttons(_window: &Window, _shift: (f64, f64)) {}

#[cfg(target_os = "macos")]
pub fn set_dock_badge(label: Option<&str>) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSString};

    let Some(marker) = MainThreadMarker::new() else {
        return;
    };
    let tile = NSApplication::sharedApplication(marker).dockTile();
    let ns_label = label.map(NSString::from_str);
    tile.setBadgeLabel(ns_label.as_deref());
}

#[cfg(not(target_os = "macos"))]
pub fn set_dock_badge(_label: Option<&str>) {}

#[cfg(target_os = "macos")]
pub fn set_vibrancy(window: &Window, material: Option<&str>) {
    use objc2::{ClassType, MainThreadOnly, msg_send};
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView,
    };
    use objc2_foundation::{MainThreadMarker, NSObjectProtocol};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Some(marker) = MainThreadMarker::new() else {
        return;
    };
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
    let Some(content) = ns_window.contentView() else {
        return;
    };

    let to_remove: Vec<_> = content
        .subviews()
        .iter()
        .filter(|sv| sv.isKindOfClass(<NSVisualEffectView as ClassType>::class()))
        .collect();
    for subview in to_remove {
        subview.removeFromSuperview();
    }
    let superview: Option<objc2::rc::Retained<NSView>> = unsafe { msg_send![&*content, superview] };
    if let Some(ref sv) = superview {
        let to_remove: Vec<_> = sv
            .subviews()
            .iter()
            .filter(|subview| subview.isKindOfClass(<NSVisualEffectView as ClassType>::class()))
            .collect();
        for subview in to_remove {
            subview.removeFromSuperview();
        }
    }

    let Some(name) = material else {
        ns_window.setOpaque(true);
        ns_window.setBackgroundColor(None);
        return;
    };
    let mat = match name {
        "Sidebar" => NSVisualEffectMaterial::Sidebar,
        "Hud" | "HudWindow" => NSVisualEffectMaterial::HUDWindow,
        "Menu" => NSVisualEffectMaterial::Menu,
        "Popover" => NSVisualEffectMaterial::Popover,
        "Titlebar" => NSVisualEffectMaterial::Titlebar,
        _ => NSVisualEffectMaterial::UnderWindowBackground,
    };
    let effect =
        NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(marker), content.bounds());
    effect.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setMaterial(mat);
    effect.setState(NSVisualEffectState::FollowsWindowActiveState);
    ns_window.setOpaque(false);
    ns_window.setBackgroundColor(Some(&objc2_app_kit::NSColor::clearColor()));
    if !content.subviews().is_empty() {
        let nil: *const NSView = std::ptr::null();
        unsafe {
            let _: () =
                msg_send![&*content, addSubview: &*effect, positioned: -1isize, relativeTo: nil];
        }
    } else if let Some(ref sv) = superview {
        effect.setFrame(content.frame());
        unsafe {
            let _: () =
                msg_send![&**sv, addSubview: &*effect, positioned: -1isize, relativeTo: &*content];
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_vibrancy(_window: &Window, _material: Option<&str>) {}

pub fn normalize_locale(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = trimmed.split(['.', '@']).next().unwrap_or("").trim();
    if base.is_empty() || base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
        return "en-US".to_string();
    }
    let replaced = base.replace('_', "-");
    let mut parts = Vec::new();
    for (index, part) in replaced.split('-').filter(|p| !p.is_empty()).enumerate() {
        if index == 0 {
            parts.push(part.to_ascii_lowercase());
        } else if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
            let mut chars = part.chars();
            let mut out = String::with_capacity(4);
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
            }
            for ch in chars {
                out.push(ch.to_ascii_lowercase());
            }
            parts.push(out);
        } else if (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
            || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
        {
            parts.push(part.to_ascii_uppercase());
        } else {
            parts.push(part.to_ascii_lowercase());
        }
    }
    if parts.is_empty() {
        "en-US".to_string()
    } else {
        parts.join("-")
    }
}

#[cfg(not(target_os = "macos"))]
fn env_preferred_languages() -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |raw: &str| {
        let tag = normalize_locale(raw);
        if !out.contains(&tag) {
            out.push(tag);
        }
    };
    if let Ok(languages) = std::env::var("LANGUAGE") {
        for entry in languages.split(':').filter(|s| !s.trim().is_empty()) {
            push_unique(entry);
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            push_unique(&val);
        }
    }
    if out.is_empty() {
        out.push("en-US".to_string());
    }
    out
}

#[cfg(target_os = "macos")]
pub fn preferred_languages() -> Vec<String> {
    use objc2_foundation::NSLocale;

    let mut out = Vec::new();
    let languages = NSLocale::preferredLanguages();
    for entry in languages.iter() {
        let tag = normalize_locale(&entry.to_string());
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    if out.is_empty() {
        let current = NSLocale::currentLocale().localeIdentifier().to_string();
        out.push(normalize_locale(&current));
    }
    out
}

#[cfg(not(target_os = "macos"))]
pub fn preferred_languages() -> Vec<String> {
    env_preferred_languages()
}

pub fn locale() -> String {
    #[cfg(target_os = "macos")]
    {
        preferred_languages().into_iter().next().unwrap_or_else(|| {
            let current = objc2_foundation::NSLocale::currentLocale()
                .localeIdentifier()
                .to_string();
            normalize_locale(&current)
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        preferred_languages()
            .into_iter()
            .next()
            .unwrap_or_else(|| "en-US".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_locale_handles_posix_and_bcp47() {
        assert_eq!(normalize_locale("en_US.UTF-8"), "en-US");
        assert_eq!(
            normalize_locale("zh_hant_tw@calendar=gregorian"),
            "zh-Hant-TW"
        );
        assert_eq!(normalize_locale("C"), "en-US");
        assert_eq!(normalize_locale("POSIX"), "en-US");
        assert_eq!(normalize_locale(""), "en-US");
        assert_eq!(normalize_locale("ar_SA"), "ar-SA");
    }

    #[test]
    fn host_locale_and_languages_are_non_empty() {
        assert!(!locale().is_empty());
        assert!(!preferred_languages().is_empty());
    }

    #[test]
    fn accessibility_prefs_and_accent_color_are_valid() {
        let _prefs = accessibility_prefs();
        if let Some([r, g, b]) = accent_color() {
            assert!((0.0..=1.0).contains(&r));
            assert!((0.0..=1.0).contains(&g));
            assert!((0.0..=1.0).contains(&b));
        }
    }
}

#[cfg(target_os = "ios")]
pub fn join_scene(window: &winit::window::Window) {
    use objc2::{class, msg_send, runtime::AnyObject};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else {
        return;
    };
    unsafe {
        let view: &AnyObject = handle.ui_view.cast().as_ref();
        let ui_window: *mut AnyObject = msg_send![view, window];
        let app: *mut AnyObject = msg_send![class!(UIApplication), sharedApplication];
        let scenes: *mut AnyObject = msg_send![app, connectedScenes];
        let scene: *mut AnyObject = msg_send![scenes, anyObject];
        if ui_window.is_null() || scene.is_null() {
            eprintln!("[clover] there is no scene to show the window on");
            return;
        }
        let () = msg_send![ui_window, setWindowScene: scene];
        let () = msg_send![ui_window, makeKeyAndVisible];
    }
}

#[cfg(target_os = "ios")]
pub fn register_scene_delegate() {
    use objc2::{class, runtime::{AnyProtocol, ClassBuilder}};

    let Some(mut builder) = ClassBuilder::new(c"CloverSceneDelegate", class!(UIResponder)) else {
        return;
    };
    if let Some(protocol) = AnyProtocol::get(c"UIWindowSceneDelegate") {
        builder.add_protocol(protocol);
    }
    builder.register();
}

pub fn drawn_size(window: &winit::window::Window) -> winit::dpi::PhysicalSize<u32> {
    if cfg!(target_os = "ios") {
        window.outer_size()
    } else {
        window.inner_size()
    }
}

#[cfg(target_os = "ios")]
pub fn application_state() -> isize {
    use objc2::{class, msg_send, runtime::AnyObject};
    unsafe {
        let app: *mut AnyObject = msg_send![class!(UIApplication), sharedApplication];
        msg_send![app, applicationState]
    }
}

#[cfg(target_os = "ios")]
pub fn dark_appearance() -> bool {
    use objc2::{class, msg_send, runtime::AnyObject};
    unsafe {
        let screen: *mut AnyObject = msg_send![class!(UIScreen), mainScreen];
        let traits: *mut AnyObject = msg_send![screen, traitCollection];
        let style: isize = msg_send![traits, userInterfaceStyle];
        style == 2
    }
}
