use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;
use tauri::AppHandle;

use crate::state::home_dir;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_jpeg: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenFolderResult {
    pub path: String,
    pub entries: Vec<FolderEntry>,
    pub item_count: usize,
    pub jpeg_count: usize,
}

fn io_error_message(err: io::Error, path: &Path) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => "Path not found".to_string(),
        io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        _ => format!("{}: {err}", path.display()),
    }
}

fn expand_user_path(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

fn is_jpeg_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

pub fn canonical_directory(path: &Path) -> Result<PathBuf, String> {
    let metadata = fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    if !metadata.is_dir() {
        return Err("Path is not a directory".to_string());
    }
    fs::canonicalize(path).or_else(|_| Ok(path.to_path_buf()))
}

pub fn list_directory(path: &Path) -> Result<Vec<FolderEntry>, String> {
    let mut entries = Vec::new();
    let reader = fs::read_dir(path).map_err(|err| io_error_message(err, path))?;
    for item in reader {
        let item = item.map_err(|err| io_error_message(err, path))?;
        let name = item.file_name().to_string_lossy().into_owned();
        if is_hidden_name(&name) {
            continue;
        }
        let entry_path = item.path();
        let file_type = item
            .file_type()
            .map_err(|err| io_error_message(err, &entry_path))?;
        let is_dir = file_type.is_dir();
        entries.push(FolderEntry {
            is_jpeg: !is_dir && is_jpeg_name(&name),
            is_dir,
            path: entry_path.to_string_lossy().into_owned(),
            name,
        });
    }

    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(entries)
}

pub fn open_folder_path(app: &AppHandle, raw_path: &str) -> Result<OpenFolderResult, String> {
    if raw_path.trim().is_empty() {
        return Err("Path not found".to_string());
    }
    let home = home_dir(app)?;
    let expanded = expand_user_path(raw_path, &home);
    let canonical = canonical_directory(&expanded)?;
    let entries = list_directory(&canonical)?;
    let jpeg_count = entries.iter().filter(|entry| entry.is_jpeg).count();
    Ok(OpenFolderResult {
        path: canonical.to_string_lossy().into_owned(),
        item_count: entries.len(),
        jpeg_count,
        entries,
    })
}
