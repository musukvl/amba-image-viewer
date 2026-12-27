use crate::folders::ui_path;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub path: String,
    pub revision: String,
}

impl Review {
    pub fn new(path: &Path) -> Self {
        Self {
            path: ui_path(path),
            revision: revision(path),
        }
    }
}

pub fn revision(path: &Path) -> String {
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(path) {
        return crate::onedrive::info(path)
            .map(|item| {
                format!(
                    "onedrive:{}:{:?}:{}",
                    item.is_dir, item.modified_ms, item.size
                )
            })
            .unwrap_or_else(|_| "Unavailable".into());
    }
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return format!("{:?}", e.kind()),
    };
    metadata_revision(&m)
}

fn metadata_revision(m: &fs::Metadata) -> String {
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        (m.dev(), m.ino())
    };
    #[cfg(not(unix))]
    let id = m.created().ok();
    format!(
        "{id:?}/{:?}/{:?}/{}",
        m.file_type(),
        m.modified().ok(),
        m.len()
    )
}

// A directory mtime does not reflect edits to existing descendants. Keep
// replacement reviews compact and independent of the backup root's name.
pub fn replacement_revision(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    if crate::storage::is_onedrive(path) {
        let stamp = revision(path);
        if stamp.starts_with("onedrive:false:") {
            return Ok(stamp);
        }
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    let root = fs::symlink_metadata(path)?;
    if !root.is_dir() {
        return Ok(metadata_revision(&root));
    }
    let mut digest = Sha256::new();
    let mut pending = vec![(path.to_owned(), root)];
    while let Some((entry, meta)) = pending.pop() {
        let rel = entry
            .strip_prefix(path)
            .unwrap()
            .as_os_str()
            .as_encoded_bytes();
        let stamp = metadata_revision(&meta);
        for bytes in [rel, stamp.as_bytes()] {
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        }
        // Never follow a symlink into an unrelated tree.
        if meta.is_dir() {
            let mut children = fs::read_dir(&entry)?
                .map(|child| child.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            children.sort_unstable();
            for child in children {
                let info = fs::symlink_metadata(&child)?;
                pending.push((child, info));
            }
        }
    }
    Ok(format!("tree:{:02x?}", digest.finalize().as_slice()))
}

pub fn matches_revision(path: &Path, expected: &str) -> bool {
    if expected.starts_with("tree:") {
        replacement_revision(path).is_ok_and(|current| current == expected)
    } else {
        revision(path) == expected
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub path: String,
    pub destination: Option<String>,
    pub status: Status,
    pub step: &'static str,
    pub code: Option<&'static str>,
    pub error: Option<String>,
    pub recovery_paths: Vec<String>,
    pub affected_folders: Vec<String>,
}

impl Outcome {
    pub fn new(path: &Path, step: &'static str) -> Self {
        Self {
            path: ui_path(path),
            destination: None,
            status: Status::Completed,
            step,
            error: None,
            code: None,
            recovery_paths: vec![],
            affected_folders: path.parent().map(ui_path).into_iter().collect(),
        }
    }
    pub fn to(mut self, dest: &Path) -> Self {
        self.destination = Some(ui_path(dest));
        if let Some(parent) = dest.parent() {
            let folder = ui_path(parent);
            if !self.affected_folders.contains(&folder) {
                self.affected_folders.push(folder);
            }
        }
        self
    }
    pub fn fail(&mut self, step: &'static str, code: &'static str, error: impl ToString) {
        self.status = Status::Failed;
        self.step = step;
        self.code = Some(code);
        self.error = Some(error.to_string());
    }
    pub fn details(&self) -> Option<String> {
        let error = self.error.as_ref()?;
        let mut message = format!("{} ({}): {error}", self.path, self.step);
        for path in &self.recovery_paths {
            message.push_str(&format!(" Recover from {path}."));
        }
        Some(message)
    }
}
