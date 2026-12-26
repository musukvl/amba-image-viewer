//! GPS belongs to a physical file version. Folder listings and visibility
//! projections can change independently of that version.
use crate::{folders::FolderEntry, metadata::read_file_gps};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub type Coordinates = (f64, f64);
type Stamp = (u64, Option<i64>, Option<i64>);

struct FileGps {
    stamp: Stamp,
    dirty: AtomicBool,
    // Outer None means unread, Some(None) means successfully read without GPS.
    value: Mutex<Option<Option<Coordinates>>>,
}

impl FileGps {
    fn matches(&self, stamp: Stamp) -> bool {
        stamp.1.is_some() && self.stamp == stamp && !self.dirty.load(Ordering::Acquire)
    }

    fn read(&self, path: &Path) -> Option<Coordinates> {
        if self.dirty.load(Ordering::Acquire) {
            return read_file_gps(path).ok().flatten();
        }
        // Only concurrent readers of this exact file wait for one another.
        let mut value = self.value.lock().unwrap();
        if let Some(coords) = *value {
            return coords;
        }
        let coords = read_file_gps(path).ok()?;
        *value = Some(coords);
        coords
    }
}

pub struct Files(HashMap<PathBuf, Arc<FileGps>>);
const LIMIT: usize = 64;
static RECENT: Mutex<VecDeque<(PathBuf, Arc<Files>)>> = Mutex::new(VecDeque::new());

impl Files {
    pub fn from_listing(folder: &Path, entries: &[FolderEntry]) -> Arc<Self> {
        let previous = recent(folder);
        let files = entries
            .iter()
            .filter(|e| {
                !e.is_dir
                    && (e.is_jpeg
                        || e.is_arw
                        || e.native
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("xmp")))
            })
            .map(|e| {
                let stamp = (e.size, e.modified_ms, e.created_ms);
                let file = previous
                    .as_ref()
                    .and_then(|files| files.0.get(&e.native))
                    .filter(|file| file.matches(stamp))
                    .cloned()
                    .unwrap_or_else(|| {
                        Arc::new(FileGps {
                            stamp,
                            dirty: AtomicBool::new(false),
                            value: Mutex::new(None),
                        })
                    });
                (e.native.clone(), file)
            })
            .collect();
        Arc::new(Self(files))
    }

    pub fn remember(self: &Arc<Self>, folder: &Path) {
        let mut recent = RECENT.lock().unwrap();
        recent.retain(|(path, _)| path != folder);
        // Expanding the navigation tree also opens folders, often without photos.
        if !self.0.is_empty() {
            recent.push_front((folder.to_owned(), self.clone()));
            recent.truncate(LIMIT);
        }
    }

    // Returning markers with open_folder must never wait for disk I/O.
    pub fn peek(&self, path: &Path) -> Option<Option<Coordinates>> {
        let file = self.0.get(path)?;
        if file.dirty.load(Ordering::Acquire) {
            return None;
        }
        *file.value.try_lock().ok()?
    }

    pub fn read(&self, path: &Path) -> Option<Coordinates> {
        self.0.get(path)?.read(path)
    }
}

fn recent(folder: &Path) -> Option<Arc<Files>> {
    let mut recent = RECENT.lock().unwrap();
    let index = recent.iter().position(|(path, _)| path == folder)?;
    let entry = recent.remove(index)?;
    recent.push_front(entry);
    Some(recent.front()?.1.clone())
}

// The inspector may be invoked independently of a fresh folder listing.
pub fn inspect(path: &Path) -> Option<Coordinates> {
    if let Some(files) = path.parent().and_then(recent) {
        if let Some(file) = files.0.get(path) {
            let meta = std::fs::metadata(path).ok()?;
            let ms = crate::folders::system_time_ms;
            if file.matches((meta.len(), ms(meta.modified()), ms(meta.created()))) {
                return file.read(path);
            }
        }
    }
    read_file_gps(path).ok().flatten()
}

// A write can preserve both size and timestamp on coarse-grained filesystems.
pub fn changed(path: &Path) {
    if let Some(files) = path.parent().and_then(recent) {
        if let Some(file) = files.0.get(path) {
            file.dirty.store(true, Ordering::Release);
        }
    }
}
