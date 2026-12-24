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
            Ok(_) => {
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
