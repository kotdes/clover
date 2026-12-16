pub mod input;
pub mod layout;
pub mod platform;
pub mod render;
pub mod script;
pub mod text;

pub use platform::{a11y, chrome, menus, system};
pub use render::{atlas, drawlist, gpu, images};
pub use script::{package, require, watch};
pub use text::fonts;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::ExitCode,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseScrollDelta, StartCause, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use drawlist::DrawList;
use fonts::Fonts;
use gpu::Gpu;
use images::Images;
use input::{InputEvent, Kind, Modifiers};
use script::{ImeRequest, Script, Window as WindowInfo};
use system::{System, UserEvent};

const USAGE: &str = "usage: clover <script.luau|script.luac> [--watch] [--snapshot out.png [--software] [--size WxH] [--scale N] [--time T] [--warmup N] [--replay events.txt] | --bench N [--software] | --run]\n       clover compile <source-directory> <output-directory>";

struct Args {
    script: PathBuf,
    snapshot: Option<PathBuf>,
    software: bool,
    size: (u32, u32),
    scale: f64,
    time: f64,
    warmup: u32,
    replay: Option<PathBuf>,
    bench: Option<u32>,
    run: bool,
    watch: bool,
}

/// Inside an app bundle (`Name.app/Contents/MacOS/<this program>`), the script to run when none is given.
fn bundled_script() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let script = executable
        .parent()?
        .parent()?
        .join("Resources/clover-player/src/luau/main.luac");
    script.is_file().then_some(script)
}

fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let (width, height) = text.split_once('x').ok_or("--size needs WIDTHxHEIGHT")?;
    let parse = |value: &str| value.parse::<u32>().map_err(|err| err.to_string());
    Ok((parse(width)?, parse(height)?))
}

fn parse_args() -> Result<Args, String> {
    let mut script = None;
    let mut snapshot = None;
    let mut software = false;
    let mut size = (960, 640);
    let mut scale = 1.0;
    let mut time = 0.0;
    let mut warmup = 0;
    let mut replay = None;
    let mut bench = None;
    let mut run = false;
    let mut watch = std::env::var_os("CLOVER_HOT_RELOAD").is_some();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--snapshot" => {
                snapshot = Some(PathBuf::from(
                    args.next().ok_or("--snapshot needs an output path")?,
                ));
            }
            "--size" => size = parse_size(&args.next().ok_or("--size needs a value")?)?,
            "--scale" => {
                scale = args
                    .next()
                    .ok_or("--scale needs a value")?
                    .parse()
                    .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            }
            "--time" => {
                time = args
                    .next()
                    .ok_or("--time needs a value")?
                    .parse()
                    .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            }
            "--warmup" => {
                warmup = args
                    .next()
                    .ok_or("--warmup needs a frame count")?
                    .parse()
                    .map_err(|err: std::num::ParseIntError| err.to_string())?;
            }
            "--replay" => {
                replay = Some(PathBuf::from(args.next().ok_or("--replay needs a file")?));
            }
            "--bench" => {
                bench = Some(
                    args.next()
                        .ok_or("--bench needs a frame count")?
                        .parse()
                        .map_err(|err: std::num::ParseIntError| err.to_string())?,
                );
            }
            "--run" => run = true,
            "--software" => software = true,
            "--watch" | "--hot-reload" => watch = true,
            // Finder used to add a process serial number to the arguments of an app it launches.
            other if other.starts_with("-psn_") => {}
            _ => script = Some(PathBuf::from(arg)),
        }
    }
    Ok(Args {
        script: script.or_else(bundled_script).ok_or(USAGE)?,
        snapshot,
        software,
        size,
        scale,
        time,
        warmup,
        replay,
        bench,
        run,
        watch,
    })
}

#[derive(Default)]
struct FrameStats {
    since: Option<Instant>,
    count: u32,
    total: f64,
    longest: f64,
    slow: u32,
    work: f64,
    work_longest: f64,
    present: f64,
    present_longest: f64,
}

fn ui_scale(window: &Window) -> f64 {
    let zoom = if cfg!(any(target_os = "android", target_os = "ios")) { 1.15 } else { 1.0 };
    window.scale_factor() * zoom
}

#[cfg(not(target_os = "ios"))]
fn insets(window: &Window) -> chrome::Insets {
    chrome::insets(window)
}

#[cfg(target_os = "ios")]
fn insets(window: &Window) -> chrome::Insets {
    let (Ok(safe), Ok(whole)) = (window.inner_position(), window.outer_position()) else {
        return chrome::Insets::default();
    };
    let top = f64::from(safe.y - whole.y).max(0.0);
    let height = f64::from(window.outer_size().height) - f64::from(window.inner_size().height);
    let scale = ui_scale(window);
    chrome::Insets {
        top: top / scale,
        bottom: (height - top).max(0.0) / scale,
        ..chrome::Insets::default()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_dark(window: &Window) -> bool {
    window.theme() == Some(winit::window::Theme::Dark)
}

#[cfg(target_os = "ios")]
fn is_dark(_window: &Window) -> bool {
    chrome::dark_appearance()
}

#[cfg(target_os = "android")]
fn is_dark(_window: &Window) -> bool {
    use winit::platform::android::activity::ndk::configuration::UiModeNight;
    ANDROID.get().is_some_and(|app| app.config().ui_mode_night() == UiModeNight::Yes)
}

#[cfg(target_os = "android")]
static ANDROID: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> = std::sync::OnceLock::new();

impl FrameStats {
    fn record(&mut self, dt: f64) {
        if dt > 0.25 {
            return;
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        self.count += 1;
        self.total += dt;
        self.longest = self.longest.max(dt);
        if dt > 0.0205 {
            self.slow += 1;
        }
        if since.elapsed().as_secs_f64() >= 1.0 {
            eprintln!(
                "frames {} avg {:.1} ms longest {:.1} ms over 20 ms {} script avg {:.1} max {:.1} ms, present avg {:.1} max {:.1} ms",
                self.count,
                self.total / self.count as f64 * 1000.0,
                self.longest * 1000.0,
                self.slow,
                self.work / self.count as f64 * 1000.0,
                self.work_longest * 1000.0,
                self.present / self.count as f64 * 1000.0,
                self.present_longest * 1000.0
            );
            *self = FrameStats::default();
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
const HIDDEN_STEP: Duration = Duration::from_millis(200);
#[cfg(any(target_os = "android", target_os = "ios"))]
const HIDDEN_IDLE: Duration = Duration::from_millis(500);

struct App {
    script: Script,
    script_path: PathBuf,
    watch_enabled: bool,
    watch_paths: Arc<Mutex<HashSet<PathBuf>>>,
    _watcher: Option<watch::Watcher>,
    reload_store: script::ReloadStore,
    reload_count: u32,
    runtime_error_logged: bool,
    extensions: Rc<Vec<Box<dyn script::Extension>>>,
    system: System,
    menus: menus::Menus,
    fonts: Rc<RefCell<Fonts>>,
    images: Rc<RefCell<Images>>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    #[cfg(target_os = "android")]
    surface: Option<wgpu::SurfaceConfiguration>,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    info: Option<WindowInfo>,
    last: Instant,
    started: Instant,
    shown: Option<DrawList>,
    pending: Vec<InputEvent>,
    modifiers: Modifiers,
    buttons: u32,
    finger: Option<u64>,
    pointer: Option<(f64, f64)>,
    ime_on: bool,
    composing: bool,
    last_text: Option<(String, Instant)>,
    last_drag: Option<(Instant, f64, f64)>,
    log_input: bool,
    log_frames: bool,
    aspect: Option<(f64, f64)>,
    settle_redraws: u8,
    unshown: bool,
    occluded: bool,
    stats: FrameStats,
    failed: bool,
}

impl App {
    fn queue_text(&mut self, text: String) {
        let now = Instant::now();
        if let Some((previous, at)) = &self.last_text
            && *previous == text
            && now.duration_since(*at) < Duration::from_millis(12)
        {
            return;
        }
        self.last_text = Some((text.clone(), now));
        self.queue(Kind::Text(text));
    }

    fn queue(&mut self, kind: Kind) {
        let event = InputEvent {
            kind,
            time: self.started.elapsed().as_secs_f64(),
            modifiers: self.modifiers,
            buttons: self.buttons,
        };
        input::push(&mut self.pending, event);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn tick_hidden(&mut self, event_loop: &ActiveEventLoop) {
        let Some(info) = self.info.clone() else {
            return;
        };
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().min(1.0);
        self.last = now;
        let events = std::mem::take(&mut self.pending);
        match self.script.frame(dt, &info, &events) {
            Ok(Some(list)) => {
                self.shown = Some(list);
                self.unshown = true;
            }
            Ok(None) => {}
            Err(err) => eprintln!("[clover] runtime error while hidden:\n{err}"),
        }
        let wait = if self.script.requests.take_frame() {
            HIDDEN_STEP
        } else {
            self.script.requests.take_after().map_or(HIDDEN_IDLE, |seconds| {
                Duration::try_from_secs_f64(seconds)
                    .unwrap_or_default()
                    .clamp(HIDDEN_STEP, HIDDEN_IDLE)
            })
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + wait));
    }

    fn apply_geometry(&mut self, window: &Window) -> bool {
        let mut changed = false;
        if let Some((width, height)) = self.script.requests.take_min_size() {
            window.set_min_inner_size(Some(LogicalSize::new(width, height)));
            changed = true;
        }
        let requested_size = self.script.requests.take_size();
        let aspect_change = self.script.requests.take_aspect();
        if let Some(ratio) = aspect_change {
            self.aspect = ratio;
            chrome::set_aspect_ratio(window, ratio);
            changed = true;
        }
        if let Some((width, height)) = requested_size {
            let _ = window.request_inner_size(LogicalSize::new(width, height));
            changed = true;
        } else if let Some(Some((rw, rh))) = aspect_change {
            let scale = window.scale_factor();
            let logical = window.inner_size().to_logical::<f64>(scale);
            let target_h = (logical.width * rh / rw).round();
            let (w, h) = if target_h <= logical.height {
                (logical.width, target_h)
            } else {
                ((logical.height * rw / rh).round(), logical.height)
            };
            let _ = window.request_inner_size(LogicalSize::new(w.max(1.0), h.max(1.0)));
            changed = true;
        }
        if changed {
            self.settle_redraws = self.settle_redraws.max(4);
        }
        changed
    }

    fn apply_requests(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if self.apply_geometry(&window) {
            window.request_redraw();
        }
        if let Some(entries) = self.script.requests.take_menus()
            && let Err(err) = self.menus.apply(&entries)
        {
            eprintln!("warning: the menu was not set: {err}");
        }
        if let Some((entries, pos)) = self.script.requests.take_popup_menu()
            && let Err(err) = self.menus.popup(&entries, &window, pos)
        {
            eprintln!("warning: the context menu was not shown: {err}");
        }
        for action in self.script.requests.take_window_actions() {
            match action {
                script::WindowAction::SetTitle(title) => window.set_title(&title),
                script::WindowAction::SetPosition(x, y) => {
                    window.set_outer_position(LogicalPosition::new(x, y));
                }
                script::WindowAction::SetVisible(visible) => {
                    window.set_visible(visible);
                    if visible {
                        window.focus_window();
                    }
                }
                script::WindowAction::SetFullscreen(on) => {
                    window
                        .set_fullscreen(on.then_some(winit::window::Fullscreen::Borderless(None)));
                }
                script::WindowAction::SetResizable(flag) => window.set_resizable(flag),
                script::WindowAction::Minimize => window.set_minimized(true),
                script::WindowAction::Maximize(on) => window.set_maximized(on),
                script::WindowAction::Focus => window.focus_window(),
                script::WindowAction::SetVibrancy(material) => {
                    chrome::set_vibrancy(&window, material.as_deref());
                }
                script::WindowAction::SetBadge(label) => {
                    chrome::set_dock_badge(label.as_deref());
                }
            }
        }
        if let Some(name) = self.script.requests.take_cursor()
            && let Some(icon) = input::cursor_icon(&name)
        {
            window.set_cursor(icon);
        }
        if let Some(ImeRequest { enabled, area }) = self.script.requests.take_ime() {
            self.ime_on = enabled;
            window.set_ime_allowed(enabled);
            if let Some((x, y, width, height)) = area {
                window.set_ime_cursor_area(
                    LogicalPosition::new(x, y),
                    LogicalSize::new(width.max(1.0), height.max(1.0)),
                );
            }
        }
        self.script.sync_a11y(&window);
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, message: &str) {
        eprintln!("{message}");
        self.failed = true;
        event_loop.exit();
    }

    fn reload(&mut self) {
        let started = Instant::now();
        self.script.prepare_reload();
        let next = Script::load_with(
            &self.script_path,
            self.fonts.clone(),
            self.images.clone(),
            Some(self.system.clone()),
            &self.extensions,
            script::LoadOptions {
                watch_paths: Some(self.watch_paths.clone()),
                reload_store: Some(self.reload_store.clone()),
                reload_count: self.reload_count + 1,
                watch_enabled: self.watch_enabled,
            },
        );
        match next {
            Ok(new_script) => {
                self.script.destroy();
                self.script = new_script;
                self.reload_count += 1;
                self.runtime_error_logged = false;
                self.pending.clear();
                self.shown = None;
                self.settle_redraws = 2;
                self.ime_on = false;
                self.composing = false;
                if let Some(window) = &self.window {
                    window.set_ime_allowed(false);
                }
                eprintln!(
                    "[clover] hot reloaded (#{}) in {:.1} ms",
                    self.reload_count,
                    started.elapsed().as_secs_f64() * 1000.0
                );
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(err) => {
                eprintln!("[clover] hot reload failed (keeping previous UI):\n{err}");
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Host(host) => self.queue(Kind::Host(host)),
            UserEvent::Reload => self.reload(),
            UserEvent::Poll => {
                for (id, result) in self.system.take_decoded_images() {
                    match result {
                        Ok(decoded) => {
                            let (w, h) = (decoded.width, decoded.height);
                            self.images.borrow_mut().finish_async(id, decoded);
                            self.unshown = true;
                            self.queue(Kind::Host(system::HostEvent {
                                name: "ImageLoaded".into(),
                                id: u64::from(id),
                                flag: Some(true),
                                items: vec![w.to_string(), h.to_string()],
                                ..Default::default()
                            }));
                        }
                        Err(err) => {
                            self.images.borrow_mut().fail_async(id);
                            self.queue(Kind::Host(system::HostEvent {
                                name: "ImageFailed".into(),
                                id: u64::from(id),
                                flag: Some(false),
                                text: Some(err),
                                ..Default::default()
                            }));
                        }
                    }
                }
                for host in self.system.poll() {
                    self.queue(Kind::Host(host));
                }
            }
        }
            #[cfg(target_os = "android")]
        if self.window.is_none() {
            self.tick_hidden(event_loop);
        }
        #[cfg(not(target_os = "android"))]
        let _ = event_loop;
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
            return;
        }
        let attributes = Window::default_attributes().with_title("Clover");
        #[cfg(not(target_os = "ios"))]
        let attributes = attributes.with_inner_size(LogicalSize::new(960.0, 640.0));
        let transparent = self.script.requests.transparent();
        let attributes = attributes.with_transparent(transparent);
        let attributes = match self.script.requests.min_size() {
            Some((width, height)) => {
                attributes.with_min_inner_size(LogicalSize::new(width, height))
            }
            None => attributes,
        };
        let attributes = match self.script.requests.chrome() {
            Some(request) => chrome::attributes(attributes, &request),
            None => attributes,
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                self.fail(event_loop, &format!("cannot open a window: {err}"));
                return;
            }
        };
        #[cfg(target_os = "android")]
        let kept = self.gpu.as_mut().zip(self.surface.take());
        #[cfg(not(target_os = "android"))]
        let kept: Option<()> = None;
        match kept {
            #[cfg(target_os = "android")]
            Some((gpu, config)) => {
                if let Err(err) = gpu.attach(window.clone(), config) {
                    self.fail(event_loop, &format!("cannot start the renderer: {err}"));
                    return;
                }
            }
            _ => match Gpu::window(
                window.clone(),
                self.fonts.clone(),
                self.images.clone(),
                transparent,
            ) {
                Ok(gpu) => self.gpu = Some(gpu),
                Err(err) => {
                    self.fail(event_loop, &format!("cannot start the renderer: {err}"));
                    return;
                }
            },
        }
        #[cfg(target_os = "ios")]
        chrome::join_scene(&window);
        self.system.set_window(window.clone());
        if self
            .script
            .requests
            .chrome()
            .is_some_and(|request| request.titlebar_transparent && request.fullsize_content)
        {
            let kept = chrome::keep_title_bar_clicks(&window);
            if self.log_frames {
                eprintln!("[clover] title bar clicks go to the content view: {kept}");
            }
        }
        for extension in self.extensions.iter() {
            extension.window_created(&window);
        }
        window.request_redraw();
        self.window = Some(window);
    }

    #[cfg(target_os = "android")]
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.surface = self.gpu.as_mut().and_then(Gpu::detach);
        self.window = None;
        self.settle_redraws = 4;
        self.unshown = true;
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + HIDDEN_STEP));
    }

    #[cfg(target_os = "ios")]
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + HIDDEN_STEP));
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            event_loop.set_control_flow(ControlFlow::Wait);
            #[cfg(not(target_os = "ios"))]
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            #[cfg(target_os = "android")]
            if self.window.is_none() {
                self.tick_hidden(event_loop);
            }
            #[cfg(target_os = "ios")]
            match chrome::application_state() {
                2 => self.tick_hidden(event_loop),
                state => {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                    if state != 0 {
                        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + HIDDEN_STEP));
                    }
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |window| ui_scale(window));
        match event {
            WindowEvent::ThemeChanged(_) => {
                self.queue(Kind::Host(system::HostEvent {
                    name: "SystemChanged".into(),
                    ..system::HostEvent::default()
                }));
            }
            WindowEvent::CloseRequested => {
                if self.script.requests.intercepts_close() {
                    self.queue(Kind::Host(system::HostEvent {
                        name: "CloseRequested".into(),
                        ..system::HostEvent::default()
                    }));
                } else {
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x / scale, position.y / scale);
                self.pointer = Some((x, y));
                self.queue(Kind::PointerMove { x, y });
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.queue(Kind::PointerLeave);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let number = input::button_number(button);
                let pressed = input::pressed(state);
                if self.log_frames
                    && let Some(delay) = chrome::event_delay()
                {
                    let (x, y) = self.pointer.unwrap_or((0.0, 0.0));
                    eprintln!(
                        "[clover] mouse {} at {x:.0},{y:.0} reached the app after {:.0} ms",
                        if pressed { "down" } else { "up" },
                        delay * 1000.0
                    );
                }
                if pressed && number == 1 {
                    let (x, y) = self.pointer.unwrap_or((0.0, 0.0));
                    if self.script.requests.drag_hits(x, y)
                        && let Some(window) = self.window.clone()
                    {
                        let now = Instant::now();
                        let double = self.last_drag.is_some_and(|(at, lx, ly)| {
                            now.duration_since(at) < Duration::from_millis(400)
                                && (lx - x).abs() < 5.0
                                && (ly - y).abs() < 5.0
                        });
                        if double {
                            self.last_drag = None;
                            window.set_maximized(!window.is_maximized());
                        } else {
                            self.last_drag = Some((now, x, y));
                            let _ = window.drag_window();
                        }
                        return;
                    }
                }
                if pressed {
                    self.buttons |= input::button_bit(number);
                } else {
                    self.buttons &= !input::button_bit(number);
                }
                let (x, y) = self.pointer.unwrap_or((0.0, 0.0));
                self.queue(Kind::PointerButton {
                    x,
                    y,
                    button: number,
                    pressed,
                });
            }
            WindowEvent::Touch(touch) => {
                let phase = match touch.phase {
                    TouchPhase::Started if self.finger.is_none() => {
                        self.finger = Some(touch.id);
                        "Start"
                    }
                    _ if self.finger != Some(touch.id) => return,
                    TouchPhase::Started | TouchPhase::Moved => "Move",
                    TouchPhase::Ended => "End",
                    TouchPhase::Cancelled => "Cancel",
                };
                if matches!(phase, "End" | "Cancel") {
                    self.finger = None;
                }
                let position = touch.location.to_logical::<f64>(scale);
                self.queue(Kind::Touch {
                    phase,
                    x: position.x,
                    y: position.y,
                });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy, line) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (
                        -f64::from(x) * input::LINE_PIXELS,
                        -f64::from(y) * input::LINE_PIXELS,
                        true,
                    ),
                    MouseScrollDelta::PixelDelta(position) => {
                        (-position.x / scale, -position.y / scale, false)
                    }
                };
                let (x, y) = self.pointer.unwrap_or((0.0, 0.0));
                self.queue(Kind::Scroll { x, y, dx, dy, line });
            }
            WindowEvent::PinchGesture { delta, .. } => {
                if delta.is_finite() {
                    let (x, y) = self.pointer.unwrap_or((0.0, 0.0));
                    self.queue(Kind::Pinch { x, y, delta });
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = Modifiers::from(modifiers.state());
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let pressed = input::pressed(event.state);
                self.queue(Kind::Key {
                    key: input::key_name(&event.logical_key),
                    code: input::code_name(&event.physical_key),
                    pressed,
                    repeat: event.repeat,
                });
                if self.log_input {
                    eprintln!(
                        "input key {:?} text {:?} pressed {} ime_on {} composing {}",
                        event.logical_key, event.text, pressed, self.ime_on, self.composing
                    );
                }
                if pressed
                    && !self.composing
                    && let Some(text) = &event.text
                    && input::is_text(text, self.modifiers)
                {
                    self.queue_text(text.to_string());
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                if self.log_input {
                    eprintln!("input ime commit {text:?}");
                }
                self.composing = false;
                if text.chars().any(|ch| !ch.is_control()) {
                    self.queue_text(text);
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, range)) => {
                if self.log_input {
                    eprintln!("input ime preedit {text:?} {range:?}");
                }
                self.composing = !text.is_empty();
                self.queue(Kind::Composition {
                    text,
                    start: range.map(|(start, _)| start),
                    end: range.map(|(_, end)| end),
                });
            }
            WindowEvent::Ime(Ime::Disabled) => {
                self.composing = false;
                self.queue(Kind::Composition {
                    text: String::new(),
                    start: None,
                    end: None,
                });
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.buttons = 0;
                }
                self.queue(Kind::WindowFocus(focused));
            }
            WindowEvent::DroppedFile(path) => self.queue(Kind::FilesDropped(vec![path])),
            WindowEvent::HoveredFile(_) => self.queue(Kind::Host(system::HostEvent {
                name: "FilesHover".into(),
                flag: Some(true),
                ..Default::default()
            })),
            WindowEvent::HoveredFileCancelled => self.queue(Kind::Host(system::HostEvent {
                name: "FilesHover".into(),
                flag: Some(false),
                ..Default::default()
            })),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                self.unshown = true;
                self.settle_redraws = 4;
                #[cfg(not(target_os = "macos"))]
                if let (Some((width, height)), Some(window)) = (self.aspect, &self.window) {
                    let wanted = (f64::from(size.width) * height / width).round() as u32;
                    if wanted != size.height {
                        let _ = window
                            .request_inner_size(winit::dpi::PhysicalSize::new(size.width, wanted));
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.unshown = true;
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.unshown = true;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let Some(window) = self.window.clone() else {
                    return;
                };
                let now = Instant::now();
                let dt = now.duration_since(self.last).as_secs_f64();
                self.last = now;
                if self.log_frames {
                    self.stats.record(dt);
                }
                let period = window
                    .current_monitor()
                    .and_then(|monitor| monitor.refresh_rate_millihertz())
                    .filter(|&mhz| mhz > 0)
                    .map_or(1.0 / 60.0, |millihertz| 1000.0 / f64::from(millihertz));
                let steps = (dt / period).round();
                let dt = if (1.0..=8.0).contains(&steps)
                    && (dt - steps * period).abs() < period * 0.35
                {
                    steps * period
                } else {
                    dt
                };
                if let Some(shift) = self.script.requests.lights() {
                    chrome::place_buttons(&window, shift);
                }
                self.apply_geometry(&window);
                let size = chrome::drawn_size(&window);
                if let Some(gpu) = &mut self.gpu
                    && gpu.size() != Some((size.width.max(1), size.height.max(1)))
                {
                    gpu.resize(size.width, size.height);
                    self.unshown = true;
                }
                let a11y = chrome::accessibility_prefs();
                let info = WindowInfo {
                    width: size.width,
                    height: size.height,
                    scale: ui_scale(&window),
                    insets: insets(&window),
                    dark: is_dark(&window),
                    reduced_motion: a11y.reduced_motion,
                    a11y,
                    accent: chrome::accent_color(),
                };
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    self.info = Some(info.clone());
                }
                let events = std::mem::take(&mut self.pending);
                let started = Instant::now();
                let outcome = self.script.frame(dt, &info, &events);
                let spent = started.elapsed().as_secs_f64();
                if self.log_frames {
                    self.stats.work += spent;
                    self.stats.work_longest = self.stats.work_longest.max(spent);
                }
                match outcome {
                    Ok(Some(list)) => {
                        self.shown = Some(list);
                        self.unshown = true;
                        self.runtime_error_logged = false;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        if self.watch_enabled {
                            if !self.runtime_error_logged {
                                eprintln!(
                                    "[clover] runtime error (waiting for file edit to reload):\n{err}"
                                );
                                self.runtime_error_logged = true;
                            }
                            return;
                        }
                        self.fail(event_loop, &err);
                        return;
                    }
                }
                let draw = self.unshown || self.settle_redraws > 0;
                let mut presented = true;
                if draw && let (Some(gpu), Some(list)) = (&mut self.gpu, &self.shown) {
                    let began = Instant::now();
                    presented = gpu.present(list);
                    let spent = began.elapsed().as_secs_f64();
                    if self.log_frames {
                        self.stats.present += spent;
                        self.stats.present_longest = self.stats.present_longest.max(spent);
                    }
                    self.unshown = !presented;
                }
                self.apply_requests();
                if self.script.requests.take_exit() {
                    self.script.destroy();
                    event_loop.exit();
                    return;
                }
                if self.settle_redraws > 0 {
                    self.settle_redraws -= 1;
                    next_frame(event_loop, &window);
                    return;
                }
                if !presented {
                    let wait = if self.occluded { 100 } else { 16 };
                    event_loop.set_control_flow(ControlFlow::WaitUntil(
                        Instant::now() + Duration::from_millis(wait),
                    ));
                    return;
                }
                if !self.script.on_demand {
                    if draw {
                        next_frame(event_loop, &window);
                    } else {
                        event_loop.set_control_flow(ControlFlow::WaitUntil(
                            now + Duration::from_secs_f64(period),
                        ));
                    }
                    return;
                }
                if self.script.requests.take_frame() {
                    let spacing = if draw { 0.7 } else { 1.0 };
                    let earliest = now + Duration::from_secs_f64(period * spacing);
                    if Instant::now() >= earliest {
                        next_frame(event_loop, &window);
                        if cfg!(target_os = "ios") {
                            return;
                        }
                    } else {
                        event_loop.set_control_flow(ControlFlow::WaitUntil(earliest));
                        return;
                    }
                }
                match self.script.requests.take_after() {
                    Some(seconds) => {
                        let clamped = if seconds.is_finite() {
                            seconds.clamp(0.0, 86_400.0)
                        } else {
                            0.0
                        };
                        event_loop.set_control_flow(ControlFlow::WaitUntil(
                            Instant::now() + Duration::from_secs_f64(clamped),
                        ));
                    }
                    None => event_loop.set_control_flow(ControlFlow::Wait),
                }
            }
            _ => {}
        }
    }
}

fn next_frame(event_loop: &ActiveEventLoop, window: &Window) {
    #[cfg(target_os = "ios")]
    {
        let _ = window;
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(2)));
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = event_loop;
        window.request_redraw();
    }
}

fn snapshot(
    script: &Script,
    fonts: Rc<RefCell<Fonts>>,
    images: Rc<RefCell<Images>>,
    args: &Args,
    path: &PathBuf,
) -> Result<(), String> {
    let (width, height) = args.size;
    let info = WindowInfo {
        width,
        height,
        scale: args.scale,
        insets: chrome::Insets::default(),
        dark: false,
        reduced_motion: false,
        a11y: chrome::AccessibilityPrefs::default(),
        accent: None,
    };
    let mut gpu = Gpu::headless(fonts.clone(), images.clone())?;
    let mut shown: Option<DrawList> = None;
    for _ in 0..args.warmup {
        if let Some(list) = script.frame(1.0 / 60.0, &info, &[])? {
            gpu.snapshot(width, height, &list)?;
            shown = Some(list);
        }
    }
    let replay = match &args.replay {
        Some(path) => input::parse_replay(
            &std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?,
        )?,
        None => Vec::new(),
    };
    if script.on_demand || !replay.is_empty() {
        let steps = (args.time * 60.0).round() as u32;
        let mut next = 0;
        for step in 0..steps.max(1) {
            let now = f64::from(step + 1) / 60.0;
            let mut batch = Vec::new();
            while next < replay.len() && replay[next].time <= now {
                batch.push(replay[next].clone());
                next += 1;
            }
            if let Some(list) = script.frame(1.0 / 60.0, &info, &batch)? {
                shown = Some(list);
            }
            if let Some(name) = script.requests.take_cursor() {
                println!("cursor {name}");
            }
            if let Some(request) = script.requests.take_ime() {
                match request.area {
                    Some((x, y, w, h)) if request.enabled => println!("ime on {x} {y} {w} {h}"),
                    _ if request.enabled => println!("ime on"),
                    _ => println!("ime off"),
                }
            }
        }
    } else if let Some(list) = script.frame(args.time, &info, &[])? {
        shown = Some(list);
    }
    let list = shown.ok_or("the script returned no frame to draw")?;
    let mut pixels = gpu.snapshot(width, height, &list)?;
    if args.software {
        pixels = draw_in_software(
            &list,
            (width, height),
            &fonts.borrow(),
            &images.borrow(),
            &pixels,
        );
    }
    let file = std::fs::File::create(path).map_err(|err| err.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|err| err.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|err| err.to_string())
}

fn draw_in_software(
    list: &DrawList,
    (width, height): (u32, u32),
    fonts: &Fonts,
    images: &Images,
    reference: &[u8],
) -> Vec<u8> {
    let region = clover_core::raster::Region::new(0, 0, width as i32, height as i32);
    let mut cache = render::software::Cache::default();
    let mut resources = render::software::HostResources {
        fonts,
        images,
        cache: &mut cache,
    };
    let mut pixels = Vec::new();
    clover_core::raster::render(list, region, &mut resources, &mut pixels);
    let started = Instant::now();
    let complete = clover_core::raster::render(list, region, &mut resources, &mut pixels);
    let elapsed = started.elapsed();
    let pixels = pixels.into_flattened();
    let (mut total, mut far) = (0u64, 0usize);
    for (a, b) in pixels.chunks_exact(4).zip(reference.chunks_exact(4)) {
        let worst = a
            .iter()
            .zip(b)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        total += u64::from(worst);
        far += usize::from(worst > 16);
    }
    let count = (width * height).max(1) as f64;
    println!(
        "software: {:.1} ms, mean difference {:.3}, {:.3}% of pixels differ by more than 16{}",
        elapsed.as_secs_f64() * 1000.0,
        total as f64 / count,
        far as f64 * 100.0 / count,
        if complete {
            ""
        } else {
            ", backdrop blur skipped"
        }
    );
    pixels
}

fn bench(
    script: &Script,
    fonts: Rc<RefCell<Fonts>>,
    images: Rc<RefCell<Images>>,
    args: &Args,
    frames: u32,
) -> Result<(), String> {
    let info = WindowInfo {
        width: args.size.0,
        height: args.size.1,
        scale: args.scale,
        insets: chrome::Insets::default(),
        dark: false,
        reduced_motion: false,
        a11y: chrome::AccessibilityPrefs::default(),
        accent: None,
    };
    if args.software {
        return bench_software(script, &info, &fonts, &images, args, frames);
    }
    for _ in 0..5 {
        script.frame(1.0 / 60.0, &info, &[])?;
    }
    script.reset_report()?;
    let mut last: Option<DrawList> = None;
    let (mut drawn, mut drawn_time) = (0u32, 0.0);
    let (mut idle, mut idle_time) = (0u32, 0.0);
    for _ in 0..frames {
        let start = Instant::now();
        let result = script.frame(1.0 / 60.0, &info, &[])?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        if let Some(list) = result {
            last = Some(list);
            drawn += 1;
            drawn_time += elapsed;
        } else {
            idle += 1;
            idle_time += elapsed;
        }
    }
    if drawn > 0 {
        println!(
            "{:.2} ms per frame that drew ({drawn} frames)",
            drawn_time / f64::from(drawn)
        );
    }
    if idle > 0 {
        println!(
            "{:.3} ms per frame that found nothing to do ({idle} frames)",
            idle_time / f64::from(idle)
        );
    }
    if let Some(report) = script.report()? {
        println!("{report}");
    }
    if let Some(list) = &last {
        println!("{}", describe(list, args.size.0, args.size.1));
    }
    if let Some(list) = last {
        let mut gpu = Gpu::headless(fonts, images)?;
        gpu.time_draws(args.size.0, args.size.1, &list, 3);
        let (submit, total) = gpu.time_draws(args.size.0, args.size.1, &list, 100);
        println!(
            "renderer: {submit:.2} ms to build and submit, {total:.2} ms with the GPU finished ({} items, {} glyphs, {} clips)",
            list.items.len(),
            list.glyphs.len(),
            list.clips.len()
        );
    }
    Ok(())
}

fn bench_software(
    script: &Script,
    info: &WindowInfo,
    fonts: &RefCell<Fonts>,
    images: &RefCell<Images>,
    args: &Args,
    frames: u32,
) -> Result<(), String> {
    use clover_core::raster::{Region, render};

    let replay = match &args.replay {
        Some(path) => input::parse_replay(
            &std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?,
        )?,
        None => Vec::new(),
    };
    let (width, height) = (info.width as usize, info.height as usize);
    let screen = Region::new(0, 0, width as i32, height as i32);
    let mut cache = render::software::Cache::default();
    let mut kept: Vec<[u8; 4]> = vec![[0; 4]; width * height];
    let (mut full, mut part) = (Vec::new(), Vec::new());
    let mut previous: Option<DrawList> = None;
    let (mut drawn, mut full_time, mut part_time, mut area) = (0u32, 0.0, 0.0, 0usize);
    let mut next = 0;
    for step in 0..frames {
        let now = f64::from(step + 1) / 60.0;
        let mut batch = Vec::new();
        while next < replay.len() && replay[next].time <= now {
            batch.push(replay[next].clone());
            next += 1;
        }
        let time = if script.on_demand { 1.0 / 60.0 } else { now };
        let Some(list) = script.frame(time, info, &batch)? else {
            continue;
        };
        let (fonts, images) = (fonts.borrow(), images.borrow());
        let mut resources = render::software::HostResources {
            fonts: &fonts,
            images: &images,
            cache: &mut cache,
        };
        render(&list, screen, &mut resources, &mut full);
        let started = Instant::now();
        render(&list, screen, &mut resources, &mut full);
        full_time += started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let region = previous.as_ref().map_or(screen, |previous| {
            clover_core::damage::damage(previous, &list)
        });
        if !region.is_empty() {
            render(&list, region, &mut resources, &mut part);
            for (row, line) in part.chunks_exact(region.width()).enumerate() {
                let at = (region.y0 as usize + row) * width + region.x0 as usize;
                kept[at..at + line.len()].copy_from_slice(line);
            }
        }
        part_time += started.elapsed().as_secs_f64() * 1000.0;
        area += region.width() * region.height();
        let wrong = kept.iter().zip(&full).filter(|(a, b)| a != b).count();
        if wrong > 0 {
            return Err(format!(
                "frame {step}: {wrong} pixels differ from a full redraw, damage was {region:?}"
            ));
        }
        drawn += 1;
        previous = Some(list);
    }
    let count = f64::from(drawn.max(1));
    println!(
        "{drawn} of {frames} frames drew, all equal to a full redraw. Full {:.2} ms, damaged only {:.2} ms, {:.1}% of the screen",
        full_time / count,
        part_time / count,
        area as f64 * 100.0 / count / (width * height).max(1) as f64
    );
    Ok(())
}

fn describe(list: &DrawList, width: u32, height: u32) -> String {
    use drawlist::Kind;
    let (mut rects, mut gradients, mut shadows, mut texts, mut images, mut layers, mut blurs) =
        (0, 0, 0, 0, 0, 0, 0);
    let (mut depth, mut deepest) = (0_i32, 0_i32);
    let mut area = 0.0_f64;
    let mut shadow_area = 0.0_f64;
    let mut layer_area = 0.0_f64;
    let mut stroked = 0;
    let mut rounded = 0;
    for item in &list.items {
        let rect_area = f64::from(item.rect[2].max(0.0)) * f64::from(item.rect[3].max(0.0));
        match item.kind {
            Kind::Rect => {
                rects += 1;
                area += rect_area;
                if item.flags & 2 != 0 {
                    gradients += 1;
                }
                if item.stroke_width > 0.0 {
                    stroked += 1;
                }
                if item.radii.iter().any(|radius| *radius > 0.5) {
                    rounded += 1;
                }
            }
            Kind::Shadow => {
                shadows += 1;
                let blur = f64::from(f32::from_bits(item.a));
                shadow_area +=
                    (f64::from(item.rect[2]) + 2.0 * blur) * (f64::from(item.rect[3]) + 2.0 * blur);
            }
            Kind::Text => texts += 1,
            Kind::Image => {
                images += 1;
                area += rect_area;
            }
            Kind::LayerBegin => {
                layers += 1;
                depth += 1;
                deepest = deepest.max(depth);
                layer_area += rect_area;
            }
            Kind::LayerEnd => depth -= 1,
            Kind::BackdropBlur => blurs += 1,
        }
    }
    let screen = f64::from(width) * f64::from(height);
    format!(
        "draw list {width}x{height}: {} items = {rects} rects ({rounded} rounded, {stroked} stroked, {gradients} gradients), {texts} text runs ({} glyphs), {images} images, {shadows} shadows, {blurs} backdrop blurs, {layers} layers (nest {deepest}), {} clips. Fill {:.1}x the screen, shadows {:.1}x, layers {:.1}x",
        list.items.len(),
        list.glyphs.len(),
        list.clips.len(),
        area / screen,
        shadow_area / screen,
        layer_area / screen,
    )
}

fn run_script(extensions: Rc<Vec<Box<dyn script::Extension>>>) -> Result<(), String> {
    let command: Vec<String> = std::env::args().skip(1).collect();
    if command.first().map(String::as_str) == Some("compile") {
        if command.len() != 3 {
            return Err("usage: clover compile <source-directory> <output-directory>".into());
        }
        return package::compile_luau_tree(
            std::path::Path::new(&command[1]),
            std::path::Path::new(&command[2]),
        );
    }

    let args = parse_args()?;
    if args.run {
        return script::exec(&args.script);
    }
    let fonts = Rc::new(RefCell::new(Fonts::default()));
    let images = Rc::new(RefCell::new(Images::default()));
    if args.bench.is_some() || args.snapshot.is_some() {
        let script = Script::load(&args.script, fonts.clone(), images.clone(), None, &[])?;
        if let Some(frames) = args.bench {
            return bench(&script, fonts, images, &args, frames);
        }
        if let Some(path) = &args.snapshot {
            return snapshot(&script, fonts, images, &args, path);
        }
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|err| err.to_string())?;
    run_window(args, extensions, fonts, images, event_loop)
}

#[cfg(target_os = "android")]
pub fn run_android(
    app: winit::platform::android::activity::AndroidApp,
    script: PathBuf,
    library: PathBuf,
    data: PathBuf,
    extensions: Vec<Box<dyn script::Extension>>,
) -> Result<(), String> {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let _ = platform::DATA_DIR.set(data);
    let _ = script::LIBRARY_DIR.set(library);
    let _ = ANDROID.set(app.clone());
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .with_android_app(app)
        .build()
        .map_err(|err| err.to_string())?;
    run_phone(script, extensions, event_loop)
}

#[cfg(target_os = "ios")]
pub fn run_ios(
    script: PathBuf,
    library: PathBuf,
    extensions: Vec<Box<dyn script::Extension>>,
) -> Result<(), String> {
    let _ = script::LIBRARY_DIR.set(library);
    chrome::register_scene_delegate();
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|err| err.to_string())?;
    run_phone(script, extensions, event_loop)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn run_phone(
    script: PathBuf,
    extensions: Vec<Box<dyn script::Extension>>,
    event_loop: EventLoop<UserEvent>,
) -> Result<(), String> {
    let args = Args {
        script,
        snapshot: None,
        software: false,
        size: (960, 640),
        scale: 1.0,
        time: 0.0,
        warmup: 0,
        replay: None,
        bench: None,
        run: false,
        watch: false,
    };
    run_window(args, Rc::new(extensions), Rc::default(), Rc::default(), event_loop)
}

fn run_window(
    args: Args,
    extensions: Rc<Vec<Box<dyn script::Extension>>>,
    fonts: Rc<RefCell<Fonts>>,
    images: Rc<RefCell<Images>>,
    event_loop: EventLoop<UserEvent>,
) -> Result<(), String> {
    let system = System::new(event_loop.create_proxy());
    let watch_paths = Arc::new(Mutex::new(HashSet::new()));
    let reload_store: script::ReloadStore = Rc::new(RefCell::new(HashMap::new()));
    let script = Script::load_with(
        &args.script,
        fonts.clone(),
        images.clone(),
        Some(system.clone()),
        &extensions,
        script::LoadOptions {
            watch_paths: args.watch.then(|| watch_paths.clone()),
            reload_store: Some(reload_store.clone()),
            reload_count: 0,
            watch_enabled: args.watch,
        },
    )?;
    let _watcher = if args.watch {
        eprintln!("[clover] watching {} for changes...", args.script.display());
        Some(watch::Watcher::spawn(
            watch_paths.clone(),
            event_loop.create_proxy(),
        ))
    } else {
        None
    };
    event_loop.set_control_flow(if script.on_demand {
        ControlFlow::Wait
    } else {
        ControlFlow::Poll
    });
    let mut app = App {
        script,
        script_path: args.script,
        watch_enabled: args.watch,
        watch_paths,
        _watcher,
        reload_store,
        reload_count: 0,
        runtime_error_logged: false,
        extensions,
        menus: menus::Menus::new(event_loop.create_proxy()),
        system,
        fonts,
        images,
        window: None,
        gpu: None,
        #[cfg(target_os = "android")]
        surface: None,
        #[cfg(any(target_os = "android", target_os = "ios"))]
        info: None,
        last: Instant::now(),
        started: Instant::now(),
        shown: None,
        pending: Vec::new(),
        modifiers: Modifiers::default(),
        buttons: 0,
        finger: None,
        pointer: None,
        ime_on: false,
        composing: false,
        last_text: None,
        last_drag: None,
        aspect: None,
        settle_redraws: 0,
        unshown: true,
        occluded: false,
        log_input: std::env::var_os("CLOVER_LOG_INPUT").is_some(),
        log_frames: std::env::var_os("CLOVER_LOG_FRAMES").is_some(),
        stats: FrameStats::default(),
        failed: false,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|err| err.to_string())?;
    if app.failed {
        return Err("stopped".into());
    }
    Ok(())
}

pub fn run(extensions: Vec<Box<dyn script::Extension>>) -> ExitCode {
    match run_script(Rc::new(extensions)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
