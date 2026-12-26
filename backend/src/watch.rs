use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use notify::{Config, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};

use crate::folders::canonical_directory;

pub type WatchEmitter = Arc<dyn Fn(&str, String) + Send + Sync>;

struct WatchInner {
    watcher: Option<RecommendedWatcher>,
    current: Option<PathBuf>,
}

pub struct WatchState {
    inner: Mutex<WatchInner>,
}

impl Default for WatchState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(WatchInner {
                watcher: None,
                current: None,
            }),
        }
    }
}

fn lock_error() -> String {
    "Watch lock failed".to_string()
}

pub fn watch_folder(
    emit: WatchEmitter,
    state: &WatchState,
    path: PathBuf,
) -> Result<(), String> {
    let canonical = canonical_directory(&path)?;
    stop_watch(state)?;

    let watched = canonical.clone();
    let mut watcher = RecommendedWatcher::new(
        move |result: Result<notify::Event, notify::Error>| match result {
            Ok(event) => {
                for path in &event.paths {
                    crate::geo_cache::changed(path);
                }
                crate::folder_cache::invalidate(&watched);
                emit("folder-changed", watched.to_string_lossy().to_string());
            }
            Err(err) => {
                let message = {
                    let text = err.to_string();
                    if text.trim().is_empty() {
                        "Could not watch folder".to_string()
                    } else {
                        text
                    }
                };
                emit("folder-watch-error", message);
            }
        },
        Config::default().with_event_kinds(EventKindMask::CORE),
    )
    .map_err(|err| format!("Could not watch folder: {err}"))?;
    watcher
        .watch(&canonical, RecursiveMode::NonRecursive)
        .map_err(|err| format!("Could not watch folder: {err}"))?;

    let mut inner = state.inner.lock().map_err(|_| lock_error())?;
    inner.watcher = Some(watcher);
    inner.current = Some(canonical);
    Ok(())
}

pub fn stop_watch(state: &WatchState) -> Result<(), String> {
    let mut inner = state.inner.lock().map_err(|_| lock_error())?;
    if let (Some(mut watcher), Some(current)) = (inner.watcher.take(), inner.current.take()) {
        let _ = watcher.unwatch(&current);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
        thread,
        time::Duration,
    };

    #[test]
    fn reading_a_watched_folder_does_not_emit_folder_changed() {
        let dir = std::env::temp_dir().join("amba-watch-self-read");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let jpeg = dir.join("photo.jpg");
        fs::write(&jpeg, b"jpeg-bytes").unwrap();

        let changes = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&changes);
        let state = WatchState::default();
        watch_folder(
            Arc::new(move |event, _| {
                if event == "folder-changed" {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            }),
            &state,
            dir.clone(),
        )
        .unwrap();

        thread::sleep(Duration::from_millis(200));
        changes.store(0, Ordering::SeqCst);
        let _ = fs::read(&jpeg).unwrap();
        let _ = fs::read_dir(&dir).unwrap().count();
        thread::sleep(Duration::from_millis(400));
        assert_eq!(changes.load(Ordering::SeqCst), 0);

        fs::write(dir.join("photo2.jpg"), b"new-bytes").unwrap();
        let started = std::time::Instant::now();
        while changes.load(Ordering::SeqCst) == 0 && started.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(changes.load(Ordering::SeqCst) > 0);
        stop_watch(&state).unwrap();
    }
}
