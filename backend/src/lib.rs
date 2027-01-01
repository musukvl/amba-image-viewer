mod clipboard;
mod folder_cache;
mod folders;
mod geo_cache;
mod gps_write;
#[cfg(target_os = "linux")]
mod gvfs;
mod histogram;
mod metadata;
mod metadata_codec;
mod metadata_edit;
mod metadata_fields;
mod network;
mod open_with;
#[cfg(target_os = "linux")]
mod onedrive;
mod operation_plan;
mod ops;
mod outcome;
mod photo_io;
mod photo_write;
mod photoshot;
mod recipe;
#[cfg(windows)]
mod portable;
#[cfg(windows)]
mod shell;
mod state;
mod storage;
mod text_preview;
mod thumbnails;
mod watch;
mod workers;

// Keep the owner in the caller's scope even when a test needs an owned,
// canonical path for the same directory (notably for aliases on macOS).
#[cfg(test)]
fn test_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let owner = tempfile::tempdir().unwrap();
    let path = folders::canonical_directory(owner.path()).unwrap();
    (owner, path)
}

use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::Serialize;
use serde_json::{Value, json};

use metadata::{FileMetadata, GeoPoint};
use operation_plan::ConflictChoice;
use thumbnails::ThumbnailResult;
use watch::WatchState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    identifier: &'static str,
}

struct Backend {
    clipboard: clipboard::FileClipboard,
    watch: WatchState,
    stdout: Mutex<io::Stdout>,
}

impl Backend {
    fn new() -> Self {
        Self {
            clipboard: clipboard::FileClipboard::default(),
            watch: WatchState::default(),
            stdout: Mutex::new(io::stdout()),
        }
    }

    fn write_json(&self, value: &Value) -> Result<(), String> {
        let mut stdout = self
            .stdout
            .lock()
            .map_err(|_| "Could not write backend response".to_string())?;
        serde_json::to_writer(&mut *stdout, value)
            .map_err(|err| format!("Could not encode backend response: {err}"))?;
        stdout
            .write_all(b"\n")
            .and_then(|_| stdout.flush())
            .map_err(|err| format!("Could not write backend response: {err}"))
    }
}

fn arg_string(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("Missing argument: {key}"))
}

fn arg_path(args: &Value, key: &str) -> Result<PathBuf, String> {
    storage::Address::parse(&arg_string(args, key)?).native()
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn arg_strings(args: &Value, key: &str) -> Result<Vec<String>, String> {
    args.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Missing argument: {key}"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("Invalid argument: {key}"))
        })
        .collect()
}

fn invalidate_after_command(cmd: &str, args: &Value) {
    match cmd {
        "rename_path" | "set_jpeg_rating" | "save_crop" | "render_jpg" => {
            if let Ok(path) = arg_path(args, "path") {
                folder_cache::invalidate(&path);
            }
        }
        "create_folder" => {
            if let Ok(parent) = arg_path(args, "parent") {
                folder_cache::invalidate(&parent);
            }
        }
        "copy_paths" | "move_paths" => {
            if let Ok(dest) = arg_path(args, "destDir") {
                folder_cache::invalidate(&dest);
            }
            if cmd == "move_paths" {
                let mut parents = std::collections::HashSet::new();
                for source in arg_strings(args, "sources").unwrap_or_default() {
                    if let Some(parent) = folders::decode_ui_path(&source).parent() {
                        if parents.insert(parent.to_owned()) {
                            folder_cache::invalidate(parent);
                        }
                    }
                }
            }
        }
        "delete_paths" | "set_photo_positions" => {
            if let Ok(paths) = arg_strings(args, "paths") {
                for path in paths {
                    folder_cache::invalidate(&folders::decode_ui_path(&path));
                }
            }
        }
        _ => {}
    }
}

fn handle_command(backend: &Backend, cmd: &str, args: &Value) -> Result<Value, String> {
    storage::authorize(cmd, args)?;
    if let Some(raw) = args.get("path").and_then(Value::as_str) {
        let address = storage::Address::parse(raw);
        if address.is_server() {
            match cmd {
                "folder_geo_points" => return Ok(json!([])),
                "read_metadata" => return Ok(Value::Null),
                _ => {}
            }
        }
        if address.shell() && !matches!(cmd, "open_folder" | "list_dir" | "parent_folder") {
            return address.device_command(cmd, arg_bool(args, "showHidden"));
        }
    }
    match cmd {
        "app_info" => Ok(serde_json::to_value(AppInfo {
            name: "Amba",
            version: env!("CARGO_PKG_VERSION"),
            identifier: "com.amba.imageviewer",
        })
        .unwrap()),
        "resolve_startup_folder" => {
            state::prepare_runtime_dirs()?;
            let last = args.get("lastFolder").and_then(Value::as_str);
            let launch = args.get("launchPath").and_then(Value::as_str);
            state::startup_folder(last, launch)
        }
        "open_folder" | "list_dir" => storage::Address::parse(&arg_string(args, "path")?)
            .enumerate(arg_bool(args, "showHidden"), cmd == "list_dir"),
        "list_roots" | "list_storage" | "list_network" => {
            storage::discover(cmd, arg_bool(args, "mappedOnly"))
        }
        "local_path" => {
            let path = arg_path(args, "path")?;
            Ok(Value::String(folders::local_fs_ui_path(&path)))
        }
        "ai_paths" => Ok(json!(storage::ai_paths(
            &arg_strings(args, "paths")?,
            arg_bool(args, "folder"),
        )?)),
        "open_with" => {
            let path = arg_path(args, "path")?;
            let owner = args["owner"].as_str().and_then(|s| s.parse().ok());
            open_with::show(&path, owner)?;
            Ok(Value::Null)
        }
        "parent_folder" => Ok(json!(
            storage::Address::parse(&arg_string(args, "path")?).parent()?
        )),
        "set_jpeg_rating" => {
            let rating = args["rating"]
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or("Rating must be an integer between 0 and 5")?;
            photo_write::update_jpeg(&arg_path(args, "path")?, |bytes| {
                metadata_edit::rated_jpeg(bytes, rating)
            })?;
            Ok(Value::Null)
        }
        "read_metadata_fields" => Ok(json!(metadata_fields::read(&arg_path(args, "path")?))),
        "read_metadata" => {
            let metadata: FileMetadata =
                metadata::read_metadata(arg_path(args, "path")?.as_path())?;
            Ok(serde_json::to_value(metadata).unwrap())
        }
        "photo_geo_point" => {
            let point = metadata::photo_geo_point(&arg_path(args, "path")?, arg_bool(args, "showHidden"))?;
            Ok(json!(point))
        }
        "folder_geo_points" => {
            let points: Vec<GeoPoint> = metadata::folder_geo_points(
                arg_path(args, "path")?.as_path(),
                arg_bool(args, "showHidden"),
            )?;
            Ok(serde_json::to_value(points).unwrap())
        }
        "try_embedded_thumbnail" => {
            let thumb = thumbnails::try_embedded_thumbnail(arg_path(args, "path")?.as_path())?;
            Ok(serde_json::to_value(thumb).unwrap())
        }
        "load_thumbnail" => {
            let path = arg_path(args, "path")?;
            let thumb: ThumbnailResult = match args["size"].as_u64() {
                Some(size @ (256 | 512 | 1024)) => thumbnails::grid_thumbnail(&path, size as u32)?,
                _ => thumbnails::load_thumbnail(&path)?,
            };
            Ok(serde_json::to_value(thumb).unwrap())
        }
        "read_text_preview" => text_preview::read(&arg_path(args, "path")?),
        "read_crop" => recipe::read(&arg_path(args, "path")?),
        "save_crop" => recipe::save(&arg_path(args, "path")?, args),
        "prepare_render" => recipe::prepare_render(&arg_path(args, "path")?),
        "render_jpg" => recipe::render(&arg_path(args, "path")?, args),
        "read_image_path" => {
            let image_path = thumbnails::read_image_path(arg_path(args, "path")?.as_path())?;
            Ok(Value::String(image_path))
        }
        "image_histogram" => {
            let histogram = histogram::image_histogram(arg_path(args, "path")?.as_path())?;
            Ok(serde_json::to_value(histogram).unwrap())
        }
        "preview_positions" => Ok(json!(gps_write::preview_positions(&arg_strings(
            args, "paths"
        )?)?)),
        "set_photo_positions" => {
            let latitude = args
                .get("latitude")
                .and_then(Value::as_f64)
                .ok_or_else(|| "Missing argument: latitude".to_string())?;
            let longitude = args
                .get("longitude")
                .and_then(Value::as_f64)
                .ok_or_else(|| "Missing argument: longitude".to_string())?;
            let reviewed: Vec<outcome::Review> = serde_json::from_value(args["reviewed"].clone())
                .map_err(|_| "Missing position review")?;
            let retry = args
                .get("retry")
                .map(|_| arg_strings(args, "retry"))
                .transpose()?;
            Ok(json!(gps_write::save_positions(
                &arg_strings(args, "paths")?,
                latitude,
                longitude,
                &reviewed,
                retry.as_deref()
            )?))
        }
        "rename_path" => {
            let result = ops::rename_target(
                arg_path(args, "path")?.as_path(),
                &arg_string(args, "newName")?,
                &arg_string(args, "kind")?,
            )?;
            Ok(serde_json::to_value(result).unwrap())
        }
        "write_clipboard_files" => Ok(json!(backend.clipboard.write(
            &arg_strings(args, "paths")?, arg_bool(args, "cut"), &transfer_scope(args)?,
        )?)),
        #[cfg(windows)]
        "check_clipboard_cut" => Ok(json!(backend.clipboard.check_cut(
            args["sequence"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("Missing clipboard sequence")?,
            arg_bool(args, "clear"),
        )?)),
        "cut_clipboard_files" | "prepare_file_drag" => {
            let paths = arg_strings(args, "paths")?;
            Ok(json!(ops::clipboard_paths(&paths, cmd == "cut_clipboard_files", &transfer_scope(args)?)?))
        }
        "read_clipboard_files" => {
            let files = backend.clipboard.read()?;
            if arg_bool(args, "withOperation") {
                Ok(json!(files))
            } else {
                Ok(json!(files.sources))
            }
        }
        "plan_transfer" => Ok(json!(transfer_scope(args)?.plan(
            &arg_strings(args, "sources")?,
            &arg_path(args, "destDir")?,
        )?)),
        "copy_paths" | "move_paths" => {
            let plan: Vec<ops::TransferReview> = serde_json::from_value(args["plan"].clone())
                .map_err(|_| "Missing or invalid transfer review")?;
            let choices: Vec<ConflictChoice> = serde_json::from_value(args["choices"].clone())
                .map_err(|_| "Missing or invalid conflict choices")?;
            match transfer_scope(args)?.execute(
                &arg_strings(args, "sources")?,
                &arg_path(args, "destDir")?,
                &plan,
                &choices,
                cmd == "move_paths",
            ) {
                Ok(result) => Ok(json!(result)),
                Err(ops::TransferError::ReviewChanged) => Ok(json!({"reviewChanged":true})),
                Err(ops::TransferError::Failed(message)) => Err(message),
            }
        }
        "create_folder" => {
            let result = ops::create_folder(
                arg_path(args, "parent")?.as_path(),
                &arg_string(args, "name")?,
            )?;
            Ok(serde_json::to_value(result).unwrap())
        }
        "preview_delete" => Ok(json!(ops::preview_delete(&arg_strings(args, "paths")?)?)),
        "delete_paths" => {
            let confirmed: Vec<ops::DeleteTarget> =
                serde_json::from_value(args["confirmed"].clone())
                    .map_err(|_| "Missing or invalid deletion confirmation".to_string())?;
            let result = ops::delete_paths(&arg_strings(args, "paths")?, &confirmed)?;
            Ok(serde_json::to_value(result).unwrap())
        }
        "path_exists" => {
            let raw = arg_string(args, "path")?;
            if network::is_smb_server_url(&raw) {
                return Ok(Value::Bool(network::list_smb_server(&raw).is_ok()));
            }
            Ok(Value::Bool(
                storage::Address::parse(&raw)
                    .native()
                    .is_ok_and(|path| folders::entry_from_path(&path).is_ok()),
            ))
        }
        _ => Err(format!("Unknown command: {cmd}")),
    }
}

fn transfer_scope(args: &Value) -> Result<ops::TransferScope, String> {
    if let Some(children) = args.get("children") {
        let groups = serde_json::from_value(children.clone()).map_err(|_| "Invalid clipboard groups")?;
        Ok(ops::TransferScope::Clipboard(groups))
    } else if arg_bool(args, "exactFiles") {
        Ok(ops::TransferScope::Clipboard(Default::default()))
    } else {
        Ok(ops::TransferScope::Photos)
    }
}

pub fn run_backend() -> Result<(), String> {
    let backend = Arc::new(Backend::new());
    let workers = workers::Workers::new();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|err| format!("Could not read backend request: {err}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(err) => {
                backend.write_json(
                    &json!({"ok":false,"error":format!("Invalid backend request: {err}")}),
                )?;
                continue;
            }
        };
        let backend = backend.clone();
        let id = parsed["id"].clone();
        let command = parsed["cmd"].as_str().unwrap_or("").to_owned();
        let args = parsed["args"].clone();
        let navigation = command == "open_folder" && arg_bool(&args, "navigation");
        workers.submit(&command.clone(), navigation, move |accepted| {
            if let Err(error) = accepted {
                let _ = backend.write_json(&json!({"id":id,"ok":false,"error":error}));
                return;
            }
            let cmd = command.as_str();
            let result = if cmd == "watch_folder" {
                match arg_string(&args, "path") {
                    Ok(path) => {
                        if !storage::Address::parse(&path).watchable() {
                            watch::stop_watch(&backend.watch).map(|_| Value::Null)
                        } else {
                            let local = folders::decode_ui_path(&path);
                            // Keep event identities in the same UI namespace as open_folder,
                            // including mounted shares and paths with non-UTF-8 bytes.
                            let writer = Arc::downgrade(&backend);
                            let scoped: watch::WatchEmitter = Arc::new(move |event, message| {
                                let Some(writer) = writer.upgrade() else {
                                    return;
                                };
                                let payload = if event == "folder-changed" {
                                    json!(path)
                                } else {
                                    json!({ "folder": path, "message": message })
                                };
                                let _ = writer
                                    .write_json(&json!({ "event": event, "payload": payload }));
                            });
                            match watch::watch_folder(scoped, &backend.watch, local.clone()) {
                                Ok(()) => Ok(Value::Null),
                                Err(_) if network::is_network_local_path(&local) => Ok(Value::Null),
                                Err(err) => Err(err),
                            }
                        }
                    }
                    Err(err) => Err(err),
                }
            } else {
                let result = handle_command(&backend, cmd, &args);
                if result.is_ok() {
                    invalidate_after_command(cmd, &args);
                }
                result
            };
            let response = match result {
                Ok(value) => json!({ "id": id, "ok": true, "result": value }),
                Err(error) => json!({ "id": id, "ok": false, "error": error }),
            };
            let _ = backend.write_json(&response);
        });
    }
    Ok(())
}
