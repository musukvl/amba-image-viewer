//! In-memory folder snapshots for listings, photoshot groups, metadata, and GPS.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use crate::{
    folders::{self, FolderEntry},
    metadata::{FileMetadata, GeoPoint},
    photoshot::{self, Photoshot},
};

#[derive(Clone)]
struct FolderSnapshot {
    dir_modified_ms: Option<i64>,
    entries: Vec<FolderEntry>,
    shots: Vec<Photoshot>,
    metadata: HashMap<PathBuf, (String, FileMetadata)>,
    gps: HashMap<PathBuf, (String, Option<(f64, f64)>)>,
    geo_points: Option<(String, Vec<GeoPoint>)>,
}

type CacheKey = (PathBuf, bool);

fn cache() -> &'static Mutex<HashMap<CacheKey, FolderSnapshot>> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, FolderSnapshot>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn modified_ms(path: &Path) -> Option<i64> {
    fs::metadata(path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
}

fn file_stamp(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(metadata) => format!(
            "{}:{}:{}",
            path.to_string_lossy(),
            modified_ms(path).unwrap_or(0),
            metadata.len()
        ),
        Err(_) => format!("{}:missing", path.to_string_lossy()),
    }
}

pub fn shot_stamp(shot: &Photoshot) -> String {
    let mut parts = vec![file_stamp(&shot.path)];
    if let Some(arw) = shot.arw.as_ref() {
        parts.push(file_stamp(&arw.path));
    }
    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        parts.push(file_stamp(&jpeg.path));
    }
    for sidecar in &shot.sidecars {
        parts.push(file_stamp(&sidecar.path));
    }
    parts.join("|")
}

pub fn path_stamp(path: &Path) -> String {
    file_stamp(path)
}

fn canonical_folder(path: &Path) -> Result<PathBuf, String> {
    folders::canonical_directory(path)
}

pub fn snapshot(
    path: &Path,
    show_hidden: bool,
) -> Result<(PathBuf, Vec<FolderEntry>, Vec<Photoshot>), String> {
    let canonical = canonical_folder(path)?;
    let stamp = modified_ms(&canonical);
    if let Ok(guard) = cache().lock() {
        if let Some(existing) = guard.get(&(canonical.clone(), show_hidden)) {
            if existing.dir_modified_ms == stamp {
                return Ok((
                    canonical,
                    existing.entries.clone(),
                    existing.shots.clone(),
                ));
            }
        }
    }

    let entries = folders::list_directory(&canonical, show_hidden)?;
    let shots = photoshot::group_folder(&canonical, &entries);
    let snapshot = FolderSnapshot {
        dir_modified_ms: stamp,
        entries: entries.clone(),
        shots: shots.clone(),
        metadata: HashMap::new(),
        gps: HashMap::new(),
        geo_points: None,
    };
    if let Ok(mut guard) = cache().lock() {
        guard.insert((canonical.clone(), show_hidden), snapshot);
    }
    Ok((canonical, entries, shots))
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    let parent = path.parent()?;
    let (_canonical, _entries, shots) = snapshot(parent, true).ok()?;
    let wanted = folders::simplify_path(path.to_path_buf());
    shots.into_iter().find(|shot| {
        photoshot::shot_matches_path(shot, &wanted) || photoshot::shot_matches_path(shot, path)
    })
}

pub fn cached_metadata(shot: &Photoshot) -> Option<FileMetadata> {
    let parent = shot.path.parent()?;
    let canonical = canonical_folder(parent).ok()?;
    let stamp = shot_stamp(shot);
    let guard = cache().lock().ok()?;
    let snapshot = guard.get(&(canonical, true))?;
    let (cached_stamp, metadata) = snapshot.metadata.get(&shot.path)?;
    if cached_stamp == &stamp {
        Some(metadata.clone())
    } else {
        None
    }
}

pub fn store_metadata(shot: &Photoshot, metadata: &FileMetadata) {
    let Some(parent) = shot.path.parent() else {
        return;
    };
    let Ok(canonical) = canonical_folder(parent) else {
        return;
    };
    let stamp = shot_stamp(shot);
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

fn folder_stamp(canonical: &Path, shots: &[Photoshot]) -> String {
    let mut parts = vec![format!(
        "{}:{}",
        canonical.to_string_lossy(),
        modified_ms(canonical).unwrap_or(0)
    )];
    for shot in shots {
        parts.push(shot_stamp(shot));
    }
    parts.join("|")
}

pub fn cached_geo_points(
    folder: &Path,
    show_hidden: bool,
    shots: &[Photoshot],
) -> Option<Vec<GeoPoint>> {
    let canonical = canonical_folder(folder).ok()?;
    let stamp = folder_stamp(&canonical, shots);
    let guard = cache().lock().ok()?;
    let snapshot = guard.get(&(canonical, show_hidden))?;
    let (cached_stamp, points) = snapshot.geo_points.as_ref()?;
    if cached_stamp == &stamp {
        Some(points.clone())
    } else {
        None
    }
}

pub fn store_geo_points(
    folder: &Path,
    show_hidden: bool,
    shots: &[Photoshot],
    points: &[GeoPoint],
) {
    let Ok(canonical) = canonical_folder(folder) else {
        return;
    };
    let stamp = folder_stamp(&canonical, shots);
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
        guard.retain(|(cached, _), _| cached != &canonical);
    }
    crate::histogram::invalidate_all();
}
