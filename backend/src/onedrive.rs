//! GNOME owns the account and credentials. GVfs paths identify tree rows
//! and photo groups. GIO performs the actual I/O without blocking on FUSE.
use gio::{glib, prelude::*};
use std::io;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const SCHEME: &str = "onedrive://";
pub const UNAVAILABLE: &str = "OneDrive unavailable. Connect Microsoft 365 in GNOME Online Accounts, open OneDrive in Files and check that gvfs-fuse is installed.";

pub fn is_uri(raw: &str) -> bool {
    raw.get(..SCHEME.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(SCHEME))
}

// A test worker can exercise the GIO pipeline against an isolated directory.
#[cfg(test)]
thread_local! {
    static TEST_GVFS: std::cell::OnceCell<PathBuf> = const { std::cell::OnceCell::new() };
}

pub fn mount_root(path: &Path) -> Option<&Path> {
    memchr::memmem::find(path.as_os_str().as_encoded_bytes(), b"/onedrive:")?;
    let gvfs = crate::network::gvfs_root();
    #[cfg(test)]
    let gvfs = TEST_GVFS.with(|cell| cell.get().cloned()).or(gvfs);
    let gvfs = gvfs?;
    // Permission checks also see the resolved path when XDG_RUNTIME_DIR
    // is a symlink. Resolve only its parent to avoid probing the FUSE mount.
    let relative = path.strip_prefix(&gvfs).ok().or_else(|| {
        let runtime = gvfs.parent()?.canonicalize().ok()?;
        path.strip_prefix(runtime.join("gvfs")).ok()
    })?;
    let name = relative.iter().next()?.to_str()?;
    if !name.starts_with("onedrive:") {
        return None;
    }
    path.ancestors().nth(relative.components().count() - 1)
}

pub fn uri(path: &Path) -> Option<String> {
    mount_root(path)?;
    let uri = gio::File::for_path(path).uri();
    is_uri(&uri).then(|| uri.to_string())
}

pub fn label(path: &Path) -> Option<String> {
    let uri = uri(path)?;
    let account = uri.strip_prefix(SCHEME)?.split('/').next()?;
    Some(format!("OneDrive — {account}"))
}

fn split_uri(raw: &str) -> Result<(&str, PathBuf), String> {
    let invalid = "Invalid OneDrive address";
    if !is_uri(raw) || raw.contains('\0') {
        return Err(invalid.into());
    }
    let mut parts = raw[SCHEME.len()..].split('/');
    let account = parts.next().ok_or(invalid)?;
    let (user, domain) = account.split_once('@').ok_or(invalid)?;
    if user.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || account.contains([':', '?', '#', '\\'])
        || account.contains(char::is_whitespace)
    {
        return Err(invalid.into());
    }
    let mut relative = PathBuf::new();
    for part in parts.filter(|p| !p.is_empty()) {
        let name = percent_encoding::percent_decode_str(part)
            .decode_utf8()
            .map_err(|_| invalid)?;
        if matches!(name.as_ref(), "." | "..") || name.contains(['/', '\\', '\0']) {
            return Err(invalid.into());
        }
        relative.push(name.as_ref());
    }
    Ok((account, relative))
}

pub fn is_root_uri(raw: &str) -> bool {
    split_uri(raw).is_ok_and(|(_, path)| path.as_os_str().is_empty())
}

pub fn resolve(raw: &str) -> Result<PathBuf, String> {
    let (account, relative) = split_uri(raw)?;
    let root = gio::File::for_uri(&format!("{SCHEME}{account}/"));
    if root.path().is_none() {
        let mount = root
            .mount_enclosing_volume_future(gio::MountMountFlags::NONE, gio::MountOperation::NONE);
        let result = CONTEXT.with(|context| {
            context.block_on(glib::future_with_timeout(Duration::from_secs(15), mount))
        });
        match result {
            Err(_) => return Err(format!("{UNAVAILABLE} (Connection timed out)")),
            Ok(Err(err)) if !err.matches(gio::IOErrorEnum::AlreadyMounted) => {
                return Err(format!("{UNAVAILABLE} ({err})"));
            }
            _ => {}
        }
    }
    let path = root
        .path()
        .filter(|p| mount_root(p) == Some(p.as_path()))
        .ok_or(UNAVAILABLE)?;
    Ok(path.join(relative))
}

// Each backend worker owns its GIO callbacks. Reuse its context so late
// cancellation completions can drain after a provider timeout.
thread_local! {
    static CONTEXT: glib::MainContext = glib::MainContext::new();
    static RETRY_AFTER: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

pub fn preview(path: &Path, size: i32) -> Option<Vec<u8>> {
    if RETRY_AFTER
        .get()
        .is_some_and(|until| until > Instant::now())
    {
        return None;
    }
    let file = remote(path).ok()?;
    let load = async {
        let priority = glib::Priority::DEFAULT;
        let info = file
            .query_info_future("preview::icon", gio::FileQueryInfoFlags::NONE, priority)
            .await
            .ok()?;
        let icon = info
            .attribute_object("preview::icon")?
            .downcast::<gio::LoadableIcon>()
            .ok()?;
        let (stream, _) = icon.load_future(size).await.ok()?;
        let mut bytes = Vec::new();
        while bytes.len() <= 2 * 1024 * 1024 {
            let chunk = stream.read_bytes_future(64 * 1024, priority).await.ok()?;
            if chunk.is_empty() {
                return Some(bytes);
            }
            bytes.extend_from_slice(&chunk);
        }
        None
    };
    match CONTEXT.with(|ctx| ctx.block_on(glib::future_with_timeout(Duration::from_secs(3), load)))
    {
        Ok(data) => data,
        Err(_) => {
            RETRY_AFTER.set(Some(Instant::now() + Duration::from_secs(60)));
            None
        }
    }
}

const ATTRIBUTES: &str =
    "standard::name,standard::type,standard::size,standard::is-hidden,time::modified,time::created";

fn remote(path: &Path) -> Result<gio::File, String> {
    let file = gio::File::for_path(path);
    #[cfg(test)]
    if TEST_GVFS.with(|cell| cell.get().is_some_and(|root| path.starts_with(root))) {
        return Ok(file);
    }
    if !file.has_uri_scheme("onedrive") {
        return Err(UNAVAILABLE.into());
    }
    Ok(file)
}

fn entry(path: &Path, info: &gio::FileInfo) -> crate::folders::FolderEntry {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let is_dir = info.file_type() == gio::FileType::Directory;
    let timestamp = |key| {
        info.has_attribute(key)
            .then(|| (info.attribute_uint64(key) as i64).saturating_mul(1000))
    };
    crate::folders::FolderEntry {
        native: path.to_owned(),
        path: crate::folders::local_fs_ui_path(path),
        is_hidden: (info.has_attribute("standard::is-hidden") && info.is_hidden())
            || name.starts_with('.'),
        is_jpeg: !is_dir && crate::folders::is_jpeg_name(&name),
        is_arw: !is_dir && crate::photoshot::is_arw_name(&name),
        name,
        is_dir,
        size: if info.has_attribute("standard::size") {
            info.size().max(0) as u64
        } else {
            0
        },
        modified_ms: timestamp("time::modified"),
        created_ms: timestamp("time::created"),
        ..Default::default()
    }
}

// A GVfs backend can take longer than the requested cancellation to
// acknowledge it. Limit the wait on the Amba worker as well.
fn wait<T>(seconds: u64, operation: impl Future<Output = Result<T, glib::Error>>) -> io::Result<T> {
    CONTEXT
        .with(|ctx| {
            ctx.block_on(glib::future_with_timeout(
                Duration::from_secs(seconds),
                operation,
            ))
        })
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "OneDrive timed out. Refresh and retry.",
            )
        })?
        .map_err(io::Error::other)
}

pub fn info(path: &Path) -> Result<crate::folders::FolderEntry, String> {
    let info = wait(
        30,
        remote(path)?.query_info_future(
            ATTRIBUTES,
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        ),
    )
    .map_err(|e| format!("Could not access OneDrive item: {e}"))?;
    Ok(entry(path, &info))
}

pub fn preview_info(path: &Path) -> Result<crate::folders::FolderEntry, String> {
    crate::folder_cache::listed_cloud_file(path).map_or_else(|| info(path), Ok)
}

pub fn list(path: &Path) -> Result<Vec<crate::folders::FolderEntry>, String> {
    list_children(&remote(path)?, path)
}

fn list_children(
    file: &gio::File,
    path: &Path,
) -> Result<Vec<crate::folders::FolderEntry>, String> {
    let priority = glib::Priority::DEFAULT;
    let reader = wait(
        120,
        file.enumerate_children_future(ATTRIBUTES, gio::FileQueryInfoFlags::NONE, priority),
    )
    .map_err(|e| format!("Could not list OneDrive folder: {e}"))?;
    let mut entries = Vec::new();
    loop {
        crate::workers::checkpoint()?;
        let batch =
            wait(120, reader.next_files_future(256, priority)).map_err(|e| e.to_string())?;
        if batch.is_empty() {
            break;
        }
        for info in batch {
            let name = info.name();
            if name.file_name() != Some(name.as_os_str()) {
                return Err("Invalid OneDrive file name".into());
            }
            entries.push(entry(&path.join(name), &info));
        }
    }
    crate::folders::sort_entries(&mut entries);
    Ok(entries)
}

pub fn reader(path: &Path) -> io::Result<impl io::Read> {
    RemoteReader::open(&remote(path).map_err(io::Error::other)?)
}

struct RemoteReader(gio::FileInputStream);

impl RemoteReader {
    fn open(file: &gio::File) -> io::Result<Self> {
        wait(30, file.read_future(glib::Priority::DEFAULT)).map(Self)
    }
}

impl io::Read for RemoteReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        crate::workers::checkpoint().map_err(io::Error::other)?;
        let bytes = wait(
            30,
            self.0
                .read_bytes_future(buf.len().min(256 * 1024), glib::Priority::DEFAULT),
        )?;
        buf[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}

// Electron needs a native file for the viewer. Keep only a small number of
// recently viewed originals and share the download with the histogram.
pub fn viewer_file(path: &Path) -> Result<PathBuf, String> {
    use std::{collections::VecDeque, sync::Mutex};
    static RECENT: Mutex<VecDeque<(PathBuf, String, tempfile::NamedTempFile)>> =
        Mutex::new(VecDeque::new());
    let item = preview_info(path)?;
    let stamp = format!("{:?}:{}", item.modified_ms, item.size);
    // Coalesce a viewer and histogram for the same file without holding
    // the cache mutex across network I/O for unrelated images.
    use std::hash::{DefaultHasher, Hash, Hasher};
    static LOCKS: [Mutex<()>; 64] = [const { Mutex::new(()) }; 64];
    let mut hash = DefaultHasher::new();
    path.hash(&mut hash);
    let _guard = LOCKS[hash.finish() as usize % LOCKS.len()]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let recent = || RECENT.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut files = recent();
        if let Some(index) = files
            .iter()
            .position(|(p, version, _)| p == path && version == &stamp)
        {
            let entry = files.remove(index).unwrap();
            let local = entry.2.path().to_owned();
            files.push_front(entry);
            return Ok(local);
        }
    }
    let directory = std::env::var_os("AMBA_ONEDRIVE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut file = tempfile::Builder::new()
        .prefix("amba-onedrive-")
        .suffix(&format!(".{}", path.extension().unwrap_or_default().to_string_lossy()))
        .tempfile_in(directory)
        .map_err(|e| e.to_string())?;
    download(path, file.as_file_mut(), item.size)?;
    let local = file.path().to_owned();
    let mut recent = recent();
    recent.push_front((path.to_owned(), stamp, file));
    recent.truncate(4);
    Ok(local)
}

fn download(path: &Path, dest: &mut std::fs::File, size: u64) -> Result<(), String> {
    download_file(&remote(path)?, dest, size)
}

fn download_file(source: &gio::File, dest: &mut std::fs::File, size: u64) -> Result<(), String> {
    let stream = RemoteReader::open(source).map_err(|e| e.to_string())?;
    let mut input = io::BufReader::with_capacity(256 * 1024, stream);
    let received = io::copy(&mut input, dest).map_err(|e| e.to_string())?;
    if received != size {
        return Err("Incomplete OneDrive download. Refresh and retry.".into());
    }
    Ok(())
}

pub fn copy_to(source: &Path, dest: &Path) -> Result<(), String> {
    let item = info(source)?;
    if item.is_dir {
        std::fs::create_dir(dest).map_err(|e| e.to_string())?;
        for child in list(source)? {
            copy_to(&child.native, &dest.join(child.name))?;
        }
        return Ok(());
    }
    // A disconnected account must never leave a truncated photo at its final name.
    let mut file =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or("Missing destination folder")?)
            .map_err(|e| e.to_string())?;
    download(source, file.as_file_mut(), item.size)?;
    if let Some(ms) = item.modified_ms.and_then(|ms| u64::try_from(ms).ok()) {
        let _ = file
            .as_file()
            .set_modified(std::time::UNIX_EPOCH + Duration::from_millis(ms));
    }
    file.persist_noclobber(dest).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_root_matches_discovery_and_parent_with_trailing_separators() {
        use crate::storage::Address;
        let gvfs = PathBuf::from("/test/gvfs");
        TEST_GVFS.with(|cell| cell.set(gvfs).unwrap());
        let root = "/test/gvfs/onedrive:host=example.com,user=user";
        let pasted = Address::parse(&format!("{root}//"));
        let album = Address::parse(&format!("{root}/Я тут /"));
        assert_eq!(pasted.native().unwrap().as_os_str(), root);
        assert_eq!(pasted.parent().unwrap(), root);
        assert_eq!(album.parent().unwrap(), root);
        assert_eq!(
            album.native().unwrap().to_str().unwrap(),
            format!("{root}/Я тут ")
        );
    }

    #[test]
    fn addresses_decode_each_segment_once() {
        let (account, path) = split_uri(
            "OneDrive://test+photos@example.com/OneDrive/%D0%AF%20тут/100%25%20%2520%23/",
        )
        .unwrap();
        assert_eq!(account, "test+photos@example.com");
        assert_eq!(path, Path::new("OneDrive/Я тут/100% %20#"));
        assert_eq!(split_uri("onedrive://a@b/").unwrap().1, Path::new(""));
        for invalid in [
            "",
            "a@b/..",
            "a@b/x/%2E%2e",
            "a@b/%2fetc",
            "a@b/%00",
            "a@b/%FF",
            "a@b/.",
            "a@b/\\",
            "a:b@c/",
        ] {
            assert!(
                split_uri(&format!("{SCHEME}{invalid}")).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn gio_lists_and_downloads_without_touching_originals() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("Фото %20.jpg");
        let bytes = include_bytes!("../../scripts/fixtures/alpha.jpg");
        std::fs::write(&image, bytes).unwrap();
        let entries = list_children(&gio::File::for_path(dir.path()), dir.path()).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_jpeg);
        assert_eq!(entries[0].native, image);
        let source = gio::File::for_path(&image);
        let mut output = tempfile::NamedTempFile::new().unwrap();
        download_file(&source, output.as_file_mut(), entries[0].size).unwrap();
        assert_eq!(std::fs::read(output.path()).unwrap(), bytes);
        assert!(
            download_file(
                &source,
                &mut tempfile::tempfile().unwrap(),
                entries[0].size + 1
            )
            .is_err()
        );
    }

    #[test]
    fn folder_collision_allows_keep_both_but_not_unverified_replace() {
        use serde_json::json;
        use std::fs;

        let root = tempfile::tempdir().unwrap();
        let gvfs = root.path().join("gvfs");
        let source = gvfs.join("onedrive:host=example.com,user=user/OneDrive/Album");
        TEST_GVFS.with(|cell| cell.set(gvfs).unwrap());
        let dest = root.path().join("local");
        fs::create_dir_all(source.join("sub")).unwrap();
        fs::write(source.join("sub/photo.jpg"), "remote").unwrap();
        fs::create_dir_all(dest.join("Album")).unwrap();
        fs::write(dest.join("Album/local.jpg"), "local").unwrap();
        let backend = crate::Backend::new();
        let mut args = json!({"destDir":dest,"sources":[source]});
        args["plan"] = crate::handle_command(&backend, "plan_transfer", &args).unwrap();
        assert_eq!(args["plan"][0]["conflict"], true);
        args["choices"] = json!(["replace"]);
        assert!(crate::handle_command(&backend, "copy_paths", &args).is_err());
        args["choices"] = json!(["keepBoth"]);
        let copied = crate::handle_command(&backend, "copy_paths", &args).unwrap();
        assert_eq!(copied["outcomes"][0]["status"], "completed", "{copied}");
        assert_eq!(fs::read(dest.join("Album (1)/sub/photo.jpg")).unwrap(), b"remote");
        assert_eq!(fs::read(dest.join("Album/local.jpg")).unwrap(), b"local");
        assert_eq!(fs::read(source.join("sub/photo.jpg")).unwrap(), b"remote");
    }

    #[test]
    fn browse_view_and_copy_shot_using_gio() {
        use serde_json::json;
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let gvfs = dir.path().join("gvfs");
        let folder = gvfs.join("onedrive:host=example.com,user=user/OneDrive/Фото");
        TEST_GVFS.with(|cell| cell.set(gvfs).unwrap());
        fs::create_dir_all(&folder).unwrap();
        let image = folder.join("alpha.jpg");
        let bytes = include_bytes!("../../scripts/fixtures/alpha.jpg");
        fs::write(&image, bytes).unwrap();
        fs::write(folder.join("alpha.xmp"), b"<xmp/>").unwrap();
        let backend = crate::Backend::new();
        let ask = |cmd, args| crate::handle_command(&backend, cmd, &args).unwrap();
        let opened = ask("open_folder", json!({"path":folder}));
        assert_eq!(opened["location"]["provider"], "onedrive");
        assert_eq!(opened["jpegCount"], 1);
        assert_eq!(opened["geo"]["needsScan"], true);
        let args = json!({"path":image});
        assert_eq!(ask("read_metadata", args.clone())["isJpeg"], true);
        let local = ask("read_image_path", args.clone());
        let local = Path::new(local.as_str().unwrap());
        assert_ne!(local, image);
        assert_eq!(fs::read(local).unwrap(), bytes);
        assert_eq!(
            ask("image_histogram", args.clone())["red"]
                .as_array()
                .unwrap()
                .len(),
            256
        );
        let thumb = ask("load_thumbnail", args.clone());
        assert!(thumb["filePath"].is_string());
        // A provider can stop answering item queries after a successful listing.
        // Cached previews should remain usable until the next folder refresh.
        // Refresh after decoding. Other parallel fixtures can evict the earlier listing.
        ask("open_folder", json!({"path":folder}));
        let moved = folder.join("away.jpg");
        fs::rename(&image, &moved).unwrap();
        assert_eq!(ask("load_thumbnail", args.clone())["filePath"], thumb["filePath"]);
        assert_eq!(ask("read_image_path", args.clone()), local.to_str().unwrap());
        ask("open_folder", json!({"path":folder}));
        assert!(preview_info(&image).is_err());
        fs::rename(&moved, &image).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let mut args = json!({"destDir":dest.path(),"sources":[image]});
        args["plan"] = ask("plan_transfer", args.clone());
        args["choices"] = json!(["keepBoth"]);
        let copied = ask("copy_paths", args);
        assert_eq!(copied["outcomes"].as_array().unwrap().len(), 2);
        for name in ["alpha.jpg", "alpha.xmp"] {
            assert_eq!(
                fs::read(folder.join(name)).unwrap(),
                fs::read(dest.path().join(name)).unwrap()
            );
        }
        fs::remove_file(local).unwrap();
    }
}
