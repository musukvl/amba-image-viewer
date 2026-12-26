use std::{
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::Serialize;

use crate::state::home_dir;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    #[serde(skip)]
    pub native: PathBuf,
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_jpeg: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub modified_ms: Option<i64>,
    pub created_ms: Option<i64>,
    #[serde(default)]
    pub is_arw: bool,
    #[serde(default)]
    pub is_photoshot: bool,
    #[serde(default)]
    pub is_rendering: bool,
    #[serde(default)]
    pub display_path: Option<String>,
    #[serde(default)]
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenFolderResult {
    pub path: String,
    pub entries: Vec<FolderEntry>,
    pub shots: Vec<FolderEntry>,
    pub item_count: usize,
    pub jpeg_count: usize,
    pub shot_count: usize,
}

pub fn io_error_message(err: io::Error, path: &Path) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => "Path not found".to_string(),
        io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        io::ErrorKind::NotADirectory => "Path is not a directory".to_string(),
        _ => format!("{}: {err}", path.display()),
    }
}

const NON_UTF8_PREFIX: &str = "amba-bytes:";

pub fn local_fs_ui_path(path: &Path) -> String {
    match path.to_str() {
        Some(text) => text.to_string(),
        None => {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                let hex = path
                    .as_os_str()
                    .as_bytes()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                format!("{NON_UTF8_PREFIX}{hex}")
            }
            #[cfg(not(unix))]
            {
                path.to_string_lossy().into_owned()
            }
        }
    }
}

pub fn ui_path(path: &Path) -> String {
    if path.to_str().is_none() { return local_fs_ui_path(path); }
    if let Some(network) = crate::network::network_ui_path(path) {
        return network;
    }
    local_fs_ui_path(path)
}

pub fn decode_ui_path(raw: &str) -> PathBuf {
    if crate::network::looks_like_network_path(raw) {
        if let Ok(local) = crate::network::resolve_local_path(raw) {
            return local;
        }
        return PathBuf::from(raw.trim());
    }
    if let Some(hex) = raw.strip_prefix(NON_UTF8_PREFIX) {
        if hex.len() % 2 == 0 {
            let mut bytes = Vec::with_capacity(hex.len() / 2);
            let mut valid = true;
            for index in (0..hex.len()).step_by(2) {
                match u8::from_str_radix(&hex[index..index + 2], 16) {
                    Ok(byte) => bytes.push(byte),
                    Err(_) => {
                        valid = false;
                        break;
                    }
                }
            }
            if valid {
                #[cfg(unix)]
                {
                    use std::os::unix::ffi::OsStringExt;
                    return PathBuf::from(std::ffi::OsString::from_vec(bytes));
                }
            }
        }
    }
    PathBuf::from(raw)
}

pub fn expand_user_path(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

pub fn is_jpeg_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

pub fn is_jpeg_path(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    if let Some(text) = name.to_str() {
        return is_jpeg_name(text);
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let lower = name
            .as_bytes()
            .iter()
            .map(|byte| byte.to_ascii_lowercase())
            .collect::<Vec<_>>();
        return lower.ends_with(b".jpg") || lower.ends_with(b".jpeg");
    }
    #[cfg(not(unix))]
    false
}

pub fn names_equal(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

pub fn is_hidden_entry(name: &str, metadata: &fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        if metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
            return true;
        }
    }
    let _ = metadata;
    false
}

fn system_time_ms(time: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    time.ok()
        .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
}

pub fn simplify_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = stripped.strip_prefix(r"UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        return PathBuf::from(stripped);
    }
    path
}

pub fn list_filesystem_roots() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut roots = Vec::new();
        for letter in b'A'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            if Path::new(&root).is_dir() {
                roots.push(root);
            }
        }
        roots
    }
    #[cfg(not(windows))]
    {
        vec!["/".to_string()]
    }
}

fn looks_like_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with(r"\\")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn is_windows_drive_root_text(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || (bytes.len() == 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/'))
}

fn is_windows_drive_root(path: &Path) -> bool {
    is_windows_drive_root_text(&path.to_string_lossy())
}

pub fn parent_of_normalized(path: &Path) -> PathBuf {
    let simplified = simplify_path(path.to_path_buf());
    let text = simplified.to_string_lossy();
    if looks_like_windows_path(&text) {
        let trimmed = text.trim_end_matches(['\\', '/']);
        if is_windows_drive_root_text(trimmed) {
            return PathBuf::from(format!(r"{}\", &trimmed[..2]));
        }
        if let Some(index) = trimmed.rfind(['\\', '/']) {
            let parent = &trimmed[..index];
            if parent.len() == 2 && parent.as_bytes()[1] == b':' {
                return PathBuf::from(format!(r"{parent}\"));
            }
            if parent.is_empty() {
                return simplified;
            }
            return PathBuf::from(parent);
        }
        return simplified;
    }
    if simplified.as_os_str() == "/" {
        return simplified;
    }
    match simplified.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => simplified,
    }
}

pub fn canonical_directory(path: &Path) -> Result<PathBuf, String> {
    let metadata = fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    if !metadata.is_dir() {
        return Err("Path is not a directory".to_string());
    }
    fs::canonicalize(path)
        .map(simplify_path)
        .or_else(|_| Ok(path.to_path_buf()))
}

pub fn parent_directory(path: &Path) -> Result<PathBuf, String> {
    fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    let canonical = simplify_path(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
    if is_windows_drive_root(&canonical) {
        return Ok(canonical);
    }
    Ok(parent_of_normalized(&canonical))
}

fn entry_from_path(path: &Path) -> Result<FolderEntry, String> {
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => fs::symlink_metadata(path).map_err(|err| io_error_message(err, path))?,
    };
    let is_dir = metadata.is_dir();
    Ok(FolderEntry {
        is_jpeg: !is_dir && is_jpeg_name(&name),
        is_hidden: is_hidden_entry(&name, &metadata),
        is_dir,
        size: if is_dir { 0 } else { metadata.len() },
        modified_ms: system_time_ms(metadata.modified()),
        created_ms: system_time_ms(metadata.created()),
        path: ui_path(&simplify_path(path.to_path_buf())),
        name: name.clone(),
        is_arw: !is_dir && crate::photoshot::is_arw_name(&name),
        is_photoshot: false,
        is_rendering: false,
        display_path: None,
        members: Vec::new(),
        native: path.to_owned(),
    })
}

pub fn sort_entries(entries: &mut [FolderEntry]) {
    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
}

#[cfg(test)]
thread_local! { pub static LISTINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

pub fn list_directory(path: &Path, show_hidden: bool) -> Result<Vec<FolderEntry>, String> {
    let canonical = canonical_directory(path)?;
    let mut entries = Vec::new();
    #[cfg(test)]
    LISTINGS.with(|n| n.set(n.get()+1));
    let reader = fs::read_dir(&canonical).map_err(|err| io_error_message(err, &canonical))?;
    for item in reader {
        crate::workers::checkpoint()?;
        let item = item.map_err(|err| io_error_message(err, &canonical))?;
        let entry_path = item.path();
        let entry = match entry_from_path(&entry_path) {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if entry.is_hidden && !show_hidden {
            continue;
        }
        entries.push(entry);
    }
    sort_entries(&mut entries);
    Ok(entries)
}

pub fn list_ui_folder(raw_path: &str, show_hidden: bool) -> Result<Vec<FolderEntry>, String> {
    if raw_path.trim().is_empty() {
        return Err("Path not found".to_string());
    }
    if let Some(entries) = crate::network::list_network_folder(raw_path, show_hidden)? {
        return Ok(entries);
    }
    let home = home_dir()?;
    let decoded = decode_ui_path(raw_path);
    let expanded = if let Some(text) = decoded.to_str() {
        expand_user_path(text, &home)
    } else {
        decoded
    };
    list_directory(&expanded, show_hidden)
}

pub fn open_folder_path(raw_path: &str, show_hidden: bool) -> Result<OpenFolderResult, String> {
    if raw_path.trim().is_empty() {
        return Err("Path not found".to_string());
    }
    if let Some(result) = crate::network::open_network_folder(raw_path, show_hidden)? {
        return Ok(result);
    }
    let home = home_dir()?;
    let decoded = decode_ui_path(raw_path);
    let expanded = if decoded.to_str().is_some() {
        expand_user_path(decoded.to_str().unwrap_or(raw_path), &home)
    } else {
        decoded
    };
    folder_result(&expanded, show_hidden)
}

pub fn folder_result(local: &Path, show_hidden: bool) -> Result<OpenFolderResult, String> {
    let directory = crate::folder_cache::open_directory(local, show_hidden)?;
    let path = ui_path(&directory.canonical);
    let entries = directory.entries.clone();
    let shots = directory.cards.clone();
    let jpeg_count = shots.len();
    let shot_count = crate::photoshot::shot_count(&shots);
    Ok(OpenFolderResult {
        path,
        item_count: entries.len(),
        jpeg_count,
        shot_count,
        shots,
        entries,
    })
}

/// Prefer `name.jpg.xmp` over `name.xmp`. Matching follows platform case rules and
/// returns the actual on-disk path.
pub fn find_sidecar(jpeg_path: &Path) -> Option<PathBuf> {
    let parent = jpeg_path.parent()?;
    let file_name = jpeg_path.file_name()?.to_str()?;
    let preferred = format!("{file_name}.xmp");
    let stem = jpeg_path.file_stem()?.to_str()?;
    let alternate = format!("{stem}.xmp");

    let mut preferred_match = None;
    let mut alternate_match = None;
    #[cfg(test)]
    LISTINGS.with(|n| n.set(n.get()+1));
    let reader = fs::read_dir(parent).ok()?;
    for item in reader.flatten() {
        let name = item.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if names_equal(name, &preferred) {
            preferred_match = Some(item.path());
        } else if names_equal(name, &alternate) {
            alternate_match = Some(item.path());
        }
    }
    preferred_match.or(alternate_match)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-folders-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_entry(name: &str, is_dir: bool) -> FolderEntry {
        FolderEntry {
            name: name.into(),
            path: name.into(),
            is_dir,
            is_jpeg: !is_dir && is_jpeg_name(name),
            is_hidden: name.starts_with('.'),
            size: if is_dir { 0 } else { 1 },
            modified_ms: None,
            created_ms: None,
            is_arw: !is_dir && crate::photoshot::is_arw_name(name),
            is_photoshot: false,
            is_rendering: false,
            display_path: None,
            members: Vec::new(),
            native: Default::default(),
        }
    }

    #[test]
    fn sorts_folders_before_files_case_insensitively() {
        let mut entries = vec![
            sample_entry("b.jpg", false),
            sample_entry("A", true),
            sample_entry("a.jpg", false),
        ];
        sort_entries(&mut entries);
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["A", "a.jpg", "b.jpg"]);
    }

    #[test]
    fn sort_is_stable_for_equal_case_insensitive_names() {
        let mut entries = vec![
            sample_entry("Photo.jpg", false),
            sample_entry("photo.jpg", false),
        ];
        sort_entries(&mut entries);
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["Photo.jpg", "photo.jpg"]);
    }

    #[test]
    fn hidden_dotfiles_are_detected() {
        let dir = temp_dir("hidden");
        let hidden = dir.join(".secret");
        let visible = dir.join("visible.txt");
        File::create(&hidden).unwrap();
        File::create(&visible).unwrap();
        let hidden_meta = fs::metadata(&hidden).unwrap();
        let visible_meta = fs::metadata(&visible).unwrap();
        assert!(is_hidden_entry(".secret", &hidden_meta));
        assert!(!is_hidden_entry("visible.txt", &visible_meta));
    }

    #[test]
    fn listing_omits_hidden_files_by_default() {
        let dir = temp_dir("list-hidden");
        File::create(dir.join(".secret")).unwrap();
        File::create(dir.join("visible.txt")).unwrap();
        let hidden = list_directory(&dir, false).unwrap();
        let shown = list_directory(&dir, true).unwrap();
        assert_eq!(
            hidden.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
            vec!["visible.txt"]
        );
        assert!(shown.iter().any(|entry| entry.name == ".secret" && entry.is_hidden));
        assert!(shown.iter().any(|entry| entry.name == "visible.txt" && !entry.is_hidden));
    }

    #[test]
    fn listing_validates_missing_and_file_paths() {
        let dir = temp_dir("list-validate");
        let file = dir.join("notes.txt");
        File::create(&file).unwrap();
        assert_eq!(
            list_directory(&dir.join("missing"), false).unwrap_err(),
            "Path not found"
        );
        assert_eq!(
            list_directory(&file, false).unwrap_err(),
            "Path is not a directory"
        );
    }

    #[test]
    fn prefers_jpg_xmp_sidecar() {
        let dir = temp_dir("sidecar");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        File::create(dir.join("photo.xmp")).unwrap();
        File::create(dir.join("photo.jpg.xmp")).unwrap();
        let sidecar = find_sidecar(&jpeg).unwrap();
        assert_eq!(sidecar.file_name().unwrap(), "photo.jpg.xmp");
    }

    #[test]
    fn falls_back_to_stem_sidecar() {
        let dir = temp_dir("sidecar-stem");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        File::create(dir.join("photo.xmp")).unwrap();
        let sidecar = find_sidecar(&jpeg).unwrap();
        assert_eq!(sidecar.file_name().unwrap(), "photo.xmp");
    }

    #[test]
    fn sidecar_matching_is_case_sensitive_on_unix() {
        if cfg!(windows) {
            return;
        }
        let dir = temp_dir("sidecar-case");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        File::create(dir.join("PHOTO.XMP")).unwrap();
        assert!(find_sidecar(&jpeg).is_none());
    }

    #[test]
    fn sidecar_discovery_returns_actual_on_disk_name() {
        let dir = temp_dir("sidecar-ondisk");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        let on_disk = if cfg!(windows) {
            dir.join("PHOTO.JPG.XMP")
        } else {
            dir.join("photo.jpg.xmp")
        };
        File::create(&on_disk).unwrap();
        let sidecar = find_sidecar(&jpeg).unwrap();
        assert_eq!(sidecar.file_name().unwrap(), on_disk.file_name().unwrap());
    }

    #[test]
    fn simplify_path_strips_windows_verbatim_prefixes() {
        assert_eq!(
            simplify_path(PathBuf::from(r"\\?\C:\Users\me\Pictures")),
            PathBuf::from(r"C:\Users\me\Pictures")
        );
        assert_eq!(
            simplify_path(PathBuf::from(r"\\?\UNC\server\share\album")),
            PathBuf::from(r"\\server\share\album")
        );
        assert_eq!(
            simplify_path(PathBuf::from("/home/musuk/Pictures")),
            PathBuf::from("/home/musuk/Pictures")
        );
    }

    #[test]
    fn parent_of_drive_root_file_is_the_drive_root() {
        assert_eq!(
            parent_of_normalized(Path::new(r"C:\photo.jpg")),
            PathBuf::from(r"C:\")
        );
        assert_eq!(
            parent_of_normalized(Path::new(r"\\?\C:\photo.jpg")),
            PathBuf::from(r"C:\")
        );
        assert_eq!(
            parent_of_normalized(Path::new(r"C:\")),
            PathBuf::from(r"C:\")
        );
        assert_eq!(
            parent_of_normalized(Path::new("/home/musuk/photo.jpg")),
            PathBuf::from("/home/musuk")
        );
    }

    #[test]
    fn non_utf8_paths_round_trip_through_ui_encoding() {
        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let dir = canonical_directory(&temp_dir("non-utf8")).unwrap();
            let name = OsString::from_vec(vec![b'p', 0xff, b'.', b'j', b'p', b'g']);
            let path = dir.join(&name);
            assert_eq!(decode_ui_path(&ui_path(&path)), path);
            // APFS rejects invalid UTF-8 filenames before they can be listed.
            if cfg!(target_os = "macos") {
                return;
            }
            File::create(&path).unwrap();
            let entries = list_directory(&dir, false).unwrap();
            let encoded = entries
                .iter()
                .find(|entry| entry.path.starts_with("amba-bytes:"))
                .expect("non-utf8 path should be encoded");
            let decoded = decode_ui_path(&encoded.path);
            assert!(decoded.is_file());
            assert_eq!(decoded, path);
        }
    }

    #[test]
    fn filesystem_roots_are_usable_directories() {
        let roots = list_filesystem_roots();
        assert!(!roots.is_empty());
        for root in roots {
            assert!(Path::new(&root).is_dir(), "{root} should be a directory");
            assert!(!root.contains(r"\\?\"), "{root} should not use a verbatim prefix");
        }
    }

    #[test]
    fn jpeg_path_detection_is_case_insensitive() {
        assert!(is_jpeg_path(Path::new("/tmp/Photo.JPG")));
        assert!(is_jpeg_path(Path::new("/tmp/shot.jpeg")));
        assert!(!is_jpeg_path(Path::new("/tmp/photo.jpg.xmp")));
        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let raw = PathBuf::from(OsString::from_vec(vec![b'p', 0xff, b'.', b'j', b'p', b'g']));
            assert!(is_jpeg_path(&raw));
        }
    }

    #[test]
    fn listing_permission_denied_path_reports_permission_denied() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            struct RestorePerms(PathBuf);
            impl Drop for RestorePerms {
                fn drop(&mut self) {
                    let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
                }
            }

            let dir = temp_dir("list-denied");
            File::create(dir.join("secret.txt")).unwrap();
            let _restore = RestorePerms(dir.clone());
            if fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).is_err() {
                return;
            }
            match list_directory(&dir, false) {
                Err(err) => assert_eq!(err, "Permission denied"),
                Ok(_) => {
                    // Root or a permissive filesystem can still list mode 000 directories.
                }
            }
        }
    }
}
