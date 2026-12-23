use serde::Serialize;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![app_info, ping])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
