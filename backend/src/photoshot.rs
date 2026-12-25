use std::{
    collections::{HashMap, HashSet},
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
    pub stem: String,
    pub path: PathBuf,
    pub name: String,
    pub arw: Option<ShotMember>,
    pub preview_jpeg: Option<ShotMember>,
    pub sidecars: Vec<ShotMember>,
    pub renderings: Vec<ShotMember>,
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

fn names_match(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

fn jpeg_preview_rank(name: &str, stem: &str) -> Option<u8> {
    let candidates = [
        format!("{stem}.jpg"),
        format!("{stem}.jpeg"),
        format!("{stem}.arw.jpg"),
        format!("{stem}.arw.jpeg"),
    ];
    candidates
        .iter()
        .position(|candidate| names_match(name, candidate))
        .map(|index| index as u8)
}

fn belongs_to_stem(jpeg_name: &str, stem: &str) -> bool {
    if jpeg_preview_rank(jpeg_name, stem).is_some() {
        return true;
    }
    if names_match(&capture_stem(jpeg_name), stem) {
        return true;
    }
    let lower = jpeg_name.to_ascii_lowercase();
    let prefix_dash = format!("{}-", stem.to_ascii_lowercase());
    let prefix_under = format!("{}_", stem.to_ascii_lowercase());
    lower.starts_with(&prefix_dash) || lower.starts_with(&prefix_under)
}

fn sidecar_candidates(stem: &str, preview: Option<&str>, arw_name: Option<&str>) -> Vec<String> {
    let mut names = vec![
        format!("{stem}.xmp"),
        format!("{stem}.jpg.xmp"),
        format!("{stem}.jpeg.xmp"),
        format!("{stem}.arw.xmp"),
    ];
    if let Some(preview) = preview {
        names.push(format!("{preview}.xmp"));
        let preview_stem = file_stem_name(preview);
        names.push(format!("{preview_stem}.xmp"));
    }
    if let Some(arw_name) = arw_name {
        names.push(format!("{arw_name}.xmp"));
    }
    names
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
        .find(|entry| !entry.is_dir && names_match(&entry.name, wanted))
}

pub(crate) fn group_folder(parent: &Path, entries: &[FolderEntry]) -> Vec<Photoshot> {
    let files: Vec<&FolderEntry> = entries.iter().filter(|entry| !entry.is_dir).collect();
    let mut shots_by_stem: HashMap<String, Photoshot> = HashMap::new();
    let mut used_jpegs: HashSet<String> = HashSet::new();

    for entry in &files {
        if !is_arw_name(&entry.name) {
            continue;
        }
        let stem = capture_stem(&entry.name);
        let key = stem_key(&stem);
        shots_by_stem.insert(
            key,
            Photoshot {
                stem: stem.clone(),
                path: parent.join(&entry.name),
                name: entry.name.clone(),
                arw: Some(member_from_entry(parent, entry)),
                preview_jpeg: None,
                sidecars: Vec::new(),
                renderings: Vec::new(),
            },
        );
    }

    for shot in shots_by_stem.values_mut() {
        let mut best: Option<(u8, &FolderEntry)> = None;
        for entry in &files {
            if !folders::is_jpeg_name(&entry.name) {
                continue;
            }
            let Some(rank) = jpeg_preview_rank(&entry.name, &shot.stem) else {
                continue;
            };
            if best.map(|(current, _)| rank < current).unwrap_or(true) {
                best = Some((rank, entry));
            }
        }
        if let Some((_, entry)) = best {
            shot.preview_jpeg = Some(member_from_entry(parent, entry));
            used_jpegs.insert(stem_key(&entry.name));
        }
    }

    for entry in &files {
        if !folders::is_jpeg_name(&entry.name) {
            continue;
        }
        if used_jpegs.contains(&stem_key(&entry.name)) {
            continue;
        }
        let stem = capture_stem(&entry.name);
        let key = stem_key(&stem);
        if shots_by_stem.contains_key(&key) {
            continue;
        }
        let owner = shots_by_stem.values().find(|shot| belongs_to_stem(&entry.name, &shot.stem));
        if owner.is_some() {
            continue;
        }
        shots_by_stem.insert(
            key,
            Photoshot {
                stem,
                path: parent.join(&entry.name),
                name: entry.name.clone(),
                arw: None,
                preview_jpeg: Some(member_from_entry(parent, entry)),
                sidecars: Vec::new(),
                renderings: Vec::new(),
            },
        );
        used_jpegs.insert(stem_key(&entry.name));
    }

    for entry in &files {
        if !folders::is_jpeg_name(&entry.name) {
            continue;
        }
        if used_jpegs.contains(&stem_key(&entry.name)) {
            continue;
        }
        let Some(owner_key) = shots_by_stem
            .iter()
            .find(|(_, shot)| belongs_to_stem(&entry.name, &shot.stem))
            .map(|(key, _)| key.clone())
        else {
            let stem = capture_stem(&entry.name);
            shots_by_stem.insert(
                stem_key(&stem),
                Photoshot {
                    stem,
                    path: parent.join(&entry.name),
                    name: entry.name.clone(),
                    arw: None,
                    preview_jpeg: Some(member_from_entry(parent, entry)),
                    sidecars: Vec::new(),
                    renderings: Vec::new(),
                },
            );
            used_jpegs.insert(stem_key(&entry.name));
            continue;
        };
        if let Some(shot) = shots_by_stem.get_mut(&owner_key) {
            shot.renderings.push(member_from_entry(parent, entry));
            used_jpegs.insert(stem_key(&entry.name));
        }
    }

    for shot in shots_by_stem.values_mut() {
        let preview_name = shot.preview_jpeg.as_ref().map(|member| member.name.as_str());
        let arw_name = shot.arw.as_ref().map(|member| member.name.as_str());
        let mut seen = HashSet::new();
        for candidate in sidecar_candidates(&shot.stem, preview_name, arw_name) {
            if let Some(entry) = find_named(entries, &candidate) {
                if seen.insert(stem_key(&entry.name)) {
                    shot.sidecars.push(member_from_entry(parent, entry));
                }
            }
        }
        if shot.arw.is_none() {
            if let Some(preview) = shot.preview_jpeg.as_ref() {
                if let Some(sidecar) = folders::find_sidecar(&preview.path) {
                    let name = sidecar
                        .file_name()
                        .map(|value| value.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if seen.insert(stem_key(&name)) {
                        shot.sidecars.push(ShotMember {
                            path: sidecar,
                            name,
                        });
                    }
                }
            }
        }
        shot.renderings
            .sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    }

    let mut shots: Vec<Photoshot> = shots_by_stem.into_values().collect();
    shots.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    shots
}

fn entry_lookup<'a>(entries: &'a [FolderEntry], name: &str) -> Option<&'a FolderEntry> {
    find_named(entries, name)
}

fn shot_size(shot: &Photoshot, entries: &[FolderEntry]) -> u64 {
    let mut size = 0;
    if let Some(arw) = shot.arw.as_ref() {
        size += entry_lookup(entries, &arw.name).map(|entry| entry.size).unwrap_or(0);
    }
    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        size += entry_lookup(entries, &jpeg.name).map(|entry| entry.size).unwrap_or(0);
    }
    for sidecar in &shot.sidecars {
        size += entry_lookup(entries, &sidecar.name)
            .map(|entry| entry.size)
            .unwrap_or_else(|| fs::metadata(&sidecar.path).map(|meta| meta.len()).unwrap_or(0));
    }
    size
}

fn shot_times(shot: &Photoshot, entries: &[FolderEntry]) -> (Option<i64>, Option<i64>) {
    let primary_name = shot
        .arw
        .as_ref()
        .map(|member| member.name.as_str())
        .or_else(|| shot.preview_jpeg.as_ref().map(|member| member.name.as_str()))
        .unwrap_or(&shot.name);
    entry_lookup(entries, primary_name)
        .map(|entry| (entry.created_ms, entry.modified_ms))
        .unwrap_or((None, None))
}

#[cfg(test)]
fn folder_view_items(parent: &Path, entries: &[FolderEntry]) -> Vec<FolderEntry> {
    project(&group_folder(parent, entries), entries)
}

pub fn project(shots: &[Photoshot], entries: &[FolderEntry]) -> Vec<FolderEntry> {
    let mut items = Vec::new();
    for shot in shots {
        let (created_ms, modified_ms) = shot_times(shot, entries);
        let display_path = shot
            .preview_jpeg
            .as_ref()
            .map(|member| folders::ui_path(&member.path));
        let hidden = shot
            .arw
            .as_ref()
            .and_then(|member| entry_lookup(entries, &member.name))
            .or_else(|| {
                shot.preview_jpeg
                    .as_ref()
                    .and_then(|member| entry_lookup(entries, &member.name))
            })
            .map(|entry| entry.is_hidden)
            .unwrap_or(false);
        items.push(FolderEntry {
            name: shot.name.clone(),
            path: folders::ui_path(&shot.path),
            is_dir: false,
            is_jpeg: true,
            is_hidden: hidden,
            size: shot_size(shot, entries),
            modified_ms,
            created_ms,
            is_arw: shot.arw.is_some(),
            is_photoshot: true,
            is_rendering: false,
            display_path,
            members: shot_member_paths(shot),
        });
        for rendering in &shot.renderings {
            let source = entry_lookup(entries, &rendering.name);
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

fn shot_member_paths(shot: &Photoshot) -> Vec<String> {
    let mut members = Vec::new();
    if let Some(arw) = shot.arw.as_ref() {
        members.push(folders::ui_path(&arw.path));
    }
    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        members.push(folders::ui_path(&jpeg.path));
    }
    for sidecar in &shot.sidecars {
        members.push(folders::ui_path(&sidecar.path));
    }
    members
}

pub fn shot_count(items: &[FolderEntry]) -> usize {
    items.iter().filter(|item| item.is_photoshot).count()
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    crate::folder_cache::shot_for_path(path)
}

pub fn is_rendering_path(path: &Path) -> bool {
    shot_for_path(path)
        .map(|shot| shot.renderings.iter().any(|member| member.path == path))
        .unwrap_or(false)
}

pub fn display_image_path(path: &Path) -> PathBuf {
    if folders::is_jpeg_path(path) {
        return path.to_path_buf();
    }
    if let Some(shot) = shot_for_path(path) {
        if shot.renderings.iter().any(|member| member.path == path) {
            return path.to_path_buf();
        }
        if let Some(jpeg) = shot.preview_jpeg {
            return jpeg.path;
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
    if shot.renderings.iter().any(|member| member.path == path) {
        let mut members = vec![path.to_path_buf()];
        if let Some(sidecar) = folders::find_sidecar(path) {
            members.push(sidecar);
        }
        return members;
    }
    if shot.sidecars.iter().any(|member| member.path == path)
        && shot.arw.as_ref().map(|member| member.path.as_path()) != Some(path)
        && shot.preview_jpeg.as_ref().map(|member| member.path.as_path()) != Some(path)
    {
        // Inspecting a sidecar in the tree still operates on that sidecar alone
        // unless the shot itself is selected.
        if path != shot.path {
            return vec![path.to_path_buf()];
        }
    }
    let mut members = Vec::new();
    if let Some(arw) = shot.arw {
        members.push(arw.path);
    }
    if let Some(jpeg) = shot.preview_jpeg {
        members.push(jpeg.path);
    }
    for sidecar in shot.sidecars {
        members.push(sidecar.path);
    }
    if members.is_empty() {
        members.push(path.to_path_buf());
    }
    members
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
    let bytes = fs::read(path).map_err(|err| folders::io_error_message(err, path))?;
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
        assert_eq!(items[0].name, "AAAA.arw");
        assert!(items[0].display_path.as_deref().unwrap().ends_with("AAAA.jpg"));
        assert_eq!(shot_count(&items), 1);
    }

    #[test]
    fn arw_and_arw_jpeg_use_camera_jpeg_preview() {
        let dir = temp_dir("arw-arwjpg");
        touch(&dir, "AAAA.ARW");
        touch(&dir, "AAAA.ARW.jpg");
        touch(&dir, "AAAA.xmp");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "AAAA.ARW");
        assert!(items[0].path.ends_with("AAAA.ARW"));
    }

    #[test]
    fn plain_jpeg_is_preferred_over_arw_jpeg() {
        let dir = temp_dir("prefer-jpg");
        touch(&dir, "AAAA.arw");
        touch(&dir, "AAAA.jpg");
        touch(&dir, "AAAA.arw.jpg");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(shot_count(&items), 1);
        assert_eq!(items.iter().filter(|item| item.is_rendering).count(), 1);
        let shot = items.iter().find(|item| item.is_photoshot).unwrap();
        assert_eq!(shot.name, "AAAA.arw");
        assert!(items.iter().any(|item| item.is_rendering && item.name == "AAAA.arw.jpg"));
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
        assert_eq!(found, vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xD9]);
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
