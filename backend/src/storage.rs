use serde::Serialize;

#[derive(Serialize)]
pub struct Location {
    pub name: String,
    pub path: String,
}

#[cfg(windows)]
pub fn locations() -> Result<Vec<Location>, String> {
    crate::portable::locations()
}

#[cfg(not(windows))]
pub fn locations() -> Result<Vec<Location>, String> {
    use std::{env, fs, path::PathBuf};
    let mut locations = Vec::new();
    let mut volumes = Vec::new();
    #[cfg(target_os = "macos")]
    volumes.push(PathBuf::from("/Volumes"));
    #[cfg(target_os = "linux")]
    {
        if let Some(user) = env::var_os("USER") {
            volumes.push(PathBuf::from("/media").join(&user));
            volumes.push(PathBuf::from("/run/media").join(user));
        }
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
            volumes.push(PathBuf::from(runtime).join("gvfs"));
        }
    }
    for root in volumes {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with("smb-share:") || !entry.path().is_dir() {
                continue;
            }
            let Ok(path) = entry.path().canonicalize() else { continue };
            if path.parent().is_none() || crate::network::is_network_local_path(&path) {
                continue;
            }
            let path = crate::folders::local_fs_ui_path(&path);
            if !locations.iter().any(|item: &Location| item.path == path) {
                let name = name.strip_prefix("mtp:host=").map_or_else(
                    || name.clone(),
                    |host| host.replace("%20", " ").replace('_', " "),
                );
                locations.push(Location { name, path });
            }
        }
    }
    locations.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(locations)
}
