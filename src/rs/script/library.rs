use std::{
    fs, io,
    path::{Path, PathBuf},
};

include!(concat!(env!("OUT_DIR"), "/library.rs"));

pub fn write_to(directory: &Path) -> io::Result<()> {
    for (name, contents) in FILES {
        let path = directory.join(name);
        if fs::read(&path).is_ok_and(|current| current == *contents) {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut partial = path.clone().into_os_string();
        partial.push(format!(".{}", std::process::id()));
        fs::write(&partial, contents)?;
        fs::rename(&partial, &path)?;
    }
    Ok(())
}

fn cache_dir() -> Option<PathBuf> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    if cfg!(target_os = "windows") {
        variable("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        variable("HOME").map(|home| home.join("Library/Caches"))
    } else {
        variable("XDG_CACHE_HOME").or_else(|| variable("HOME").map(|home| home.join(".cache")))
    }
}

pub fn unpack() -> io::Result<PathBuf> {
    let cache = cache_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there is no cache folder"))?;
    let directory = cache.join("clover").join(format!("luau-{HASH}"));
    write_to(&directory)?;
    Ok(directory)
}
