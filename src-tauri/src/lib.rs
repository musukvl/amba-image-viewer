mod folders;
mod state;

use serde::Serialize;
use tauri::AppHandle;

use folders::OpenFolderResult;
use state::{PaneSizes, RuntimeDirs, ShellState, StartupState};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    identifier: &'static str,
}

/// Returns basic application identity so the frontend can confirm IPC works.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "Amba",
        version: env!("CARGO_PKG_VERSION"),
        identifier: "com.amba.imageviewer",
    }
}

/// Simple liveness check used by the scaffold UI.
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

#[tauri::command]
fn open_folder(app: AppHandle, path: String) -> Result<OpenFolderResult, String> {
    folders::open_folder_path(&app, &path)
}

#[tauri::command]
fn prepare_runtime_dirs(app: AppHandle) -> Result<RuntimeDirs, String> {
    state::prepare_runtime_dirs(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            ping,
            load_startup_state,
            save_shell_state,
            open_folder,
            prepare_runtime_dirs
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
