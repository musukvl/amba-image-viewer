mod folders;
mod metadata;
mod ops;
mod state;
mod thumbnails;
mod watch;

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, State};

use folders::{FolderEntry, OpenFolderResult};
use metadata::{FileMetadata, GeoPoint};
use ops::{ConflictChoice, FileOpResult};
use state::{PaneSizes, RuntimeDirs, ShellState, StartupState};
use thumbnails::ThumbnailResult;
use watch::WatchState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    identifier: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "Amba",
        version: env!("CARGO_PKG_VERSION"),
        identifier: "com.amba.imageviewer",
    }
}

#[tauri::command]
fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
fn load_startup_state(app: AppHandle) -> Result<StartupState, String> {
    state::prepare_runtime_dirs(&app)?;
    state::startup_state(&app)
}

#[tauri::command]
fn save_shell_state(
    app: AppHandle,
    last_folder: Option<String>,
    pane_sizes: PaneSizes,
) -> Result<(), String> {
    state::save_shell_state(
        &app,
        &ShellState {
            last_folder,
            pane_sizes,
        },
    )
}

#[tauri::command(async)]
fn open_folder(
    app: AppHandle,
    path: String,
    show_hidden: Option<bool>,
) -> Result<OpenFolderResult, String> {
    folders::open_folder_path(&app, &path, show_hidden.unwrap_or(false))
}

#[tauri::command(async)]
fn list_dir(
    app: AppHandle,
    path: String,
    show_hidden: Option<bool>,
) -> Result<Vec<FolderEntry>, String> {
    if path.trim().is_empty() {
        return Err("Path not found".to_string());
    }
    let home = state::home_dir(&app)?;
    let expanded = folders::expand_user_path(&path, &home);
    folders::list_directory(&expanded, show_hidden.unwrap_or(false))
}

#[tauri::command]
fn parent_folder(path: String) -> Result<String, String> {
    folders::parent_directory(PathBuf::from(path).as_path())
        .map(|value| value.to_string_lossy().into_owned())
}

#[tauri::command]
fn discover_sidecar(jpeg_path: String) -> Result<Option<String>, String> {
    folders::discover_sidecar(PathBuf::from(jpeg_path).as_path())
}

#[tauri::command]
fn is_jpeg_path(path: String) -> bool {
    folders::is_jpeg_path(PathBuf::from(path).as_path())
}

#[tauri::command(async)]
fn read_metadata(path: String) -> Result<FileMetadata, String> {
    metadata::read_metadata(PathBuf::from(path).as_path())
}

#[tauri::command(async)]
fn folder_geo_points(path: String, show_hidden: Option<bool>) -> Result<Vec<GeoPoint>, String> {
    metadata::folder_geo_points(PathBuf::from(path).as_path(), show_hidden.unwrap_or(false))
}

#[tauri::command(async)]
fn load_thumbnail(path: String) -> Result<ThumbnailResult, String> {
    thumbnails::load_thumbnail(PathBuf::from(path).as_path())
}

#[tauri::command(async)]
fn read_image_data_url(path: String) -> Result<String, String> {
    thumbnails::read_image_data_url(PathBuf::from(path).as_path())
}

#[tauri::command]
fn rename_path(path: String, new_name: String) -> Result<FileOpResult, String> {
    ops::rename_path(PathBuf::from(path).as_path(), &new_name)
}

#[tauri::command]
fn preview_conflicts(sources: Vec<String>, dest_dir: String) -> Result<Vec<String>, String> {
    ops::preview_conflicts(&sources, PathBuf::from(dest_dir).as_path())
}

#[tauri::command(async)]
fn copy_paths(
    sources: Vec<String>,
    dest_dir: String,
    conflict: ConflictChoice,
) -> Result<FileOpResult, String> {
    ops::copy_paths(&sources, PathBuf::from(dest_dir).as_path(), conflict)
}

#[tauri::command(async)]
fn move_paths(
    sources: Vec<String>,
    dest_dir: String,
    conflict: ConflictChoice,
) -> Result<FileOpResult, String> {
    ops::move_paths(&sources, PathBuf::from(dest_dir).as_path(), conflict)
}

#[tauri::command]
fn create_folder(parent: String, name: String) -> Result<FileOpResult, String> {
    ops::create_folder(PathBuf::from(parent).as_path(), &name)
}

#[tauri::command(async)]
fn trash_paths(paths: Vec<String>) -> Result<FileOpResult, String> {
    ops::trash_paths(&paths)
}

#[tauri::command]
fn watch_folder(app: AppHandle, state: State<WatchState>, path: String) -> Result<(), String> {
    watch::watch_folder(&app, &state, PathBuf::from(path))
}

#[tauri::command]
fn stop_watch(state: State<WatchState>) -> Result<(), String> {
    watch::stop_watch(&state)
}

#[tauri::command]
fn prepare_runtime_dirs(app: AppHandle) -> Result<RuntimeDirs, String> {
    state::prepare_runtime_dirs(&app)
}

#[tauri::command]
fn path_exists(path: String) -> bool {
    PathBuf::from(path).exists()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .manage(WatchState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            ping,
            load_startup_state,
            save_shell_state,
            open_folder,
            list_dir,
            parent_folder,
            discover_sidecar,
            is_jpeg_path,
            read_metadata,
            folder_geo_points,
            load_thumbnail,
            read_image_data_url,
            rename_path,
            preview_conflicts,
            copy_paths,
            move_paths,
            create_folder,
            trash_paths,
            watch_folder,
            stop_watch,
            prepare_runtime_dirs,
            path_exists
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
