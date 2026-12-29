//! Read-only Windows portable devices. The renderer only sees paths from this
//! catalog, never arbitrary shell parsing names or device identifiers.
use crate::{folders, histogram, metadata, network, shell, storage::Location, thumbnails};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    fs::OpenOptions,
    io::Write,
    path::Path,
    os::windows::fs::OpenOptionsExt,
    sync::{Arc, LazyLock, Mutex},
};
use tempfile::NamedTempFile;
use windows::{
    Win32::{
        Storage::{EnhancedStorage::{PKEY_FileName, PKEY_Size}, FileSystem::FILE_FLAG_DELETE_ON_CLOSE},
        System::{Com::IStream, SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_HIDDEN}},
        UI::Shell::{BHID_Stream, FOLDERID_ComputerFolder, IShellItem, IShellItem2,
            SHCreateItemFromIDList, SHGetIDListFromObject, ILGetSize, ILFree,
            SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY},
    },
    core::Interface,
};

#[derive(Clone)]
struct Item {
    parsing_name: String,
    pidl: Arc<[u8]>,
    entry: folders::FolderEntry,
}

// MTP parsing names (notably Pixel storage IDs) cannot always be parsed back.
// Copy the complete absolute PIDL so each worker creates its own apartment-local item.
fn shell_id(item: &IShellItem) -> windows::core::Result<Arc<[u8]>> {
    unsafe {
        let id = SHGetIDListFromObject(item)?;
        let len = ILGetSize(Some(id)) as usize;
        let bytes = Arc::from(std::slice::from_raw_parts(id.cast::<u8>(), len));
        ILFree(Some(id));
        Ok(bytes)
    }
}

impl Item {
    fn reopen(&self) -> windows::core::Result<IShellItem> {
        // The shell provided the immutable, terminated list and it outlives this call.
        unsafe { SHCreateItemFromIDList(self.pidl.as_ptr().cast()) }
    }
}

static ITEMS: LazyLock<Mutex<HashMap<String, Item>>> = LazyLock::new(Default::default);
static PREVIEWS: Mutex<VecDeque<(String, Arc<NamedTempFile>)>> = Mutex::new(VecDeque::new());

fn describe(item: IShellItem, parent: Option<&str>) -> Option<Item> {
    let flags = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_HIDDEN).ok()? };
    let is_dir = flags.contains(SFGAO_FOLDER);
    if flags.contains(SFGAO_FILESYSTEM) || (parent.is_none() && !is_dir) {
        return None;
    }
    let parsing_name = shell::name(&item, SIGDN_DESKTOPABSOLUTEPARSING)?;
    // Exclude virtual "This PC" shortcuts unrelated to portable storage.
    if parent.is_none() && !parsing_name.contains(r"\\?\") {
        return None;
    }
    let props = item.cast::<IShellItem2>().ok();
    let name = props.as_ref().filter(|_| !is_dir)
        .and_then(|props| unsafe { shell::take_string(props.GetString(&PKEY_FileName).ok()?) })
        .filter(|s| !s.is_empty())
        .or_else(|| shell::name(&item, SIGDN_NORMALDISPLAY))?;
    let path = match parent {
        Some(folder) => format!("{folder}/{}", network::percent_encode(&name)),
        None => {
            let id: String = Sha256::digest(&parsing_name)[..8].iter().map(|b| format!("{b:02x}")).collect();
            format!("device://{id}")
        }
    };
    let size = props.filter(|_| !is_dir)
        .and_then(|props| unsafe { props.GetUInt64(&PKEY_Size).ok() })
        .unwrap_or(0);
    let entry = folders::FolderEntry {
        is_jpeg: !is_dir && folders::is_jpeg_name(&name),
        is_hidden: flags.contains(SFGAO_HIDDEN),
        name, path, size, is_dir, is_arw: false, is_photoshot: false, is_rendering: false,
        created_ms: None, modified_ms: None, display_path: None, members: vec![], artifacts: vec![], native: Default::default(),
        metadata_sidecars: vec![],
    };
    Some(Item { parsing_name, pidl: shell_id(&item).ok()?, entry })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_photo_stream_supports_preview_without_modifying_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("photo 1.jpg");
        image::RgbImage::new(12, 8).save(&source).unwrap();
        let original = std::fs::read(&source).unwrap();
        let item = Item {
            parsing_name: source.to_string_lossy().to_string(),
            pidl: shell::apartment(|| {
                let file = unsafe { windows::Win32::UI::Shell::SHCreateItemFromParsingName(
                    &windows::core::HSTRING::from(source.as_os_str()), None)? };
                shell_id(&file)
            }).unwrap(),
            entry: folders::FolderEntry {
                name: "photo 1.jpg".into(), path: "device://test/photo%201.jpg".into(),
                is_dir: false, is_jpeg: true, is_hidden: false, size: original.len() as u64,
                is_arw: false, is_photoshot: false, is_rendering: false, created_ms: None,
                modified_ms: None, display_path: None, members: vec![], artifacts: vec![], native: Default::default(),
                metadata_sidecars: vec![],
            },
        };
        let file = preview(&item).unwrap();
        assert_eq!(std::fs::read(file.path()).unwrap(), original);
        assert!(thumbnails::read_image_path(file.path()).is_ok());
        assert!(thumbnails::load_thumbnail(file.path()).unwrap().file_path.is_some());
        assert_eq!(std::fs::read(&source).unwrap(), original);
    }
}

fn enumerate(parent: Option<&Item>) -> Result<Vec<folders::FolderEntry>, String> {
    let path = parent.map(|item| item.entry.path.as_str());
    let items = shell::apartment(|| {
        let folder = match parent {
            None => shell::known_folder(&FOLDERID_ComputerFolder)?,
            Some(item) => item.reopen()?,
        };
        let mut items = Vec::new();
        shell::children(&folder, |child| {
            if let Some(item) = describe(child, path) {
                items.push(item);
            }
        })?;
        Ok(items)
    }).map_err(|err| format!("Cannot list device. Check the USB connection and unlock the device. {err}"))?;
    let mut catalog = ITEMS.lock().map_err(|_| "Device catalog unavailable")?;
    let mut entries = Vec::new();
    let mut known = std::collections::HashSet::new();
    for item in items {
        known.insert(item.entry.path.clone());
        entries.push(item.entry.clone());
        catalog.insert(item.entry.path.clone(), item);
    }
    let prefix = path.map_or("device://".to_string(), |p| format!("{p}/"));
    catalog.retain(|key, _| {
        let Some(rest) = key.strip_prefix(&prefix) else { return true };
        let child = rest.split('/').next().unwrap_or_default();
        known.contains(&key[..prefix.len() + child.len()])
    });
    folders::sort_entries(&mut entries);
    Ok(entries)
}

pub fn locations() -> Result<Vec<Location>, String> {
    // Device identities can be reused after a disconnect.
    PREVIEWS.lock().map_err(|_| "Device preview unavailable")?.clear();
    Ok(enumerate(None)?.into_iter().map(|item| Location {
        name: item.name, path: item.path,
    }).collect())
}

// MTP files have no filesystem path. Serialize transfers, reuse a small number
// of recent images and let Windows remove them even if the backend is killed.
fn preview(item: &Item) -> Result<Arc<NamedTempFile>, String> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let name = Path::new(&item.entry.name);
    if item.entry.is_dir || !folders::is_image_path(name) || item.entry.size > LIMIT {
        return Err("Portable preview requires an image up to 128 MiB".into());
    }
    let mut cache = PREVIEWS.lock().map_err(|_| "Device preview unavailable")?;
    if let Some((_, file)) = cache.iter().find(|(key, _)| key == &item.parsing_name) {
        return Ok(file.clone());
    }
    let suffix = format!(".{}", name.extension().unwrap_or_default().to_string_lossy());
    let mut file = tempfile::Builder::new().suffix(&suffix).make(|path| {
        OpenOptions::new().create_new(true).read(true).write(true)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0).open(path)
    }).map_err(|err| err.to_string())?;
    shell::apartment(|| {
        // The COM stream and writable buffer live for the synchronous read.
        let source = item.reopen()?;
        let stream: IStream = unsafe { source.BindToHandler(None, &BHID_Stream)? };
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let mut count = 0;
            unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut count)).ok()? };
            if count == 0 { break; }
            total += count as u64;
            if total > LIMIT || file.write_all(&buf[..count as usize]).is_err() {
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
            }
        }
        Ok(())
    }).map_err(|err| format!("Cannot read device photo: {err}"))?;
    let file = Arc::new(file);
    cache.push_front((item.parsing_name.clone(), file.clone()));
    cache.truncate(4);
    Ok(file)
}

pub fn invoke(cmd: &str, path: &str, hidden: bool) -> Result<Value, String> {
    let item = ITEMS.lock().map_err(|_| "Device catalog unavailable")?
        .get(path).cloned().ok_or("Device unavailable. Refresh Files and try again.")?;
    let entry = &item.entry;
    match cmd {
        "list_dir" | "open_folder" => {
            let mut entries = enumerate(Some(&item))?;
            entries.retain(|e| hidden || !e.is_hidden);
            if cmd == "list_dir" { return Ok(json!(entries)); }
            let shots: Vec<_> = entries.iter()
                .filter(|e| !e.is_dir && folders::is_image_path(Path::new(&e.name)))
                .collect();
            Ok(json!({ "path": path, "entries": entries, "shots": shots,
                "itemCount": entries.len(), "shotCount": shots.len(), "jpegCount": shots.iter().filter(|e| e.is_jpeg).count() }))
        }
        "folder_geo_points" => Ok(json!([])),
        "read_metadata_fields" => {
            let file = preview(&item)?;
            let mut groups = crate::metadata_fields::read(file.path());
            for group in &mut groups {
                group.source = entry.name.clone();
            }
            Ok(json!(groups))
        }
        "read_metadata" if !entry.is_jpeg => Ok(json!(entry)),
        "read_metadata" => {
            let mut data = metadata::read_metadata(preview(&item)?.path())?;
            data.name = entry.name.clone();
            data.path = path.into();
            data.created_ms = None;
            data.modified_ms = None;
            Ok(json!(data))
        }
        "load_thumbnail" => Ok(json!(thumbnails::load_thumbnail(preview(&item)?.path())?)),
        "read_text_preview" if !entry.is_dir && crate::text_preview::supported(Path::new(&entry.name)) => {
            let bytes = shell::apartment(|| {
                let source = item.reopen()?;
                let stream: IStream = unsafe { source.BindToHandler(None, &BHID_Stream)? };
                let mut data = vec![0u8; crate::text_preview::LIMIT + 1];
                let mut used = 0;
                while used < data.len() {
                    let mut count = 0;
                    let buf = &mut data[used..];
                    unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut count)).ok()? };
                    if count == 0 { break; }
                    used += count as usize;
                }
                data.truncate(used);
                Ok(data)
            }).map_err(|e| format!("Cannot read device file: {e}"))?;
            crate::text_preview::decode(bytes)
        }
        "read_image_path" => Ok(json!(thumbnails::read_image_path(preview(&item)?.path())?)),
        "image_histogram" => Ok(json!(histogram::image_histogram(preview(&item)?.path())?)),
        "path_exists" => Ok(json!(true)),
        _ => Err("Portable devices are read-only".into()),
    }
}
