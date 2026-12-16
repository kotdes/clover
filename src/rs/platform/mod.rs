pub mod a11y;
pub mod chrome;
pub mod menus;
pub mod system;

use std::{
    path::PathBuf,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use mlua::{Lua, Table};

#[cfg(target_os = "android")]
pub static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn escape_applescript(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

pub fn is_allowed_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.chars().any(char::is_control) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    (lower.starts_with("http://") && trimmed.len() > 7)
        || (lower.starts_with("https://") && trimmed.len() > 8)
        || (lower.starts_with("mailto:") && trimmed.len() > 7)
}

fn spawn_detached(mut cmd: std::process::Command) -> bool {
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

pub fn register_time(lua: &Lua, clover: &Table) -> mlua::Result<()> {
    static START: OnceLock<Instant> = OnceLock::new();
    let _ = START.get_or_init(Instant::now);
    let time = lua.create_table()?;
    time.set(
        "monotonic",
        lua.create_function(|_, ()| {
            let start = START.get_or_init(Instant::now);
            Ok(start.elapsed().as_secs_f64())
        })?,
    )?;
    time.set(
        "now",
        lua.create_function(|_, ()| {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64());
            Ok(secs)
        })?,
    )?;
    time.set(
        "nowMillis",
        lua.create_function(|_, ()| {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            Ok(ms)
        })?,
    )?;
    clover.set("time", time)
}

pub fn register_fs(lua: &Lua, clover: &Table) -> mlua::Result<()> {
    let fs = lua.create_table()?;
    fs.set(
        "read",
        lua.create_function(|_, path: String| Ok(std::fs::read_to_string(path).ok()))?,
    )?;
    fs.set(
        "readBytes",
        lua.create_function(|lua, path: String| match std::fs::read(path) {
            Ok(bytes) => Ok(Some(lua.create_buffer(bytes)?)),
            Err(_) => Ok(None),
        })?,
    )?;
    fs.set(
        "write",
        lua.create_function(|_, (path, text): (String, String)| {
            Ok(std::fs::write(path, text).is_ok())
        })?,
    )?;
    fs.set(
        "exists",
        lua.create_function(|_, path: String| Ok(std::path::Path::new(&path).exists()))?,
    )?;
    fs.set(
        "isDir",
        lua.create_function(|_, path: String| Ok(std::path::Path::new(&path).is_dir()))?,
    )?;
    fs.set(
        "list",
        lua.create_function(|lua, path: String| {
            let Ok(entries) = std::fs::read_dir(path) else {
                return Ok(None);
            };
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            let tbl = lua.create_table()?;
            for (i, name) in names.into_iter().enumerate() {
                tbl.set(i + 1, name)?;
            }
            Ok(Some(tbl))
        })?,
    )?;
    fs.set(
        "mkdir",
        lua.create_function(|_, path: String| Ok(std::fs::create_dir_all(path).is_ok()))?,
    )?;
    fs.set(
        "remove",
        lua.create_function(|_, path: String| {
            let p = std::path::Path::new(&path);
            if p.is_dir() {
                Ok(std::fs::remove_dir(p).is_ok())
            } else {
                Ok(std::fs::remove_file(p).is_ok())
            }
        })?,
    )?;
    fs.set(
        "stat",
        lua.create_function(|lua, path: String| {
            let Ok(meta) = std::fs::metadata(path) else {
                return Ok(None);
            };
            let t = lua.create_table()?;
            t.set("Size", meta.len())?;
            t.set("IsDir", meta.is_dir())?;
            let modified = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64());
            t.set("Modified", modified)?;
            Ok(Some(t))
        })?,
    )?;
    clover.set("fs", fs)
}

fn toml_to_lua(lua: &Lua, value: &toml::Value) -> mlua::Result<mlua::Value> {
    Ok(match value {
        toml::Value::String(text) => mlua::Value::String(lua.create_string(text)?),
        toml::Value::Integer(number) => mlua::Value::Integer(*number),
        toml::Value::Float(number) => mlua::Value::Number(*number),
        toml::Value::Boolean(flag) => mlua::Value::Boolean(*flag),
        toml::Value::Array(items) => {
            let table = lua.create_table()?;
            for item in items {
                table.push(toml_to_lua(lua, item)?)?;
            }
            mlua::Value::Table(table)
        }
        toml::Value::Table(entries) => {
            let table = lua.create_table()?;
            for (key, item) in entries {
                table.set(key.as_str(), toml_to_lua(lua, item)?)?;
            }
            mlua::Value::Table(table)
        }
        toml::Value::Datetime(date) => mlua::Value::String(lua.create_string(date.to_string())?),
    })
}

fn is_safe_segment(segment: &str) -> bool {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains(['/', '\\', '\0', ':'])
    {
        return false;
    }
    let mut components = std::path::Path::new(segment).components();
    matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

pub fn storage_path(app: &str, name: &str) -> Option<PathBuf> {
    if !is_safe_segment(app) || !is_safe_segment(name) {
        return None;
    }
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    #[cfg(target_os = "android")]
    let base = DATA_DIR.get()?.clone();
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    let base = {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if cfg!(any(target_os = "macos", target_os = "ios")) {
            home.join("Library/Application Support")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"))
        }
    };
    Some(base.join(app).join(name))
}

pub fn register(lua: &Lua, clover: &Table) -> mlua::Result<()> {
    let storage = lua.create_table()?;
    storage.set(
        "read",
        lua.create_function(|_, (app, name): (String, String)| {
            Ok(storage_path(&app, &name).and_then(|path| std::fs::read_to_string(path).ok()))
        })?,
    )?;
    storage.set(
        "write",
        lua.create_function(|_, (app, name, text): (String, String, String)| {
            let Some(path) = storage_path(&app, &name) else {
                return Ok(false);
            };
            let Some(directory) = path.parent() else {
                return Ok(false);
            };
            if std::fs::create_dir_all(directory).is_err() {
                return Ok(false);
            }
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("storage");
            let temporary = directory.join(format!(".{fname}.{}.{seq}.tmp", std::process::id()));
            if std::fs::write(&temporary, text).is_err() {
                return Ok(false);
            }
            if std::fs::rename(&temporary, &path).is_err() {
                let _ = std::fs::remove_file(&temporary);
                return Ok(false);
            }
            Ok(true)
        })?,
    )?;
    storage.set(
        "readToml",
        lua.create_function(|lua, (app, name): (String, String)| {
            let Some(text) =
                storage_path(&app, &name).and_then(|path| std::fs::read_to_string(path).ok())
            else {
                return Ok(mlua::Value::Nil);
            };
            match text.parse::<toml::Table>() {
                Ok(table) => toml_to_lua(lua, &toml::Value::Table(table)),
                Err(_) => Ok(mlua::Value::Nil),
            }
        })?,
    )?;
    storage.set(
        "path",
        lua.create_function(|_, (app, name): (String, String)| {
            Ok(storage_path(&app, &name).map(|path| path.display().to_string()))
        })?,
    )?;
    let shell = lua.create_table()?;
    shell.set(
        "reveal",
        lua.create_function(|_, path: String| {
            #[cfg(target_os = "macos")]
            {
                let mut cmd = std::process::Command::new("open");
                cmd.args(["-R", "--"]).arg(&path);
                let _ = spawn_detached(cmd);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = path;
            Ok(())
        })?,
    )?;
    shell.set(
        "openFile",
        lua.create_function(|_, path: String| {
            #[cfg(target_os = "macos")]
            let ok = {
                let mut cmd = std::process::Command::new("open");
                cmd.arg("--").arg(&path);
                spawn_detached(cmd)
            };
            #[cfg(target_os = "linux")]
            let ok = {
                let safe = if path.starts_with('-') {
                    format!("./{path}")
                } else {
                    path
                };
                let mut cmd = std::process::Command::new("xdg-open");
                cmd.arg(&safe);
                spawn_detached(cmd)
            };
            #[cfg(target_os = "windows")]
            let ok = {
                let mut cmd = std::process::Command::new("rundll32.exe");
                cmd.args(["url.dll,FileProtocolHandler", &path]);
                spawn_detached(cmd)
            };
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let ok = {
                let _ = path;
                false
            };
            Ok(ok)
        })?,
    )?;
    shell.set(
        "openUrl",
        lua.create_function(|_, url: String| {
            if !is_allowed_url(&url) {
                return Ok(false);
            }
            let trimmed = url.trim();
            #[cfg(target_os = "macos")]
            let ok = {
                let mut cmd = std::process::Command::new("open");
                cmd.args(["-u", trimmed]);
                spawn_detached(cmd)
            };
            #[cfg(target_os = "linux")]
            let ok = {
                let mut cmd = std::process::Command::new("xdg-open");
                cmd.arg(trimmed);
                spawn_detached(cmd)
            };
            #[cfg(target_os = "windows")]
            let ok = {
                let mut cmd = std::process::Command::new("rundll32.exe");
                cmd.args(["url.dll,FileProtocolHandler", trimmed]);
                spawn_detached(cmd)
            };
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let ok = {
                let _ = trimmed;
                false
            };
            Ok(ok)
        })?,
    )?;
    if let Ok(system) = clover.get::<Table>("system") {
        system.set(
            "notify",
            lua.create_function(|_, options: Table| {
                let title = options.get::<Option<String>>("Title")?.unwrap_or_default();
                let body = options.get::<Option<String>>("Body")?.unwrap_or_default();
                let subtitle = options.get::<Option<String>>("Subtitle")?;
                #[cfg(target_os = "macos")]
                {
                    let mut script = format!(
                        "display notification \"{}\" with title \"{}\"",
                        escape_applescript(&body),
                        escape_applescript(&title)
                    );
                    if let Some(sub) = subtitle {
                        script.push_str(&format!(" subtitle \"{}\"", escape_applescript(&sub)));
                    }
                    let mut cmd = std::process::Command::new("osascript");
                    cmd.arg("-e").arg(script);
                    Ok(spawn_detached(cmd))
                }
                #[cfg(target_os = "linux")]
                {
                    let _ = subtitle;
                    let mut cmd = std::process::Command::new("notify-send");
                    cmd.arg("--").arg(&title).arg(&body);
                    Ok(spawn_detached(cmd))
                }
                #[cfg(not(any(target_os = "macos", target_os = "linux")))]
                {
                    let _ = (title, body, subtitle);
                    Ok(false)
                }
            })?,
        )?;
    }
    clover.set("shell", shell)?;
    clover.set("storage", storage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applescript_escaping_handles_quotes_and_newlines() {
        assert_eq!(escape_applescript("a\"b\\c\nd"), "a\\\"b\\\\c d");
    }

    #[test]
    fn url_allowlist_checks_scheme() {
        assert!(is_allowed_url("https://example.com"));
        assert!(is_allowed_url("http://localhost:3000"));
        assert!(is_allowed_url("mailto:hi@example.com"));
        assert!(!is_allowed_url("file:///etc/passwd"));
        assert!(!is_allowed_url("https://example.com\ncalc"));
        assert!(storage_path("..", "prefs").is_none());
        assert!(storage_path(".", "prefs").is_none());
        assert!(storage_path("app", "..").is_none());
        assert!(storage_path("app", "a\\b").is_none());
        assert!(storage_path("app", "C:foo").is_none());
        assert!(storage_path("app", "a\0b").is_none());
        assert!(!is_allowed_url("javascript:alert(1)"));
    }
}
