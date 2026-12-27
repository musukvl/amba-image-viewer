//! In-memory folder snapshots for listings, photoshot groups, metadata, and GPS.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    folders::{self, FolderEntry},
    metadata::FileMetadata,
    photoshot::{self, Photoshot},
};

pub struct Directory {
    pub gps: Arc<crate::geo_cache::Files>,
    pub canonical: PathBuf,
    pub entries: Vec<FolderEntry>,
    pub shots: Vec<Photoshot>,
    pub cards: Vec<FolderEntry>,
    by_member: HashMap<PathBuf, usize>,
    pub names: photoshot::Names,
}

impl Directory {
    // Reading shared metadata does not grant ownership of the sidecar.
    // Avoid removing it while any JPEG outside the operation still uses it.
    pub fn sidecar_readers(&self) -> impl Iterator<Item = (&Path, &Path)> {
        self.entries.iter()
            .filter(|e| e.is_jpeg)
            .flat_map(move |e| {
                self.names.jpeg_metadata_sidecars(&e.native, self.shot_for_member(&e.native))
                    .into_iter()
                    .flatten()
                    .map(move |i| (self.entries[i].native.as_path(), e.native.as_path()))
            })
    }

    pub fn shot_for_member(&self, path: &Path) -> Option<&Photoshot> {
        self.by_member.get(path).map(|&index| &self.shots[index])
    }
}

struct FolderSnapshot {
    last_used: std::time::Instant,
    dir_modified: Option<std::time::SystemTime>,
    directory: Arc<Directory>,
    metadata: HashMap<PathBuf, (String, FileMetadata)>,
}

type CacheKey = (PathBuf, bool);

fn cache() -> &'static Mutex<HashMap<CacheKey, FolderSnapshot>> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, FolderSnapshot>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn modified_ms(metadata: &fs::Metadata) -> Option<i64> {
    metadata
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
}

fn file_stamp(path: &Path) -> String {
    if crate::storage::is_onedrive(path) {
        return crate::outcome::revision(path);
    }
    match fs::metadata(path) {
        Ok(metadata) => format!(
            "{}:{}:{}",
            folders::local_fs_ui_path(path),
            modified_ms(&metadata).unwrap_or(0),
            metadata.len()
        ),
        Err(_) => format!("{}:missing", folders::local_fs_ui_path(path)),
    }
}

pub fn shot_stamp(shot: &Photoshot) -> String {
    shot.members()
        .map(|m| file_stamp(&m.path))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn path_stamp(path: &Path) -> String {
    file_stamp(path)
}

fn canonical_folder(path: &Path) -> Result<PathBuf, String> {
    if crate::storage::is_onedrive(path) {
        return Ok(path.to_owned());
    }
    folders::canonical_directory(path)
}

// Never hold the cache lock while listing a folder, reading EXIF or resolving mounts.
// A change in one directory must not prevent a concurrent listing of a
// different directory from replacing its old snapshot.
fn listings() -> &'static Mutex<HashMap<PathBuf, Weak<AtomicBool>>> {
    static ACTIVE: OnceLock<Mutex<HashMap<PathBuf, Weak<AtomicBool>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn listing_token(path: &Path) -> Arc<AtomicBool> {
    let mut active = listings().lock().unwrap();
    if let Some(token) = active.get(path).and_then(Weak::upgrade) {
        return token;
    }
    active.retain(|_, token| token.strong_count() > 0);
    let token = Arc::new(AtomicBool::new(true));
    active.insert(path.to_owned(), Arc::downgrade(&token));
    token
}
// A folder can have two projections, with and without hidden entries.
const DIRECTORY_LIMIT: usize = 64;

pub fn snapshot(path: &Path, show_hidden: bool) -> Result<Arc<Directory>, String> {
    load_directory(path, show_hidden, false)
}

// File edits while another folder was watched can leave the directory mtime untouched.
// Revalidate the listing on open, while member lookups reuse the accepted projection.
pub fn open_directory(path: &Path, show_hidden: bool) -> Result<Arc<Directory>, String> {
    load_directory(path, show_hidden, true)
}

fn load_directory(
    path: &Path,
    show_hidden: bool,
    revalidate: bool,
) -> Result<Arc<Directory>, String> {
    let canonical = canonical_folder(path)?;
    let key = (canonical.clone(), show_hidden);
    let cloud = crate::storage::is_onedrive(&canonical);
    let dir_modified = if cloud {
        None
    } else {
        fs::metadata(&canonical).and_then(|m| m.modified()).ok()
    };
    let cached = |key: &CacheKey| {
        let mut guard = cache().lock().ok()?;
        let existing = guard.get_mut(key)?;
        (cloud || (dir_modified.is_some() && existing.dir_modified == dir_modified)).then(|| {
            existing.last_used = std::time::Instant::now();
            Arc::clone(&existing.directory)
        })
    };
    if !revalidate {
        if let Some(directory) = cached(&key) {
            return Ok(directory);
        }
    }

    let valid = listing_token(&canonical);
    // Listing already reads the attributes of hidden files. Keep the complete
    // index for operation previews without exposing hidden rows in the UI.
    #[cfg(target_os = "linux")]
    let entries = if cloud {
        crate::onedrive::list(&canonical)?
    } else {
        folders::list_directory(&canonical, true)?
    };
    #[cfg(not(target_os = "linux"))]
    let entries = folders::list_directory(&canonical, true)?;
    let full_key = (canonical.clone(), true);
    let full = indexed_directory(&canonical, entries, cached(&full_key), None);
    let directory = if show_hidden || !full.entries.iter().any(|e| e.is_hidden) {
        Arc::clone(&full)
    } else {
        let visible = full
            .entries
            .iter()
            .filter(|e| !e.is_hidden)
            .cloned()
            .collect();
        indexed_directory(&canonical, visible, cached(&key), Some(full.gps.clone()))
    };
    if let Ok(mut guard) = cache().lock() {
        // A watch event or a write may have invalidated this read while it was in flight.
        if valid.load(Ordering::Acquire) {
            full.gps.remember(&canonical);
            let mut store = |key: CacheKey, directory: &Arc<Directory>| {
                if guard
                    .get(&key)
                    .is_some_and(|old| Arc::ptr_eq(&old.directory, directory))
                {
                    return;
                }
                if guard.len() >= DIRECTORY_LIMIT && !guard.contains_key(&key) {
                    if let Some(old) = guard
                        .iter()
                        .min_by_key(|(_, entry)| entry.last_used)
                        .map(|(key, _)| key.clone())
                    {
                        guard.remove(&old);
                    }
                }
                guard.insert(
                    key,
                    FolderSnapshot {
                        last_used: std::time::Instant::now(),
                        dir_modified,
                        directory: Arc::clone(directory),
                        metadata: HashMap::new(),
                    },
                );
            };
            store(full_key, &full);
            if !show_hidden {
                store(key, &directory);
            }
        }
    }
    Ok(directory)
}

fn indexed_directory(
    path: &Path,
    entries: Vec<FolderEntry>,
    cached: Option<Arc<Directory>>,
    gps: Option<Arc<crate::geo_cache::Files>>,
) -> Arc<Directory> {
    if let Some(directory) = cached.filter(|d| {
        gps.as_ref().is_none_or(|files| Arc::ptr_eq(files, &d.gps)) && d.entries == entries
    }) {
        return directory;
    }
    let (shots, cards, names) = photoshot::project(&entries);
    let mut by_member = HashMap::new();
    for (index, shot) in shots.iter().enumerate() {
        for member in shot.members().chain(&shot.renderings) {
            by_member.entry(member.path.clone()).or_insert(index);
        }
    }
    Arc::new(Directory {
        gps: gps.unwrap_or_else(|| crate::geo_cache::Files::from_listing(path, &entries)),
        canonical: path.to_owned(),
        entries,
        shots,
        cards,
        by_member,
        names,
    })
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    let dir = snapshot(path.parent()?, true).ok()?;
    let member = dir.canonical.join(path.file_name()?);
    dir.shot_for_member(&member).cloned()
}

// Only preview reads may use the last listing. A transfer must still
// revalidate the current source, even if its preview is already cached.
#[cfg(target_os = "linux")]
pub(crate) fn listed_cloud_file(path: &Path) -> Option<FolderEntry> {
    let guard = cache().lock().ok()?;
    let dir = &guard.get(&(path.parent()?.to_owned(), true))?.directory;
    let index = dir.names.get(path.file_name()?, false)?;
    dir.entries.get(index).filter(|e| !e.is_dir && e.native == path).cloned()
}

pub fn cached_metadata(shot: &Photoshot, stamp: &str) -> Option<FileMetadata> {
    let parent = shot.path.parent()?;
    let canonical = canonical_folder(parent).ok()?;
    let guard = cache().lock().ok()?;
    let snapshot = guard.get(&(canonical, true))?;
    let (cached_stamp, metadata) = snapshot.metadata.get(&shot.path)?;
    if cached_stamp == stamp {
        Some(metadata.clone())
    } else {
        None
    }
}

pub fn store_metadata(shot: &Photoshot, stamp: String, metadata: &FileMetadata) {
    let Some(parent) = shot.path.parent() else {
        return;
    };
    let Ok(canonical) = canonical_folder(parent) else {
        return;
    };
    if let Ok(mut guard) = cache().lock() {
        if let Some(snapshot) = guard.get_mut(&(canonical, true)) {
            snapshot
                .metadata
                .insert(shot.path.clone(), (stamp, metadata.clone()));
        }
    }
}

pub fn invalidate(path: &Path) {
    let folder = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    let canonical = canonical_folder(folder).unwrap_or_else(|_| folder.to_owned());
    // GPS entries are keyed by the canonical directory, even when a write
    // used an alias. The file itself may already have been moved or deleted.
    if folder != path && let Some(name) = path.file_name() {
        crate::geo_cache::changed(&canonical.join(name));
    }
    if let Ok(mut guard) = cache().lock() {
        if let Some(token) = listings()
            .lock()
            .unwrap()
            .remove(&canonical)
            .and_then(|w| w.upgrade())
        {
            token.store(false, Ordering::Release);
        }
        guard.retain(|(cached, _), _| cached != &canonical);
    }
    crate::histogram::invalidate_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "set AMBA_BENCH_FOLDER to a mounted or local folder"]
    fn measure_opens() {
        let path = PathBuf::from(std::env::var_os("AMBA_BENCH_FOLDER").unwrap());
        for _ in 0..2 {
            folders::LISTINGS.with(|n| n.set(0));
            let start = std::time::Instant::now();
            let d = open_directory(&path, false).unwrap();
            eprintln!(
                "{} entries, {} cards, {:?}, {} listing(s)",
                d.entries.len(),
                d.cards.len(),
                start.elapsed(),
                folders::LISTINGS.with(|n| n.get())
            );
            assert_eq!(folders::LISTINGS.with(|n| n.get()), 1);
        }
    }

    #[test]
    fn one_enumeration_per_open() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..1000 {
            fs::write(dir.path().join(format!("{n}.jpg")), []).unwrap();
        }
        for name in [
            "raw.ARW",
            "raw.ARW.jpg",
            "raw.JPG",
            "raw.xmp",
            "raw.ARW.xmp",
            "0.jpg.xmp",
            "0.xmp",
            ".hidden.jpg",
        ] {
            fs::write(dir.path().join(name), []).unwrap();
        }
        for _ in 0..2 {
            folders::LISTINGS.with(|n| n.set(0));
            let start = std::time::Instant::now();
            let d = open_directory(dir.path(), false).unwrap();
            eprintln!(
                "open {:?} in {} listing(s)",
                start.elapsed(),
                folders::LISTINGS.with(|n| n.get())
            );
            assert_eq!(folders::LISTINGS.with(|n| n.get()), 1);
            assert_eq!(d.cards.len(), 1002);
            assert!(d.shots[0].sidecars[0].path.ends_with("0.jpg.xmp"));
        }
    }

    // APFS rejects invalid byte sequences in filenames.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn native_stems_never_alias_lossy_labels_or_case_collisions() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        for stem in [b'A', b'a', 254, 255] {
            for ext in ["ARW", "jpg", "xmp"] {
                let name = [vec![stem, b'.'], ext.as_bytes().to_vec()].concat();
                fs::write(dir.path().join(std::ffi::OsStr::from_bytes(&name)), []).unwrap();
            }
        }
        let d = open_directory(dir.path(), false).unwrap();
        let count = if dir.path().join("A.ARW").canonicalize().unwrap()
            == dir.path().join("a.ARW").canonicalize().unwrap()
        {
            3
        } else {
            4
        };
        assert_eq!(d.cards.len(), count);
        for shot in &d.shots {
            assert_eq!(shot.members().count(), 3);
            for m in shot.members() {
                assert_eq!(m.path.file_stem(), shot.path.file_stem());
                assert_eq!(folders::decode_ui_path(&folders::ui_path(&m.path)), m.path);
            }
        }
    }

    #[test]
    fn gps_invalidation_resolves_parent_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let child = dir.path().join("child");
        fs::create_dir(&child).unwrap();
        fs::write(dir.path().join("photo.jpg"), b"plain").unwrap();
        let listing = open_directory(dir.path(), false).unwrap();
        let photo = listing.canonical.join("photo.jpg");
        listing.gps.read(&photo);
        assert_eq!(listing.gps.peek(&photo), Some(None));
        invalidate(&child.join("..").join("photo.jpg"));
        assert_eq!(listing.gps.peek(&photo), None);
    }

    #[test]
    fn projections_and_members_follow_snapshot_invalidation() {
        let (_root, dir) = crate::test_dir();
        for name in ["a.arw", "a.jpg", "a-edit.jpg", "a.xmp"] {
            fs::write(dir.join(name), name).unwrap();
        }
        let first = snapshot(&dir, true).unwrap();
        assert_eq!(first.cards.len(), 2);
        for name in ["a.jpg", "a-edit.jpg", "a.xmp"] {
            assert_eq!(shot_for_path(&dir.join(name)).unwrap().name, "a");
        }
        let cached = snapshot(&dir, true).unwrap();
        assert_eq!(cached.cards, first.cards);
        fs::write(dir.join("a.jpg"), b"new jpeg").unwrap();
        let changed = open_directory(&dir, true).unwrap();
        assert_ne!(changed.cards, cached.cards);
        assert!(!Arc::ptr_eq(&first, &snapshot(&dir, false).unwrap()));
        fs::remove_file(dir.join("a.arw")).unwrap();
        invalidate(&dir);
        let fresh = snapshot(&dir, true).unwrap();
        assert!(!Arc::ptr_eq(&first, &fresh));
        assert_eq!(shot_for_path(&dir.join("a.xmp")).unwrap().name, "a.jpg");
    }
}
