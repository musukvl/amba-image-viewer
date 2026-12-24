use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const STATE_FILE_NAME: &str = "ui-state.json";
const DEFAULT_FILE_TREE_WIDTH: f64 = 240.0;
const DEFAULT_INFO_PANEL_WIDTH: f64 = 300.0;
const MIN_PANE_WIDTH: f64 = 140.0;
const MAX_PANE_WIDTH: f64 = 720.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PaneSizes {
    pub file_tree_width: f64,
    pub info_panel_width: f64,
}

impl Default for PaneSizes {
    fn default() -> Self {
        Self {
            file_tree_width: DEFAULT_FILE_TREE_WIDTH,
            info_panel_width: DEFAULT_INFO_PANEL_WIDTH,
        }
    }
}

/// UI-only persisted shell state. This is not a photo catalog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShellState {
    pub last_folder: Option<String>,
    pub pane_sizes: PaneSizes,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            last_folder: None,
            pane_sizes: PaneSizes::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupState {
    pub current_folder: String,
    pub home_folder: String,
    pub last_folder_missing: bool,
    pub pane_sizes: PaneSizes,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirs {
    pub app_config_dir: String,
    pub thumbnail_temp_dir: String,
}

pub fn clamp_pane_width(width: f64, fallback: f64) -> f64 {
    if !width.is_finite() {
        return fallback;
    }
    width.clamp(MIN_PANE_WIDTH, MAX_PANE_WIDTH)
}

pub fn sanitize_pane_sizes(sizes: PaneSizes) -> PaneSizes {
    PaneSizes {
        file_tree_width: clamp_pane_width(sizes.file_tree_width, DEFAULT_FILE_TREE_WIDTH),
        info_panel_width: clamp_pane_width(sizes.info_panel_width, DEFAULT_INFO_PANEL_WIDTH),
    }
}

pub fn home_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .home_dir()
        .map_err(|err| format!("Could not resolve home folder: {err}"))
}

pub fn resolve_startup_folder(last_folder: Option<&str>, home: &Path) -> (PathBuf, bool) {
    if let Some(path) = last_folder {
        let candidate = PathBuf::from(path);
        if candidate.is_dir() {
            return (candidate, false);
        }
        return (home.to_path_buf(), true);
    }
    (home.to_path_buf(), false)
}

fn state_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("Could not resolve app config directory: {err}"))?;
    fs::create_dir_all(&dir).map_err(|err| format!("Could not create app config directory: {err}"))?;
    Ok(dir.join(STATE_FILE_NAME))
}

pub fn load_shell_state(app: &AppHandle) -> Result<ShellState, String> {
    let path = state_file_path(app)?;
    match fs::read_to_string(&path) {
        Ok(contents) => {
            let parsed: ShellState = serde_json::from_str(&contents)
                .map_err(|err| format!("Could not parse UI state: {err}"))?;
            Ok(ShellState {
                last_folder: parsed.last_folder.filter(|folder| !folder.trim().is_empty()),
                pane_sizes: sanitize_pane_sizes(parsed.pane_sizes),
            })
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(ShellState::default()),
        Err(err) => Err(format!("Could not read UI state: {err}")),
    }
}

pub fn save_shell_state(app: &AppHandle, state: &ShellState) -> Result<(), String> {
    let path = state_file_path(app)?;
    let sanitized = ShellState {
        last_folder: state
            .last_folder
            .as_ref()
            .map(|folder| folder.trim().to_string())
            .filter(|folder| !folder.is_empty()),
        pane_sizes: sanitize_pane_sizes(state.pane_sizes.clone()),
    };
    let json = serde_json::to_string_pretty(&sanitized)
        .map_err(|err| format!("Could not serialize UI state: {err}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|err| format!("Could not write UI state: {err}"))?;
    fs::rename(&tmp_path, &path).map_err(|err| format!("Could not store UI state: {err}"))?;
    Ok(())
}

pub fn startup_state(app: &AppHandle) -> Result<StartupState, String> {
    let home = home_dir(app)?;
    let stored = load_shell_state(app).unwrap_or_default();
    let (current, last_folder_missing) =
        resolve_startup_folder(stored.last_folder.as_deref(), &home);
    Ok(StartupState {
        current_folder: current.to_string_lossy().into_owned(),
        home_folder: home.to_string_lossy().into_owned(),
        last_folder_missing,
        pane_sizes: stored.pane_sizes,
    })
}

pub fn runtime_dir() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime.trim().is_empty() {
            return PathBuf::from(runtime).join("amba-image-viewer");
        }
    }
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".into());
    std::env::temp_dir().join(format!("amba-image-viewer-{user}"))
}

fn thumbnail_temp_dir() -> PathBuf {
    runtime_dir().join("thumbnails")
}

fn restrict_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|err| format!("Could not protect {}: {err}", dir.display()))?;
    }
    let _ = dir;
    Ok(())
}

fn probe_writable_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|err| format!("Could not create {}: {err}", dir.display()))?;
    let probe = dir.join(".amba-write-probe");
    fs::write(&probe, b"ok").map_err(|err| format!("Could not write {}: {err}", dir.display()))?;
    fs::remove_file(&probe).map_err(|err| format!("Could not clean {}: {err}", dir.display()))?;
    Ok(())
}

pub fn prepare_runtime_dirs(app: &AppHandle) -> Result<RuntimeDirs, String> {
    let app_config_dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("Could not resolve app config directory: {err}"))?;
    let thumbnail_temp_dir = thumbnail_temp_dir();
    probe_writable_dir(&app_config_dir)?;
    probe_writable_dir(&thumbnail_temp_dir)?;
    restrict_dir(&runtime_dir())?;
    restrict_dir(&thumbnail_temp_dir)?;
    Ok(RuntimeDirs {
        app_config_dir: app_config_dir.to_string_lossy().into_owned(),
        thumbnail_temp_dir: thumbnail_temp_dir.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_last_folder_falls_back_to_home() {
        let home = std::env::temp_dir().join("amba-home-fallback");
        fs::create_dir_all(&home).unwrap();
        let missing = home.join("does-not-exist");
        let (resolved, missing_flag) =
            resolve_startup_folder(Some(missing.to_str().unwrap()), &home);
        assert_eq!(resolved, home);
        assert!(missing_flag);
    }

    #[test]
    fn existing_last_folder_is_restored() {
        let home = std::env::temp_dir().join("amba-home-restore");
        let last = home.join("pictures");
        fs::create_dir_all(&last).unwrap();
        let (resolved, missing_flag) = resolve_startup_folder(Some(last.to_str().unwrap()), &home);
        assert_eq!(resolved, last);
        assert!(!missing_flag);
    }

    #[test]
    fn pane_sizes_are_clamped() {
        let sizes = sanitize_pane_sizes(PaneSizes {
            file_tree_width: 12.0,
            info_panel_width: 50_000.0,
        });
        assert_eq!(sizes.file_tree_width, MIN_PANE_WIDTH);
        assert_eq!(sizes.info_panel_width, MAX_PANE_WIDTH);
    }
}
