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
fn storage_name(name: &str) -> String {
    name.strip_prefix("mtp:host=").map_or_else(
        || name.to_owned(),
        |host| host.replace("%20", " ").replace('_', " "),
    )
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
        for path in crate::gvfs::mounts() {
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with("smb-share:") {
                continue;
            }
            let name = crate::onedrive::label(&path).unwrap_or_else(|| storage_name(name));
            locations.push(Location {
                name,
                path: crate::folders::local_fs_ui_path(&path),
            });
        }
    }
    for root in volumes {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with("smb-share:") || !entry.path().is_dir() {
                continue;
            }
            let Ok(path) = entry.path().canonicalize() else {
                continue;
            };
            if path.parent().is_none() || crate::network::is_network_local_path(&path) {
                continue;
            }
            let path = crate::folders::local_fs_ui_path(&path);
            if !locations.iter().any(|item: &Location| item.path == path) {
                let name = storage_name(&name);
                locations.push(Location { name, path });
            }
        }
    }
    locations.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(locations)
}

use crate::{folders, network, state};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Debug, Copy, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Provider {
    Native,
    Mounted,
    Onedrive,
    Smb,
    Portable,
}

#[derive(Debug, Copy, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    rename: bool,
    remove: bool,
    transfer: bool,
    create: bool,
    position: bool,
    open_with: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Descriptor {
    provider: Provider,
    identity: String,
    display_path: String,
    parent: String,
    revision: String,
    capabilities: Capabilities,
    children: Capabilities,
}

// A device URI uses the Shell catalog. GVfs devices use native enumeration
// but share the same read-only action contract.
pub struct Address {
    path: String,
    provider: Provider,
    root: bool,
    server: bool,
}

pub fn is_onedrive(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return crate::onedrive::mount_root(path).is_some();
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        false
    }
}

fn volume_root(path: &Path) -> bool {
    if path.parent().is_none() {
        return path.is_absolute();
    }
    let parent = path.parent().unwrap();
    if parent == Path::new("/Volumes") {
        return true;
    }
    if let Some(user) = std::env::var_os("USER") {
        if ["/media", "/run/media"]
            .iter()
            .any(|base| parent == Path::new(base).join(&user))
        {
            return true;
        }
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        if parent == Path::new(&runtime).join("gvfs") {
            return true;
        }
    }
    false
}

pub fn discover(command: &str, mounted_only: bool) -> Result<Value, String> {
    match command {
        "list_roots" => Ok(json!(folders::list_filesystem_roots())),
        "list_storage" => Ok(json!(locations()?)),
        "list_network" => Ok(json!(network::list_network_locations(mounted_only)?)),
        _ => Err("Unknown discovery command".into()),
    }
}

impl Address {
    pub fn is_server(&self) -> bool {
        self.server
    }
    pub fn watchable(&self) -> bool {
        !self.server
            && !matches!(self.provider, Provider::Portable | Provider::Onedrive)
            && !self.path.is_empty()
    }

    pub fn parse(raw: &str) -> Self {
        if let Some(url) = network::parse_network_url(raw) {
            return Self {
                path: network::smb_url(&url.host, url.share.as_deref(), &url.rest),
                provider: Provider::Smb,
                server: url.share.is_none(),
                root: url.rest.is_empty(),
            };
        }
        let decoded = if raw.starts_with("amba-bytes:") {
            folders::decode_ui_path(raw)
        } else {
            PathBuf::from(raw)
        };
        #[cfg(target_os = "linux")]
        {
            let mount = crate::onedrive::mount_root(&decoded);
            if mount.is_some() || crate::onedrive::is_uri(raw) {
                return Self {
                    path: raw.into(),
                    provider: Provider::Onedrive,
                    root: mount
                        .map_or_else(|| crate::onedrive::is_root_uri(raw), |root| root == decoded),
                    server: false,
                };
            }
        }
        let local = decoded.to_string_lossy();
        let device = raw.starts_with("device://")
            || local.contains("/gvfs/mtp:")
            || local.contains("/gvfs/gphoto2:");
        let path = decoded.as_path();
        let mounted = path
            .ancestors()
            .any(|p| p.parent().is_some() && volume_root(p));
        let root = raw == "/"
            || folders::is_windows_drive_root_text(raw)
            || volume_root(path)
            || state::home_dir().is_ok_and(|home| home == path);
        Self {
            path: raw.to_owned(),
            provider: if device {
                Provider::Portable
            } else if mounted {
                Provider::Mounted
            } else {
                Provider::Native
            },
            root,
            server: false,
        }
    }

    pub fn shell(&self) -> bool {
        self.path.starts_with("device://")
    }
    fn actions(&self) -> Capabilities {
        self.capabilities(self.root, self.server)
    }
    fn capabilities(&self, root: bool, server: bool) -> Capabilities {
        let cloud = self.provider == Provider::Onedrive;
        let accessible = self.provider != Provider::Portable && !cloud && !server;
        let item = accessible && !root;
        Capabilities {
            rename: item,
            remove: item,
            transfer: item || (cloud && !root),
            create: accessible,
            position: item,
            open_with: item,
        }
    }
    pub fn native(&self) -> Result<PathBuf, String> {
        if self.shell() {
            return Err("Portable devices are read-only".into());
        }
        #[cfg(target_os = "linux")]
        if self.provider == Provider::Onedrive {
            let path = if crate::onedrive::is_uri(&self.path) {
                crate::onedrive::resolve(&self.path)?
            } else {
                folders::decode_ui_path(&self.path)
            };
            // URI roots and pasted GVfs paths can end with a separator. Use the
            // same string identity as discovery and parent navigation without
            // canonicalizing through the potentially blocked FUSE mount.
            return Ok(path.components().collect());
        }
        if self.provider == Provider::Smb {
            return network::resolve_local_path(&self.path);
        }
        if self.path.trim().is_empty() {
            return Err("Path not found".into());
        }
        if self.path == "~" || self.path.starts_with("~/") {
            return Ok(folders::expand_user_path(&self.path, &state::home_dir()?));
        }
        Ok(folders::decode_ui_path(&self.path))
    }
    pub fn parent(&self) -> Result<String, String> {
        if self.provider == Provider::Onedrive {
            let path = self.native()?;
            return Ok(folders::local_fs_ui_path(if self.root {
                &path
            } else {
                path.parent().unwrap_or(&path)
            }));
        }
        if self.shell() {
            return Ok(self
                .path
                .rsplit_once('/')
                .filter(|(parent, _)| parent.len() > "device://".len())
                .map_or_else(|| self.path.clone(), |(parent, _)| parent.into()));
        }
        if let Some(parent) = network::parent_network_url(&self.path) {
            return Ok(parent);
        }
        Ok(folders::ui_path(&folders::parent_directory(
            &self.native()?,
        )?))
    }
    fn describe(&self) -> Result<Descriptor, String> {
        let identity = if let Some(url) = network::parse_network_url(&self.path) {
            network::smb_url(
                &url.host.to_ascii_lowercase(),
                url.share.as_deref(),
                &url.rest,
            )
        } else {
            self.path.clone()
        };
        let revision = if matches!(self.provider, Provider::Portable | Provider::Onedrive)
            || self.server
        {
            // Shell and MTP streams may expose neither timestamps nor stable file IDs.
            static ENUMERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            ENUMERATION
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                .to_string()
        } else {
            crate::outcome::revision(&self.native()?)
        };
        let display_path = self.path.clone();
        #[cfg(target_os = "linux")]
        let display_path = crate::onedrive::uri(Path::new(&self.path)).unwrap_or(display_path);
        Ok(Descriptor {
            provider: self.provider,
            identity,
            display_path,
            parent: self.parent()?,
            revision,
            capabilities: self.actions(),
            children: self.capabilities(self.server, false),
        })
    }

    pub fn enumerate(&self, hidden: bool, listing_only: bool) -> Result<Value, String> {
        let folder = if self.shell() {
            return self.device_command(
                if listing_only {
                    "list_dir"
                } else {
                    "open_folder"
                },
                hidden,
            );
        } else if self.server {
            network::list_smb_server(&self.path)?
        } else {
            folders::folder_result(&self.native()?, hidden)?
        };
        if listing_only {
            return Ok(json!(folder.entries));
        }
        let location = Address::parse(&folder.path);
        let mut value = json!(&folder);
        value["location"] = json!(location.describe()?);
        // Share roots and mounted devices may differ from their parent.
        for (row, entry) in value["entries"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .zip(&folder.entries)
        {
            if entry.is_dir {
                row["capabilities"] = json!(Address::parse(&entry.path).actions());
            }
        }
        Ok(value)
    }

    #[cfg(windows)]
    pub fn device_command(&self, cmd: &str, hidden: bool) -> Result<Value, String> {
        let mut value = crate::portable::invoke(cmd, &self.path, hidden)?;
        if cmd == "open_folder" {
            value["location"] = json!(self.describe()?);
        }
        Ok(value)
    }
    #[cfg(not(windows))]
    pub fn device_command(&self, _: &str, _: bool) -> Result<Value, String> {
        Err("Device unavailable. Refresh Files and try again.".into())
    }
}

// Check both the submitted identity and its resolved mount. This covers aliases,
// encoded Unix paths and mounted SMB roots even outside the renderer.
fn allowed_native(native: &Path, allowed: impl Fn(&Address) -> bool) -> bool {
    if !native.is_absolute() {
        return false;
    }
    let resolved = std::fs::canonicalize(native)
        .map(folders::simplify_path)
        .unwrap_or_else(|_| native.to_owned());
    allowed(&Address::parse(&folders::local_fs_ui_path(&resolved)))
        && allowed(&Address::parse(&folders::ui_path(&resolved)))
}

// Resolve the entire selection before handing any paths to an external chat.
pub fn ai_paths(paths: &[String], folder: bool) -> Result<Vec<String>, String> {
    if paths.is_empty() || (folder && paths.len() != 1) {
        return Err("Select one folder or one or more files".into());
    }
    let allowed = |address: &Address| {
        if folder {
            address.actions().create
        } else {
            address.actions().open_with
        }
    };
    paths
        .iter()
        .map(|raw| {
            let address = Address::parse(raw);
            let unavailable = || format!("Cannot open in AI chat: {raw}");
            if !allowed(&address) {
                return Err(unavailable());
            }
            let native = address.native()?;
            let matches_kind = if folder {
                native.is_dir()
            } else {
                native.is_file()
            };
            if !matches_kind || !allowed_native(&native, allowed) {
                return Err(unavailable());
            }
            native.to_str().map(str::to_owned).ok_or_else(unavailable)
        })
        .collect()
}

// Permission to create in a directory does not imply permission to replace
// every existing child (for example a mounted volume or the home directory).
pub fn can_replace(path: &Path) -> bool {
    let allowed = |address: &Address| address.actions().remove;
    allowed(&Address::parse(&folders::local_fs_ui_path(path))) && allowed_native(path, allowed)
}

pub fn authorize(cmd: &str, args: &Value) -> Result<(), String> {
    let check = |raw: &str, destination: bool| -> Result<(), String> {
        let address = Address::parse(raw);
        let allowed = |a: &Address| {
            let actions = a.actions();
            if destination {
                actions.create
            } else {
                match cmd {
                    "rename_path" => actions.rename,
                    "delete_paths" | "preview_delete" => actions.remove,
                    "preview_positions" | "set_photo_positions" => actions.position,
                    "set_jpeg_rating" | "save_crop" | "read_crop" | "prepare_render" | "render_jpg" => {
                        actions.create && !a.root
                    }
                    "open_with" => actions.open_with,
                    "move_paths" => actions.transfer && actions.remove,
                    "write_clipboard_files" | "cut_clipboard_files" | "prepare_file_drag" => {
                        let cut = cmd == "cut_clipboard_files" || crate::arg_bool(args, "cut");
                        actions.transfer && a.provider != Provider::Onedrive && (!cut || actions.remove)
                    }
                    _ => actions.transfer,
                }
            }
        };
        let denied =
            || format!("Action unavailable on a read-only device or protected root: {raw}");
        if !allowed(&address) {
            return Err(denied());
        }
        if address.provider == Provider::Onedrive {
            // Copy-only sources have no writable aliases to authorize.
            return Ok(());
        }
        if !allowed_native(&address.native()?, allowed) {
            return Err(denied());
        }
        Ok(())
    };
    match cmd {
        "rename_path" | "open_with" | "set_jpeg_rating" | "save_crop" | "read_crop"
        | "prepare_render" | "render_jpg" => {
            check(&crate::arg_string(args, "path")?, false)?;
        }
        "create_folder" => check(&crate::arg_string(args, "parent")?, true)?,
        "plan_transfer" | "move_paths" | "copy_paths" => {
            check(&crate::arg_string(args, "destDir")?, true)?;
            for item in crate::arg_strings(args, "sources")? {
                check(&item, false)?;
            }
        }
        "preview_delete"
        | "delete_paths"
        | "preview_positions"
        | "set_photo_positions"
        | "cut_clipboard_files"
        | "prepare_file_drag"
        | "write_clipboard_files" => {
            for item in crate::arg_strings(args, "paths")? {
                check(&item, false)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drives_mounts_hosts_and_devices() {
        for root in [
            r"C:\",
            r"Z:\",
            "/",
            "/Volumes/Camera",
            r"\\NAS\share",
            "smb://nas",
            "smb://nas/Share/",
        ] {
            let location = Address::parse(root);
            assert!(!location.actions().remove, "{root}");
            assert!(authorize("rename_path", &json!({"path":root})).is_err());
        }
        assert_eq!(Address::parse(r"X:\Mapped\a").provider, Provider::Native);
        assert_eq!(Address::parse(r"\\NAS\Share\a").path, "smb://NAS/Share/a");
        assert_eq!(
            Address::parse("smb://NAS/Share/Album").parent().unwrap(),
            "smb://NAS/Share"
        );
        assert!(!Address::parse("smb://NAS").actions().create);
        assert!(Address::parse("smb://NAS/Share").actions().create);
        for p in ["device://123/DCIM", "/run/user/5/gvfs/mtp:host=Test/DCIM"] {
            assert!(authorize("create_folder", &json!({"parent":p})).is_err());
            assert!(authorize("delete_paths", &json!({"paths":[p]})).is_err());
            assert!(authorize("cut_clipboard_files", &json!({"paths":[p]})).is_err());
            assert!(authorize("prepare_file_drag", &json!({"paths":[p]})).is_err());
            assert!(authorize("set_jpeg_rating", &json!({"path":p})).is_err());
            assert!(authorize("set_photo_positions", &json!({"paths":[p]})).is_err());
        }
        assert_eq!(
            Address::parse("device://123/DCIM").parent().unwrap(),
            "device://123"
        );
    }

    #[test]
    fn ai_chat_requires_one_directory_or_a_complete_file_selection() {
        let dir = tempfile::tempdir().unwrap();
        let folder = folders::local_fs_ui_path(dir.path());
        let files = ["A & B.jpg", "Photo.xmp"].map(|name| {
            let file = dir.path().join(name);
            std::fs::write(&file, []).unwrap();
            folders::local_fs_ui_path(&file)
        });
        assert_eq!(
            ai_paths(std::slice::from_ref(&folder), true).unwrap(),
            [folder.clone()]
        );
        assert_eq!(ai_paths(&files, false).unwrap(), files);
        assert!(ai_paths(&[], false).is_err());
        assert!(ai_paths(&files[..1], true).is_err());
        assert!(ai_paths(&[folder.clone(), folder.clone()], true).is_err());
        for invalid in [folder, "device://phone/A.jpg".into(), "smb://nas".into()] {
            assert!(ai_paths(&[files[0].clone(), invalid], false).is_err());
        }
        std::fs::remove_file(&files[1]).unwrap();
        assert!(ai_paths(&files, false).is_err());
    }

    #[test]
    fn protected_roots_cannot_be_implicit_replacement_targets() {
        let home = state::home_dir().unwrap();
        assert!(!can_replace(&home));
        let dir = tempfile::tempdir().unwrap();
        assert!(can_replace(dir.path()));
        #[cfg(unix)]
        {
            let link = dir.path().join("home");
            std::os::unix::fs::symlink(&home, &link).unwrap();
            assert!(!can_replace(&link));
        }
    }

    #[test]
    fn native_contract() {
        let d = tempfile::tempdir().unwrap();
        let path = folders::canonical_directory(d.path()).unwrap();
        std::fs::write(path.join("A.jpg"), []).unwrap();
        let address = Address::parse(&folders::ui_path(&path));
        let listing = address.enumerate(false, false).unwrap();
        assert_eq!(listing["location"]["displayPath"], listing["path"]);
        assert_eq!(
            listing["location"]["parent"],
            folders::ui_path(path.parent().unwrap())
        );
        assert_eq!(listing["location"]["capabilities"]["create"], true);
        assert_eq!(listing["shots"][0]["name"], "A.jpg");
        assert_eq!(address.enumerate(false, true).unwrap()[0]["name"], "A.jpg");
    }
}
