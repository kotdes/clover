use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};

use mlua::{Lua, Table};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use winit::{event_loop::EventLoopProxy, window::Window};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct HostEvent {
    pub name: String,
    pub id: u64,
    pub text: Option<String>,
    pub items: Vec<String>,
    pub flag: Option<bool>,
}

#[derive(Debug)]
pub enum UserEvent {
    Host(HostEvent),
    Poll,
    Reload,
}

struct Wakeup(EventLoopProxy<UserEvent>);

impl Wake for Wakeup {
    fn wake(self: Arc<Self>) {
        let _ = self.0.send_event(UserEvent::Poll);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let _ = self.0.send_event(UserEvent::Poll);
    }
}

type Task = Pin<Box<dyn Future<Output = HostEvent>>>;

pub type PendingDecodedImages =
    Arc<std::sync::Mutex<Vec<(u32, Result<crate::images::DecodedImage, String>)>>>;

#[derive(Clone)]
pub struct System {
    proxy: EventLoopProxy<UserEvent>,
    window: Rc<RefCell<Option<Arc<Window>>>>,
    tasks: Rc<RefCell<Vec<Task>>>,
    next: Rc<Cell<u64>>,
    pending_images: PendingDecodedImages,
}

impl System {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self {
            proxy,
            window: Rc::new(RefCell::new(None)),
            tasks: Rc::new(RefCell::new(Vec::new())),
            next: Rc::new(Cell::new(1)),
            pending_images: Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    pub fn pending_images_handle(&self) -> PendingDecodedImages {
        self.pending_images.clone()
    }

    pub fn take_decoded_images(&self) -> Vec<(u32, Result<crate::images::DecodedImage, String>)> {
        self.pending_images
            .lock()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default()
    }

    pub fn proxy(&self) -> EventLoopProxy<UserEvent> {
        self.proxy.clone()
    }

    pub fn set_window(&self, window: Arc<Window>) {
        *self.window.borrow_mut() = Some(window);
    }

    pub fn poll(&self) -> Vec<HostEvent> {
        let waker = Waker::from(Arc::new(Wakeup(self.proxy.clone())));
        let mut context = Context::from_waker(&waker);
        let mut done = Vec::new();
        let mut tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        tasks.retain_mut(|task| match task.as_mut().poll(&mut context) {
            Poll::Ready(event) => {
                done.push(event);
                false
            }
            Poll::Pending => true,
        });
        let mut slot = self.tasks.borrow_mut();
        tasks.append(&mut slot);
        *slot = tasks;
        done
    }

    fn spawn(&self, task: Task) {
        self.tasks.borrow_mut().push(task);
        let _ = self.proxy.send_event(UserEvent::Poll);
    }

    fn id(&self) -> u64 {
        let id = self.next.get();
        self.next.set(id + 1);
        id
    }

    fn parent(&self) -> Option<Arc<Window>> {
        self.window.borrow().clone()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn paths_event(id: u64, paths: Option<Vec<std::path::PathBuf>>) -> HostEvent {
    HostEvent {
        name: "Dialog".into(),
        id,
        flag: Some(paths.is_some()),
        items: paths
            .unwrap_or_default()
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        ..HostEvent::default()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn file_dialog(options: &Table, parent: Option<&Arc<Window>>) -> mlua::Result<AsyncFileDialog> {
    let mut dialog = AsyncFileDialog::new();
    if let Some(title) = options.get::<Option<String>>("Title")? {
        dialog = dialog.set_title(title);
    }
    if let Some(directory) = options.get::<Option<String>>("Directory")? {
        dialog = dialog.set_directory(directory);
    }
    if let Some(name) = options.get::<Option<String>>("FileName")? {
        dialog = dialog.set_file_name(name);
    }
    if let Some(filters) = options.get::<Option<Table>>("Filters")? {
        for filter in filters.sequence_values::<Table>() {
            let filter = filter?;
            let name: String = filter.get("Name")?;
            let extensions: Vec<String> = filter
                .get::<Table>("Extensions")?
                .sequence_values::<String>()
                .collect::<mlua::Result<_>>()?;
            dialog = dialog.add_filter(name, &extensions);
        }
    }
    if let Some(parent) = parent {
        dialog = dialog.set_parent(parent.as_ref());
    }
    Ok(dialog)
}

#[cfg(target_os = "macos")]
fn global_pointer() -> Option<(f64, f64)> {
    use objc2_app_kit::{NSEvent, NSScreen};
    use objc2_foundation::MainThreadMarker;
    let marker = MainThreadMarker::new()?;
    let location = NSEvent::mouseLocation();
    let screens = NSScreen::screens(marker);
    let primary = screens.firstObject()?;
    Some((location.x, primary.frame().size.height - location.y))
}

#[cfg(not(target_os = "macos"))]
fn global_pointer() -> Option<(f64, f64)> {
    None
}

pub fn register(lua: &Lua, clover: &Table, system: &System) -> mlua::Result<()> {
    if let Ok(window) = clover.get::<Table>("window") {
        let host = system.clone();
        window.set(
            "pointer",
            lua.create_function(move |_, ()| {
                let Some(window) = host.parent() else {
                    return Ok((None, None));
                };
                let Some((x, y)) = global_pointer() else {
                    return Ok((None, None));
                };
                let Ok(origin) = window.inner_position() else {
                    return Ok((None, None));
                };
                let scale = window.scale_factor();
                Ok((
                    Some(x - f64::from(origin.x) / scale),
                    Some(y - f64::from(origin.y) / scale),
                ))
            })?,
        )?;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    register_dialogs(lua, clover, system)?;

    if std::env::var_os("CLOVER_TEST_HOST").is_some() {
        let proxy = system.proxy.clone();
        let host = system.clone();
        let test = lua.create_table()?;
        test.set(
            "echo",
            lua.create_function(move |_, (text, milliseconds): (String, u64)| {
                let proxy = proxy.clone();
                let id = host.id();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(milliseconds));
                    let _ = proxy.send_event(UserEvent::Host(HostEvent {
                        name: "Echo".into(),
                        id,
                        text: Some(text),
                        ..HostEvent::default()
                    }));
                });
                Ok(id)
            })?,
        )?;
        clover.set("testHost", test)?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn register_dialogs(lua: &Lua, clover: &Table, system: &System) -> mlua::Result<()> {
    let dialogs = lua.create_table()?;

    let host = system.clone();
    dialogs.set(
        "openFile",
        lua.create_function(move |lua, options: Option<Table>| {
            let options = match options {
                Some(options) => options,
                None => lua.create_table()?,
            };
            let id = host.id();
            let multiple = options.get::<Option<bool>>("Multiple")?.unwrap_or(false);
            let folders = options.get::<Option<bool>>("Folders")?.unwrap_or(false);
            let dialog = file_dialog(&options, host.parent().as_ref())?;
            host.spawn(Box::pin(async move {
                let paths =
                    if folders {
                        dialog.pick_files_or_folders().await.map(|files| {
                            files.iter().map(|file| file.path().to_path_buf()).collect()
                        })
                    } else if multiple {
                        dialog.pick_files().await.map(|files| {
                            files.iter().map(|file| file.path().to_path_buf()).collect()
                        })
                    } else {
                        dialog
                            .pick_file()
                            .await
                            .map(|file| vec![file.path().to_path_buf()])
                    };
                paths_event(id, paths)
            }));
            Ok(id)
        })?,
    )?;

    let host = system.clone();
    dialogs.set(
        "openFolder",
        lua.create_function(move |lua, options: Option<Table>| {
            let options = match options {
                Some(options) => options,
                None => lua.create_table()?,
            };
            let id = host.id();
            let dialog = file_dialog(&options, host.parent().as_ref())?;
            host.spawn(Box::pin(async move {
                let paths = dialog
                    .pick_folder()
                    .await
                    .map(|folder| vec![folder.path().to_path_buf()]);
                paths_event(id, paths)
            }));
            Ok(id)
        })?,
    )?;

    let host = system.clone();
    dialogs.set(
        "saveFile",
        lua.create_function(move |lua, options: Option<Table>| {
            let options = match options {
                Some(options) => options,
                None => lua.create_table()?,
            };
            let id = host.id();
            let dialog = file_dialog(&options, host.parent().as_ref())?;
            host.spawn(Box::pin(async move {
                let paths = dialog
                    .save_file()
                    .await
                    .map(|file| vec![file.path().to_path_buf()]);
                paths_event(id, paths)
            }));
            Ok(id)
        })?,
    )?;

    let host = system.clone();
    dialogs.set(
        "message",
        lua.create_function(move |_, options: Table| {
            let id = host.id();
            let mut dialog = AsyncMessageDialog::new();
            if let Some(title) = options.get::<Option<String>>("Title")? {
                dialog = dialog.set_title(title);
            }
            if let Some(message) = options.get::<Option<String>>("Message")? {
                dialog = dialog.set_description(message);
            }
            let buttons = options.get::<Option<String>>("Buttons")?;
            dialog = dialog.set_buttons(match buttons.as_deref() {
                None | Some("Ok") => MessageButtons::Ok,
                Some("OkCancel") => MessageButtons::OkCancel,
                Some("YesNo") => MessageButtons::YesNo,
                Some("YesNoCancel") => MessageButtons::YesNoCancel,
                Some(other) => {
                    return Err(mlua::Error::runtime(format!(
                        "there are no buttons named \"{other}\". Use Ok, OkCancel, YesNo or YesNoCancel"
                    )));
                }
            });
            let level = options.get::<Option<String>>("Level")?;
            dialog = dialog.set_level(match level.as_deref() {
                Some("Warning") => MessageLevel::Warning,
                Some("Error") => MessageLevel::Error,
                _ => MessageLevel::Info,
            });
            if let Some(parent) = host.parent() {
                dialog = dialog.set_parent(parent.as_ref());
            }
            host.spawn(Box::pin(async move {
                let result = dialog.show().await;
                HostEvent {
                    name: "Dialog".into(),
                    id,
                    flag: Some(true),
                    text: Some(
                        match result {
                            MessageDialogResult::Yes => "Yes",
                            MessageDialogResult::No => "No",
                            MessageDialogResult::Ok => "Ok",
                            MessageDialogResult::Cancel => "Cancel",
                            MessageDialogResult::Custom(_) => "Custom",
                        }
                        .to_string(),
                    ),
                    ..HostEvent::default()
                }
            }));
            Ok(id)
        })?,
    )?;

    clover.set("dialogs", dialogs)?;
    Ok(())
}
