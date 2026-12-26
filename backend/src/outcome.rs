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
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return format!("{:?}", e.kind()),
    };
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
