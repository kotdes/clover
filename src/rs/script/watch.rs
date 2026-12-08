use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

use winit::event_loop::EventLoopProxy;

use crate::system::UserEvent;

pub struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn scan_changes(
    paths: &HashSet<PathBuf>,
    known: &mut HashMap<PathBuf, Option<SystemTime>>,
) -> bool {
    let mut changed = false;
    for path in paths {
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        match known.get_mut(path) {
            Some(prev) => {
                if *prev != mtime {
                    *prev = mtime;
                    changed = true;
                }
            }
            None => {
                known.insert(path.clone(), mtime);
            }
        }
    }
    changed
}

impl Watcher {
    pub fn spawn(paths: Arc<Mutex<HashSet<PathBuf>>>, proxy: EventLoopProxy<UserEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let mut known: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
            if let Ok(guard) = paths.lock() {
                scan_changes(&guard, &mut known);
            }
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(180));
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let changed = paths
                    .lock()
                    .map(|guard| scan_changes(&guard, &mut known))
                    .unwrap_or(false);
                if changed {
                    std::thread::sleep(Duration::from_millis(60));
                    if let Ok(guard) = paths.lock() {
                        scan_changes(&guard, &mut known);
                    }
                    let _ = proxy.send_event(UserEvent::Reload);
                }
            }
        });
        Self { stop }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_changes_ignores_initial_and_detects_modification() {
        let dir = std::env::temp_dir().join("clover-watch-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("main.luau");
        std::fs::write(&file, "return 1").unwrap();

        let mut paths = HashSet::new();
        paths.insert(file.clone());
        let mut known = HashMap::new();

        assert!(!scan_changes(&paths, &mut known));
        assert!(!scan_changes(&paths, &mut known));

        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&file, "return 2").unwrap();
        assert!(scan_changes(&paths, &mut known));
        assert!(!scan_changes(&paths, &mut known));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
