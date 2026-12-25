use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use crate::folders::{self, FolderEntry};

#[derive(Debug, Clone)]
pub struct ShotMember {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Photoshot {
    pub path: PathBuf,
    pub name: String,
    pub arw: Option<ShotMember>,
    // Exact matches in display order. Named edits are independent renderings.
    pub jpegs: Vec<ShotMember>,
    pub sidecars: Vec<ShotMember>,
    pub renderings: Vec<ShotMember>,
}

impl Photoshot {
    pub fn members(&self) -> impl Iterator<Item = &ShotMember> {
        self.arw.iter().chain(&self.jpegs).chain(&self.sidecars)
    }

    pub fn is_companion(&self, path: &Path) -> bool {
        self.arw.is_some()
            && self
                .jpegs
                .iter()
                .any(|m| m.path.file_name() == path.file_name())
    }

    pub fn is_rendering(&self, path: &Path) -> bool {
        self.renderings
            .iter()
            .any(|m| m.path.file_name() == path.file_name())
    }
}

pub fn is_arw_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".arw")
}

pub fn is_arw_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|value| value.to_str())
        .map(is_arw_name)
        .unwrap_or(false)
}

fn file_stem_name(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name)
}

pub fn capture_stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let stem = file_stem_name(name);
    if (lower.ends_with(".jpg") || lower.ends_with(".jpeg"))
        && stem.to_ascii_lowercase().ends_with(".arw")
        && stem.len() > 4
    {
        return stem[..stem.len() - 4].to_string();
    }
    stem.to_string()
}

fn stem_key(stem: &str) -> String {
    stem.to_ascii_lowercase()
}

fn jpeg_preview_rank(name: &str) -> (bool, bool) {
    // Processed RAW before camera JPEG, then .jpg before .jpeg.
    (
        !is_arw_name(file_stem_name(name)),
        name.to_ascii_lowercase().ends_with(".jpeg"),
    )
}

fn member_from_entry(parent: &Path, entry: &FolderEntry) -> ShotMember {
    ShotMember {
        path: parent.join(&entry.name),
        name: entry.name.clone(),
    }
}

fn find_named<'a>(entries: &'a [FolderEntry], wanted: &str) -> Option<&'a FolderEntry> {
    entries
        .iter()
        .find(|entry| !entry.is_dir && entry.name.eq_ignore_ascii_case(wanted))
}

pub(crate) fn group_folder(parent: &Path, entries: &[FolderEntry]) -> Vec<Photoshot> {
    let files: Vec<&FolderEntry> = entries.iter().filter(|entry| !entry.is_dir).collect();
    let mut shots_by_stem: HashMap<String, Photoshot> = HashMap::new();
    for entry in files.iter().filter(|e| e.is_arw) {
        let name = capture_stem(&entry.name);
        shots_by_stem.insert(
            stem_key(&name),
            Photoshot {
                name,
                path: parent.join(&entry.name),
                arw: Some(member_from_entry(parent, entry)),
                jpegs: Vec::new(),
                sidecars: Vec::new(),
                renderings: Vec::new(),
            },
        );
    }

    for entry in files.iter().filter(|e| e.is_jpeg) {
        let key = stem_key(&capture_stem(&entry.name));
        let member = member_from_entry(parent, entry);
        if let Some(shot) = shots_by_stem.get_mut(&key) {
            if shot.arw.is_some() {
                shot.jpegs.push(member);
            } else {
                shot.renderings.push(member);
            }
            continue;
        }
        // An exact capture always wins over a shorter dash/underscore prefix.
        let owner = key
            .rmatch_indices(['-', '_'])
            .map(|(index, _)| &key[..index])
            .find(|prefix| shots_by_stem.contains_key(*prefix));
        if let Some(owner) = owner {
            shots_by_stem
                .get_mut(owner)
                .unwrap()
                .renderings
                .push(member);
            continue;
        }
        shots_by_stem.insert(
            key,
            Photoshot {
                name: entry.name.clone(),
                path: member.path.clone(),
                arw: None,
                jpegs: vec![member],
                sidecars: Vec::new(),
                renderings: Vec::new(),
            },
        );
    }

    for shot in shots_by_stem.values_mut() {
        if let Some(raw) = &shot.arw {
            shot.jpegs.sort_by_key(|jpeg| jpeg_preview_rank(&jpeg.name));
            // Keep legacy sidecars readable until the next explicit metadata save.
            for name in [format!("{}.xmp", shot.name), format!("{}.xmp", raw.name)] {
                if let Some(entry) = find_named(entries, &name) {
                    shot.sidecars.push(member_from_entry(parent, entry));
                }
            }
        } else if let Some(path) = folders::find_sidecar(&shot.path) {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            shot.sidecars.push(ShotMember { path, name });
        }
        shot.renderings
            .sort_by_key(|member| member.name.to_lowercase());
    }

    let mut shots: Vec<Photoshot> = shots_by_stem.into_values().collect();
    shots.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    shots
}

fn shot_size(shot: &Photoshot, entries: &[FolderEntry]) -> u64 {
    shot.members()
        .map(|member| {
            find_named(entries, &member.name)
                .map(|entry| entry.size)
                .unwrap_or_else(|| {
                    fs::metadata(&member.path)
                        .map(|meta| meta.len())
                        .unwrap_or(0)
                })
        })
        .sum()
}

#[cfg(test)]
fn folder_view_items(parent: &Path, entries: &[FolderEntry]) -> Vec<FolderEntry> {
    project(&group_folder(parent, entries), entries)
}

pub fn project(shots: &[Photoshot], entries: &[FolderEntry]) -> Vec<FolderEntry> {
    let mut items = Vec::new();
    for shot in shots {
        let primary = shot
            .members()
            .next()
            .and_then(|member| find_named(entries, &member.name));
        let display_path = shot
            .jpegs
            .first()
            .map(|member| folders::ui_path(&member.path));
        items.push(FolderEntry {
            name: shot.name.clone(),
            path: folders::ui_path(&shot.path),
            is_dir: false,
            is_jpeg: true,
            is_hidden: primary.is_some_and(|entry| entry.is_hidden),
            size: shot_size(shot, entries),
            modified_ms: primary.and_then(|entry| entry.modified_ms),
            created_ms: primary.and_then(|entry| entry.created_ms),
            is_arw: shot.arw.is_some(),
            is_photoshot: true,
            is_rendering: false,
            display_path,
            members: shot.members().map(|m| folders::ui_path(&m.path)).collect(),
        });
        // Also expose each alternate JPEG as its own view, without claiming the RAW sidecar.
        for jpeg in shot.jpegs.iter().skip(1) {
            if let Some(entry) = find_named(entries, &jpeg.name) {
                items.push(FolderEntry {
                    is_rendering: true,
                    display_path: Some(entry.path.clone()),
                    members: vec![entry.path.clone()],
                    ..entry.clone()
                });
            }
        }
        for rendering in &shot.renderings {
            let source = find_named(entries, &rendering.name);
            let mut members = vec![folders::ui_path(&rendering.path)];
            // Match find_sidecar's preferred and alternate names within this listing.
            for name in [
                format!("{}.xmp", rendering.name),
                format!("{}.xmp", file_stem_name(&rendering.name)),
            ] {
                if let Some(sidecar) = entries
                    .iter()
                    .find(|e| !e.is_dir && folders::names_equal(&e.name, &name))
                {
                    members.push(sidecar.path.clone());
                    break;
                }
            }
            items.push(FolderEntry {
                name: rendering.name.clone(),
                path: folders::ui_path(&rendering.path),
                is_dir: false,
                is_jpeg: true,
                is_hidden: source.map(|entry| entry.is_hidden).unwrap_or(false),
                size: source.map(|entry| entry.size).unwrap_or(0),
                modified_ms: source.and_then(|entry| entry.modified_ms),
                created_ms: source.and_then(|entry| entry.created_ms),
                is_arw: false,
                is_photoshot: false,
                is_rendering: true,
                display_path: Some(folders::ui_path(&rendering.path)),
                members,
            });
        }
    }
    items.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    items
}

pub fn shot_count(items: &[FolderEntry]) -> usize {
    items.iter().filter(|item| item.is_photoshot).count()
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    crate::folder_cache::shot_for_path(path)
}

pub fn is_rendering_path(path: &Path) -> bool {
    shot_for_path(path)
        .map(|shot| shot.is_rendering(path))
        .unwrap_or(false)
}

pub fn display_image_path(path: &Path) -> PathBuf {
    if folders::is_jpeg_path(path) {
        return path.to_path_buf();
    }
    if let Some(shot) = shot_for_path(path) {
        if let Some(jpeg) = shot.jpegs.first() {
            return jpeg.path.clone();
        }
        if let Some(arw) = shot.arw {
            return arw.path;
        }
    }
    path.to_path_buf()
}

pub fn shot_members_for_ops(path: &Path) -> Vec<PathBuf> {
    let Some(shot) = shot_for_path(path) else {
        return vec![path.to_path_buf()];
    };
    if shot.is_rendering(path) {
        let mut members = vec![path.to_path_buf()];
        if let Some(sidecar) = folders::find_sidecar(path) {
            members.push(sidecar);
        }
        return members;
    }
    // A directly selected alternate card or sidecar is a separate file operation.
    if shot
        .sidecars
        .iter()
        .chain(shot.jpegs.iter().skip(1))
        .any(|member| member.path.file_name() == path.file_name())
    {
        return vec![path.to_path_buf()];
    }
    shot.members().map(|m| m.path.clone()).collect()
}

pub fn jpeg_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start..start + 2) != Some(&[0xFF, 0xD8]) {
        return None;
    }
    let mut index = start + 2;
    while index + 1 < bytes.len() {
        if bytes[index] != 0xFF {
            return None;
        }
        while index < bytes.len() && bytes[index] == 0xFF {
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        let marker = bytes[index];
        index += 1;
        if marker == 0xD9 {
            return Some(index);
        }
        if marker == 0xDA {
            while index + 1 < bytes.len() {
                if bytes[index] == 0xFF {
                    let next = bytes[index + 1];
                    if next == 0x00 {
                        index += 2;
                        continue;
                    }
                    if next == 0xD9 {
                        return Some(index + 2);
                    }
                    if (0xD0..=0xD7).contains(&next) {
                        index += 2;
                        continue;
                    }
                    break;
                }
                index += 1;
            }
            return None;
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if index + 2 > bytes.len() {
            return None;
        }
        let length = u16::from_be_bytes([bytes[index], bytes[index + 1]]) as usize;
        if length < 2 {
            return None;
        }
        index += length;
    }
    None
}

pub fn largest_embedded_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut best: Option<(usize, usize)> = None;
    let mut start = 0;
    while start + 1 < bytes.len() {
        if bytes[start] == 0xFF && bytes[start + 1] == 0xD8 {
            if let Some(end) = jpeg_end(bytes, start) {
                let size = end - start;
                if best.map(|(_, current)| size > current).unwrap_or(true) {
                    best = Some((start, size));
                }
                start = end;
                continue;
            }
        }
        start += 1;
    }
    best.map(|(offset, size)| bytes[offset..offset + size].to_vec())
}

pub fn render_arw_preview(path: &Path) -> Result<PathBuf, String> {
    let metadata = fs::metadata(path).map_err(|err| folders::io_error_message(err, path))?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let cache_dir = crate::state::runtime_dir().join("previews");
    let cache_path = cache_dir.join(format!(
        "{}.jpg",
        crate::thumbnails::cache_key_for(path, modified_ms, metadata.len())
    ));
    if cache_path.is_file() {
        return Ok(cache_path);
    }
    let bytes = crate::photo_io::bytes(path).map_err(|err| folders::io_error_message(err, path))?;
    let jpeg = largest_embedded_jpeg(&bytes).ok_or_else(|| "ARW cannot be rendered".to_string())?;
    image::load_from_memory(&jpeg).map_err(|err| format!("ARW cannot be rendered: {err}"))?;
    fs::create_dir_all(&cache_dir).map_err(|err| folders::io_error_message(err, &cache_dir))?;
    fs::write(&cache_path, jpeg).map_err(|err| folders::io_error_message(err, &cache_path))?;
    Ok(cache_path)
}

pub fn resolve_viewable_path(path: &Path) -> Result<PathBuf, String> {
    let display = display_image_path(path);
    if folders::is_jpeg_path(&display) {
        if !display.is_file() {
            return Err("File disappeared during open".into());
        }
        return Ok(display);
    }
    if is_arw_path(&display) {
        return render_arw_preview(&display);
    }
    Err("Not a viewable image".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-photoshot-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(dir: &Path, name: &str) {
        File::create(dir.join(name)).unwrap();
    }

    #[test]
    fn arw_and_plain_jpeg_form_one_shot() {
        let dir = temp_dir("arw-jpg");
        touch(&dir, "AAAA.arw");
        touch(&dir, "AAAA.jpg");
        touch(&dir, "AAAA.xmp");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(items.len(), 1);
        assert!(items[0].is_photoshot);
        assert_eq!(items[0].name, "AAAA");
        assert!(
            items[0]
                .display_path
                .as_deref()
                .unwrap()
                .ends_with("AAAA.jpg")
        );
        assert_eq!(shot_count(&items), 1);
    }

    #[test]
    fn arw_and_arw_jpeg_use_processed_preview() {
        let dir = temp_dir("arw-arwjpg");
        touch(&dir, "AAAA.ARW");
        touch(&dir, "AAAA.ARW.jpg");
        touch(&dir, "AAAA.xmp");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "AAAA");
        assert!(items[0].path.ends_with("AAAA.ARW"));
    }

    #[test]
    fn processed_jpeg_is_preferred_and_camera_jpeg_remains_viewable() {
        let dir = temp_dir("prefer-jpg");
        touch(&dir, "AAAA.arw");
        touch(&dir, "AAAA.jpg");
        touch(&dir, "AAAA.arw.jpg");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(shot_count(&items), 1);
        assert_eq!(items.iter().filter(|item| item.is_rendering).count(), 1);
        let shot = items.iter().find(|item| item.is_photoshot).unwrap();
        assert_eq!(shot.name, "AAAA");
        assert!(
            shot.display_path
                .as_ref()
                .unwrap()
                .ends_with("AAAA.arw.jpg")
        );
        assert_eq!(shot.members.len(), 3);
        assert!(
            items
                .iter()
                .any(|item| item.is_rendering && item.name == "AAAA.jpg")
        );
    }

    #[test]
    fn camera_card_does_not_claim_the_shot_sidecar_or_another_capture() {
        let dir = folders::canonical_directory(&temp_dir("exact-name")).unwrap();
        for name in ["A.ARW", "A-1.ARW", "A-1.ARW.jPeG", "A-1.JPG", "A-1.xmp"] {
            touch(&dir, name);
        }
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        let raw = dir.join("A-1.ARW");
        let camera = dir.join("A-1.JPG");
        let shot = items.iter().find(|item| item.name == "A-1").unwrap();
        assert_eq!(shot.members.len(), 4);
        assert!(
            shot.display_path
                .as_ref()
                .unwrap()
                .ends_with("A-1.ARW.jPeG")
        );
        assert_eq!(display_image_path(&raw), dir.join("A-1.ARW.jPeG"));
        assert_eq!(display_image_path(&camera), camera);
        assert_eq!(shot_members_for_ops(&raw).len(), 4);
        assert_eq!(shot_members_for_ops(&camera), vec![camera]);
    }

    #[test]
    fn extra_jpegs_are_separate_renderings() {
        let dir = folders::canonical_directory(&temp_dir("renderings")).unwrap();
        touch(&dir, "AAAA.arw");
        touch(&dir, "AAAA.jpg");
        touch(&dir, "AAAA-crop.jpg");
        touch(&dir, "AAAA_bw.jpg");
        touch(&dir, "AAAA-crop.xmp");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(shot_count(&items), 1);
        let renderings: Vec<_> = items
            .iter()
            .filter(|item| item.is_rendering)
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(renderings, vec!["AAAA-crop.jpg", "AAAA_bw.jpg"]);
        let crop = items
            .iter()
            .find(|item| item.name == "AAAA-crop.jpg")
            .unwrap();
        assert_eq!(
            crop.members,
            vec![
                folders::ui_path(&dir.join("AAAA-crop.jpg")),
                folders::ui_path(&dir.join("AAAA-crop.xmp")),
            ]
        );
    }

    #[test]
    fn jpeg_only_files_remain_photoshots() {
        let dir = temp_dir("jpeg-only");
        touch(&dir, "one.jpg");
        touch(&dir, "two.jpeg");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(shot_count(&items), 2);
        assert!(items.iter().all(|item| item.is_photoshot));
    }

    #[test]
    fn capture_stem_strips_arw_jpeg_suffix() {
        assert_eq!(capture_stem("DSC01260.ARW.jpg"), "DSC01260");
        assert_eq!(capture_stem("DSC01260.ARW"), "DSC01260");
        assert_eq!(capture_stem("photo.jpg"), "photo");
    }

    #[test]
    fn embedded_jpeg_parser_finds_complete_images() {
        let mut bytes = vec![0, 1, 2];
        bytes.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xD9]);
        bytes.extend_from_slice(&[9, 9]);
        bytes.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xD9]);
        let found = largest_embedded_jpeg(&bytes).unwrap();
        assert_eq!(
            found,
            vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xD9]
        );
    }

    #[test]
    fn sample_arw_renders_embedded_preview() {
        let path = PathBuf::from("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW");
        if !path.is_file() {
            return;
        }
        let preview = render_arw_preview(&path).expect("sample ARW should render");
        assert!(preview.is_file());
        let (width, height) = image::image_dimensions(&preview).unwrap();
        assert!(width > 0 && height > 0);
    }
}
