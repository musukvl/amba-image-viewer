use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn home_dir() -> Result<PathBuf, String> {
    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    Err("Could not resolve home folder".to_string())
}

pub fn resolve_startup_folder(last_folder: Option<&str>, home: &Path) -> (PathBuf, bool) {
    if let Some(path) = last_folder {
        if crate::network::is_smb_server_url(path) {
            return (PathBuf::from(path.trim()), false);
        }
        let Ok(candidate) = crate::storage::Address::parse(path).native() else {
            return (home.to_path_buf(), true);
        };
        if crate::folders::entry_from_path(&candidate).is_ok_and(|entry| entry.is_dir) {
            return (candidate, false);
        }
        return (home.to_path_buf(), true);
    }
    (home.to_path_buf(), false)
}

fn launch_target(raw: &str) -> Result<(String, Option<String>, bool), String> {
    use crate::folders;

    if crate::network::is_smb_server_url(raw) {
        return Ok((raw.to_string(), None, false));
    }
    let path = crate::storage::Address::parse(raw).native()?;
    let item = folders::entry_from_path(&path)?;
    let hidden = path.components().any(|part| {
        matches!(part, std::path::Component::Normal(name) if name.to_string_lossy().starts_with('.'))
    }) || item.is_hidden;
    if item.is_dir {
        return Ok((folders::ui_path(&path), None, hidden));
    }
    // Match the listing's canonical directory without following a file symlink.
    let parent = path.parent().ok_or("Missing parent folder")?;
    if crate::storage::is_onedrive(&path) {
        return Ok((
            folders::ui_path(parent),
            Some(folders::ui_path(&path)),
            hidden,
        ));
    }
    let parent = folders::canonical_directory(parent)?;
    let name = path.file_name().ok_or("Missing file name")?;
    Ok((
        folders::ui_path(&parent),
        Some(folders::ui_path(&parent.join(name))),
        hidden,
    ))
}

pub fn startup_folder(
    last: Option<&str>,
    launch: Option<&str>,
) -> Result<serde_json::Value, String> {
    let home = home_dir()?;
    let mut launch_error = None;
    if let Some(raw) = launch {
        match launch_target(raw) {
            Ok((folder, selection, hidden)) => {
                return Ok(serde_json::json!({
                    "currentFolder": folder,
                    "homeFolder": crate::folders::ui_path(&home),
                    "lastFolderMissing": false,
                    "selectedPath": selection,
                    "showHidden": hidden,
                }));
            }
            Err(error) => launch_error = Some(format!("Could not open {raw}: {error}")),
        }
    }
    let (current, last_folder_missing) = resolve_startup_folder(last, &home);
    let current = crate::folders::simplify_path(current);
    let home = crate::folders::simplify_path(home);
    let current_folder = if crate::network::is_smb_server_url(&current.to_string_lossy()) {
        current.to_string_lossy().into_owned()
    } else {
        crate::folders::ui_path(&current)
    };
    Ok(serde_json::json!({
        "currentFolder": current_folder,
        "homeFolder": crate::folders::ui_path(&home),
        "lastFolderMissing": last_folder_missing,
        "launchError": launch_error,
    }))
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
    let probe = dir.join(format!(
        ".amba-write-probe-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::write(&probe, b"ok").map_err(|err| format!("Could not write {}: {err}", dir.display()))?;
    match fs::remove_file(&probe) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Could not clean {}: {err}", dir.display())),
    }
}

pub fn prepare_runtime_dirs() -> Result<(), String> {
    let thumbnail_temp_dir = thumbnail_temp_dir();
    probe_writable_dir(&thumbnail_temp_dir)?;
    restrict_dir(&runtime_dir())?;
    restrict_dir(&thumbnail_temp_dir)?;
    Ok(())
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
    fn explicit_folder_and_file_override_restore_and_match_the_listing() {
        let dir = std::env::temp_dir().join("amba launch #1");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".Öö.txt");
        fs::write(&file, b"example").unwrap();
        let last = Some("unavailable-saved-path");
        let folder = startup_folder(last, dir.to_str()).unwrap();
        assert_eq!(folder["currentFolder"], crate::folders::ui_path(&dir));
        assert!(folder["selectedPath"].is_null());
        assert_eq!(folder["lastFolderMissing"], false);

        let opened = startup_folder(last, file.to_str()).unwrap();
        let listed = crate::folders::folder_result(&dir, true).unwrap();
        assert_eq!(opened["currentFolder"], listed.path);
        assert_eq!(opened["showHidden"], true);
        assert!(listed.entries.iter().any(|row| row.path == opened["selectedPath"]));

        let missing = startup_folder(dir.to_str(), dir.join("absent.jpg").to_str()).unwrap();
        assert_eq!(missing["currentFolder"], folder["currentFolder"]);
        assert!(missing["launchError"].as_str().unwrap().contains("absent.jpg"));
    }
}
