//! In-memory folder snapshots for listings, photoshot groups, metadata, and GPS.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::{
    folders::{self, FolderEntry},
    metadata::{FileMetadata, GeoPoint},
    photoshot::{self, Photoshot},
};

pub struct Directory {
    pub canonical: PathBuf,
    pub entries: Vec<FolderEntry>,
    pub shots: Vec<Photoshot>,
    pub cards: Vec<FolderEntry>,
    by_member: HashMap<PathBuf, usize>,
    pub names: photoshot::Names,
}

impl Directory {
    pub fn shot_for_member(&self, path: &Path) -> Option<&Photoshot> {
        self.by_member.get(path).map(|&index| &self.shots[index])
    }
}

struct FolderSnapshot {
    dir_modified: Option<std::time::SystemTime>,
    directory: Arc<Directory>,
    metadata: HashMap<PathBuf, (String, FileMetadata)>,
    gps: HashMap<PathBuf, (String, Option<(f64, f64)>)>,
    geo_points: Option<(String, Vec<GeoPoint>)>,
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
    folders::canonical_directory(path)
}

// Never hold the cache lock while listing a folder, reading EXIF or resolving mounts.
static INVALIDATION: AtomicU64 = AtomicU64::new(0);
const DIRECTORY_LIMIT: usize = 32;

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
    let generation = INVALIDATION.load(Ordering::Acquire);
    let dir_modified = fs::metadata(&canonical).and_then(|m| m.modified()).ok();
    let cached = cache().lock().ok().and_then(|guard| {
        let existing = guard.get(&key)?;
        (dir_modified.is_some() && existing.dir_modified == dir_modified)
            .then(|| Arc::clone(&existing.directory))
    });
    if !revalidate {
        if let Some(directory) = &cached {
            return Ok(Arc::clone(directory));
        }
    }

    let entries = folders::list_directory(&canonical, show_hidden)?;
    if let Some(directory) = cached {
        if directory.entries == entries {
            return Ok(directory);
        }
    }
    let (shots, cards, names) = photoshot::project(&entries);
    let mut by_member = HashMap::new();
    for (index, shot) in shots.iter().enumerate() {
        for member in shot.members().chain(&shot.renderings) {
            by_member.entry(member.path.clone()).or_insert(index);
        }
    }
    let directory = Arc::new(Directory {
        canonical,
        entries,
        shots,
        cards,
        by_member,
        names,
    });
    if let Ok(mut guard) = cache().lock() {
        // A watch event or a write may have invalidated this read while it was in flight.
        if generation == INVALIDATION.load(Ordering::Acquire) {
            if guard.len() >= DIRECTORY_LIMIT && !guard.contains_key(&key) {
                if let Some(old) = guard.keys().next().cloned() {
                    guard.remove(&old);
                }
            }
            guard.insert(
                key,
                FolderSnapshot {
                    dir_modified,
                    directory: Arc::clone(&directory),
                    metadata: HashMap::new(),
                    gps: HashMap::new(),
                    geo_points: None,
                },
            );
        }
    }
    Ok(directory)
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    let dir = snapshot(path.parent()?, true).ok()?;
    let member = dir.canonical.join(path.file_name()?);
    dir.shot_for_member(&member).cloned()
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

pub fn cached_gps(path: &Path, stamp: &str) -> Option<Option<(f64, f64)>> {
    let parent = path.parent()?;
    let canonical = canonical_folder(parent).ok()?;
    let guard = cache().lock().ok()?;
    for show_hidden in [true, false] {
        if let Some(snapshot) = guard.get(&(canonical.clone(), show_hidden)) {
            if let Some((cached_stamp, value)) = snapshot.gps.get(path) {
                if cached_stamp == stamp {
                    return Some(*value);
                }
            }
        }
    }
    None
}

pub fn store_gps(path: &Path, stamp: &str, value: Option<(f64, f64)>) {
    let Some(parent) = path.parent() else {
        return;
    };
    let Ok(canonical) = canonical_folder(parent) else {
        return;
    };
    if let Ok(mut guard) = cache().lock() {
        for show_hidden in [true, false] {
            if let Some(snapshot) = guard.get_mut(&(canonical.clone(), show_hidden)) {
                snapshot
                    .gps
                    .insert(path.to_path_buf(), (stamp.to_string(), value));
            }
        }
    }
}

pub fn folder_stamp(directory: &Directory) -> Result<String, String> {
    let mut stamps = vec![];
    for member in directory.cards.iter().flat_map(|card| &card.members) {
        crate::workers::checkpoint()?;
        stamps.push(file_stamp(&folders::decode_ui_path(member)));
    }
    Ok(stamps.join("|"))
}

pub fn cached_geo_points(folder: &Path, show_hidden: bool, stamp: &str) -> Option<Vec<GeoPoint>> {
    let canonical = canonical_folder(folder).ok()?;
    let guard = cache().lock().ok()?;
    let snapshot = guard.get(&(canonical, show_hidden))?;
    let (cached_stamp, points) = snapshot.geo_points.as_ref()?;
    if cached_stamp == stamp {
        Some(points.clone())
    } else {
        None
    }
}

pub fn store_geo_points(folder: &Path, show_hidden: bool, stamp: String, points: &[GeoPoint]) {
    let Ok(canonical) = canonical_folder(folder) else {
        return;
    };
    if let Ok(mut guard) = cache().lock() {
        if let Some(snapshot) = guard.get_mut(&(canonical, show_hidden)) {
            snapshot.geo_points = Some((stamp, points.to_vec()));
        }
    }
}

pub fn invalidate(path: &Path) {
    let folder = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf())
    };
    let canonical = fs::canonicalize(&folder)
        .map(folders::simplify_path)
        .unwrap_or(folder);
    if let Ok(mut guard) = cache().lock() {
        INVALIDATION.fetch_add(1, Ordering::Release);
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
    fn projections_and_members_follow_snapshot_invalidation() {
        let dir = std::env::temp_dir().join("amba-snapshot-index");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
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
