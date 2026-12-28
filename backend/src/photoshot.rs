use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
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
    // Dotted outputs belong in the tree and follow a group rename. They are
    // independent of the capture's preview, metadata and file operations.
    artifacts: Vec<ShotMember>,
}

impl Photoshot {
    pub fn members(&self) -> impl Iterator<Item = &ShotMember> {
        self.arw.iter().chain(&self.jpegs).chain(&self.sidecars)
    }

    pub fn group_files(&self) -> impl Iterator<Item = &ShotMember> {
        self.members().chain(&self.artifacts)
    }

    pub fn stem(&self) -> &OsStr {
        capture(&self.path)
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
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("arw"))
}

fn file_stem_name(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name)
}

fn jpeg_preview_rank(name: &str) -> (bool, bool) {
    // Processed RAW before camera JPEG, then .jpg before .jpeg.
    (
        !is_arw_name(file_stem_name(name)),
        name.to_ascii_lowercase().ends_with(".jpeg"),
    )
}

fn member(entry: &FolderEntry) -> ShotMember {
    ShotMember {
        path: entry.native.clone(),
        name: entry.name.clone(),
    }
}

// Only fall back to case-insensitive matches when there is one possible owner.
#[derive(Default)]
pub(crate) struct Names {
    exact: HashMap<OsString, usize>,
    folded: HashMap<OsString, Option<usize>>,
    xmp_by_stem: HashMap<OsString, Option<usize>>,
}
impl Names {
    // Try the longest dot-delimited prefix first, preserving native filenames.
    fn dotted_owner(&self, name: &OsStr) -> Option<usize> {
        let mut path = Path::new(name);
        while path.extension().is_some() {
            let stem = path.file_stem()?;
            if let Some(owner) = self.get(stem, true) {
                return Some(owner);
            }
            path = Path::new(stem);
        }
        None
    }

    fn jpeg_xmp(&self, base: &OsStr) -> Option<usize> {
        // Only fold the XMP extension on case-sensitive filesystems. An
        // exact .xmp wins, otherwise a mixed-case match must be unique.
        self.get(&xmp_name(base), false)
            .or_else(|| self.xmp_by_stem.get(base).copied().flatten())
            .or_else(|| cfg!(windows).then(|| self.get(&xmp_name(base), true)).flatten())
    }

    pub fn jpeg_sidecar(&self, path: &Path) -> Option<usize> {
        self.jpeg_xmp(path.file_name()?)
            .or_else(|| self.jpeg_xmp(path.file_stem()?))
    }

    // Read-only dependencies. Inheriting metadata must never make the shot's
    // sidecar part of a copy, rename or delete of an individual JPEG.
    pub fn jpeg_metadata_sidecars(&self, path: &Path, shot: Option<&Photoshot>) -> [Option<usize>; 2] {
        let (direct, root) = if let Some(shot) = shot.filter(|s| s.is_companion(path)) {
            let direct = path.file_name().and_then(|name| self.jpeg_xmp(name));
            let root = shot.sidecars.first().and_then(|m| self.get(m.path.file_name()?, false));
            (direct, root)
        } else {
            // A processed JPEG may outlive its RAW. Only strip the .ARW suffix,
            // so that a named edit like DSC01527.small.jpg stays independent.
            (self.jpeg_sidecar(path), self.jpeg_xmp(capture(path)))
        };
        [direct, root.filter(|i| Some(*i) != direct)]
    }

    fn insert(&mut self, name: &OsStr, i: usize) {
        self.exact.insert(name.to_owned(), i);
        self.folded
            .entry(name.to_ascii_lowercase())
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    pub(crate) fn get(&self, name: &OsStr, fold: bool) -> Option<usize> {
        self.exact.get(name).copied().or_else(|| {
            if fold {
                self.folded
                    .get(&name.to_ascii_lowercase())
                    .copied()
                    .flatten()
            } else {
                None
            }
        })
    }
}

pub(crate) fn capture(path: &Path) -> &OsStr {
    let stem = path.file_stem().unwrap();
    if folders::is_jpeg_path(path)
        && Path::new(stem)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("arw"))
    {
        Path::new(stem).file_stem().unwrap()
    } else {
        stem
    }
}

pub fn xmp_name(base: &OsStr) -> OsString {
    let mut name = base.to_owned();
    name.push(".xmp");
    name
}

pub fn project(entries: &[FolderEntry]) -> (Vec<Photoshot>, Vec<FolderEntry>, Names) {
    let mut names = Names::default();
    let mut stems = Names::default();
    let mut shots: Vec<Photoshot> = vec![];
    for (i, entry) in entries.iter().enumerate() {
        names.insert(entry.native.file_name().unwrap(), i);
        if entry.native.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("xmp")) {
            names.xmp_by_stem.entry(entry.native.file_stem().unwrap().to_owned())
                .and_modify(|index| *index = None)
                .or_insert(Some(i));
        }
    }
    let file = |path: &Path| &entries[names.exact[path.file_name().unwrap()]];
    let sidecar = |base: &OsStr, fold| {
        names
            .get(&xmp_name(base), fold)
            .map(|i| &entries[i])
            .filter(|e| !e.is_dir)
    };
    let jpeg_xmp = |path: &Path| {
        names
            .jpeg_sidecar(path)
            .map(|i| &entries[i])
            .filter(|e| !e.is_dir)
    };

    // Process originals before their edits even when "a.edit.jpg" sorts before "a.jpg".
    let mut jpegs: Vec<_> = entries.iter().filter(|e| e.is_jpeg).collect();
    jpegs.sort_by_cached_key(|e| {
        let depth = memchr::memchr_iter(b'.', capture(&e.native).as_encoded_bytes()).count();
        // Keep the processed JPEG as the group anchor if the RAW was removed.
        (depth, !is_arw_name(file_stem_name(&e.name)))
    });
    for entry in entries.iter().filter(|e| e.is_arw).chain(jpegs) {
        let stem = capture(&entry.native);
        if entry.is_jpeg {
            if let Some(i) = stems
                .get(stem, cfg!(windows))
                .or_else(|| stems.get(stem, true).filter(|&i| shots[i].arw.is_some()))
            {
                let shot = &mut shots[i];
                if shot.arw.is_some() {
                    shot.jpegs.push(member(entry));
                } else {
                    shot.renderings.push(member(entry));
                }
                continue;
            }
            if let Some(owner) = stems.dotted_owner(stem) {
                shots[owner].renderings.push(member(entry));
                shots[owner].artifacts.push(member(entry));
                continue;
            }
            if let Some(owner) = stem.to_str().and_then(|s| {
                s.rmatch_indices(['-', '_'])
                    .find_map(|(i, _)| stems.get(OsStr::new(&s[..i]), true))
            }) {
                shots[owner].renderings.push(member(entry));
                continue;
            }
        }
        stems.insert(stem, shots.len());
        shots.push(Photoshot {
            name: if entry.is_arw {
                stem.to_string_lossy().into_owned()
            } else {
                entry.name.clone()
            },
            path: entry.native.clone(),
            arw: entry.is_arw.then(|| member(entry)),
            jpegs: if entry.is_jpeg {
                vec![member(entry)]
            } else {
                vec![]
            },
            sidecars: vec![],
            renderings: vec![],
            artifacts: vec![],
        });
    }
    for shot in &mut shots {
        if let Some(raw) = &shot.arw {
            shot.jpegs.sort_by_key(|jpeg| jpeg_preview_rank(&jpeg.name));
            for base in [raw.path.file_stem().unwrap(), raw.path.file_name().unwrap()] {
                if let Some(xmp) = sidecar(base, true) {
                    let owner = xmp.native.file_stem().unwrap();
                    if base == owner
                        || stems.folded[&capture(&raw.path).to_ascii_lowercase()].is_some()
                    {
                        shot.sidecars.push(member(xmp));
                    }
                }
            }
        } else if let Some(xmp) = jpeg_xmp(&shot.path) {
            shot.sidecars.push(member(xmp));
        }
    }
    let sidecars: HashSet<_> = shots
        .iter()
        .flat_map(|shot| &shot.sidecars)
        .map(|m| names.exact[m.path.file_name().unwrap()])
        .collect();
    let mut cards = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        if entry.is_dir || entry.is_arw || entry.is_jpeg || sidecars.contains(&i) {
            continue;
        }
        // A same-stem image is its own card, never a RAW preview or rename artifact.
        if folders::viewer_mime(&entry.native).is_some() {
            cards.push(entry.clone());
            continue;
        }
        if let Some(owner) = stems.dotted_owner(entry.native.file_name().unwrap()) {
            // A rejected or ambiguous sidecar must not re-enter a group
            // rename as a generic dotted output.
            if entry.native.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("xmp")) {
                let base = entry.native.file_stem().unwrap();
                if names.jpeg_xmp(base) != Some(i)
                    || (!cfg!(windows) && !base.as_encoded_bytes().starts_with(shots[owner].stem().as_encoded_bytes()))
                {
                    continue;
                }
            }
            shots[owner].artifacts.push(member(entry));
        }
    }
    shots.sort_by_cached_key(|s| s.name.to_lowercase());
    for shot in &shots {
        let primary = file(&shot.path);
        let metadata_sidecars = |jpeg: &ShotMember| -> Vec<String> {
            names.jpeg_metadata_sidecars(&jpeg.path, Some(shot))
                .into_iter().flatten()
                .filter(|&i| !entries[i].is_dir)
                .map(|i| entries[i].path.clone())
                .collect()
        };
        // RAW GPS lookup can fall back to any companion, not just the preview.
        let mut dependencies = Vec::new();
        for path in shot.jpegs.iter().flat_map(metadata_sidecars) {
            if !dependencies.contains(&path) {
                dependencies.push(path);
            }
        }
        cards.push(FolderEntry {
            name: shot.name.clone(),
            is_jpeg: true,
            is_photoshot: true,
            size: shot.members().map(|m| file(&m.path).size).sum(),
            display_path: shot.jpegs.first().map(|m| file(&m.path).path.clone()),
            metadata_sidecars: dependencies,
            members: shot.members().map(|m| file(&m.path).path.clone()).collect(),
            artifacts: shot
                .artifacts
                .iter()
                .map(|m| file(&m.path).path.clone())
                .collect(),
            ..primary.clone()
        });
        for (jpeg, rendering) in shot
            .jpegs
            .iter()
            .skip(1)
            .map(|m| (m, false))
            .chain(shot.renderings.iter().map(|m| (m, true)))
        {
            let entry = file(&jpeg.path);
            let mut members = vec![entry.path.clone()];
            if rendering {
                if let Some(xmp) = jpeg_xmp(&jpeg.path) {
                    members.push(xmp.path.clone());
                }
            }
            cards.push(FolderEntry {
                is_rendering: true,
                display_path: Some(entry.path.clone()),
                metadata_sidecars: metadata_sidecars(jpeg),
                members,
                ..entry.clone()
            });
        }
    }
    cards.sort_by_cached_key(|e| e.name.to_lowercase());
    (shots, cards, names)
}

#[cfg(test)]
fn folder_view_items(_: &Path, entries: &[FolderEntry]) -> Vec<FolderEntry> {
    project(entries).1
}

pub fn shot_count(items: &[FolderEntry]) -> usize {
    items.iter().filter(|item| item.is_photoshot || !item.is_jpeg).count()
}

pub fn shot_for_path(path: &Path) -> Option<Photoshot> {
    crate::folder_cache::shot_for_path(path)
}

pub fn display_image_path(path: &Path) -> PathBuf {
    if folders::is_image_path(path) {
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

#[cfg(test)]
fn shot_members_for_ops(path: &Path) -> Vec<PathBuf> {
    let dir = crate::folder_cache::snapshot(path.parent().unwrap(), true).unwrap();
    operation_members(path, &dir)
}

pub fn operation_members(path: &Path, dir: &crate::folder_cache::Directory) -> Vec<PathBuf> {
    let Some(name) = path.file_name() else { return vec![path.to_owned()] };
    // The shared-sidecar check compares members with the canonical listing.
    // Resolve only the parent, preserving a selected symlink's own name.
    let member = dir.canonical.join(name);
    let Some(shot) = dir.shot_for_member(&member) else {
        return vec![path.to_path_buf()];
    };
    if shot.is_rendering(path) {
        let mut members = vec![member];
        if let Some(i) = dir.names.jpeg_sidecar(path).filter(|&i| !dir.entries[i].is_dir) {
            members.push(dir.entries[i].native.clone());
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
        return vec![member];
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
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(path) {
        let item = crate::onedrive::info(path)?;
        return cached_arw_preview(path, item.modified_ms.unwrap_or_default(), item.size);
    }
    let metadata = fs::metadata(path).map_err(|err| folders::io_error_message(err, path))?;
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos() as i64)
        .unwrap_or(0);
    cached_arw_preview(path, modified_ns, metadata.len())
}

fn cached_arw_preview(path: &Path, modified_ns: i64, size: u64) -> Result<PathBuf, String> {
    let cache_dir = crate::state::runtime_dir().join("previews");
    let cache_path = cache_dir.join(format!(
        "{}.jpg",
        crate::thumbnails::cache_key_for(path, modified_ns, size)
    ));
    // Bounded lock stripes coalesce readers of the same native identity and revision.
    static LOCKS: [std::sync::Mutex<()>; 64] = [const { std::sync::Mutex::new(()) }; 64];
    let key = cache_path.file_name().unwrap().as_encoded_bytes();
    let _guard = LOCKS[(key[0] as usize ^ (key[1] as usize * 17)) % LOCKS.len()]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if cache_path.is_file() {
        return Ok(cache_path);
    }
    let bytes = crate::photo_io::bytes(path).map_err(|err| folders::io_error_message(err, path))?;
    let jpeg = largest_embedded_jpeg(&bytes).ok_or_else(|| "ARW cannot be rendered".to_string())?;
    image::load_from_memory(&jpeg).map_err(|err| format!("ARW cannot be rendered: {err}"))?;
    fs::create_dir_all(&cache_dir).map_err(|err| folders::io_error_message(err, &cache_dir))?;
    crate::photo_io::publish(&cache_path, &jpeg)
        .map_err(|err| folders::io_error_message(err, &cache_path))?;
    Ok(cache_path)
}

pub fn resolve_viewable_path(path: &Path) -> Result<PathBuf, String> {
    let display = display_image_path(path);
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(&display) && folders::is_image_path(&display) {
        return crate::onedrive::viewer_file(&display);
    }
    if folders::is_image_path(&display) {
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

    fn touch(dir: &Path, name: &str) {
        File::create(dir.join(name)).unwrap();
    }

    #[test]
    fn viewer_images_are_independent_of_same_stem_shots() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in ["a.ARW", "a.jpg", "a.xmp", "a.PnG", "a.edit.WeBP", "other.txt"] {
            touch(dir, name);
        }
        fs::create_dir(dir.join("album.gif")).unwrap();
        let listing = folders::folder_result(dir, false).unwrap();
        assert_eq!(listing.shot_count, 3);
        assert_eq!(listing.jpeg_count, 1);
        let cards = &listing.shots;
        assert_eq!(cards.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
                   ["a", "a.edit.WeBP", "a.PnG"]);
        assert_eq!(cards[0].members.len(), 3);
        assert!(cards[0].artifacts.is_empty());
        assert!(cards[0].display_path.as_ref().unwrap().ends_with("a.jpg"));
        for card in &cards[1..] {
            assert!(!card.is_jpeg && !card.is_photoshot && card.members.is_empty());
            assert_eq!(display_image_path(&card.native), card.native);
            assert_eq!(shot_members_for_ops(&card.native), [card.native.clone()]);
            assert!(crate::gps_write::preview_positions(&[card.path.clone()]).is_err());
            assert!(!crate::metadata::read_metadata(&card.native).unwrap().is_jpeg);
        }
    }

    #[test]
    fn raw_and_its_only_jpeg_form_one_shot_with_a_preview() {
        for (raw, jpeg) in [("a.arw", "a.jpg"), ("a.ARW", "a.ARW.jpg")] {
            let folder = tempfile::tempdir().unwrap();
            let dir = folder.path();
            for name in [raw, jpeg, "a.xmp"] {
                touch(dir, name);
            }
            let entries = folders::list_directory(dir, false).unwrap();
            let items = folder_view_items(dir, &entries);
            assert_eq!(items.len(), 1);
            assert_eq!(shot_count(&items), 1);
            assert!(items[0].is_photoshot);
            assert_eq!(items[0].name, "a");
            assert!(items[0].path.ends_with(raw));
            assert!(items[0].display_path.as_deref().unwrap().ends_with(jpeg));
        }
    }

    #[test]
    fn processed_jpeg_is_preferred_and_camera_jpeg_remains_viewable() {
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
    fn dotted_outputs_group_without_becoming_raw_previews_or_companions() {
        let (_dir_root, dir) = crate::test_dir();
        let stem = "2025-01-25 18-08-08";
        let name = |suffix: &str| format!("{stem}.{suffix}");
        let path = |suffix: &str| folders::ui_path(&dir.join(name(suffix)));
        for suffix in ["ARW", "xmp", "md", "xxxx.JPG", "edit.small.jpg"] {
            touch(&dir, &name(suffix));
        }
        fs::create_dir(dir.join(name("exports"))).unwrap();
        touch(&dir, "2025-01-25 18-08-080.md");

        for preview in [None, Some("jpg"), Some("ARW.jpg")] {
            if let Some(suffix) = preview {
                touch(&dir, &name(suffix));
            }
            let entries = folders::list_directory(&dir, false).unwrap();
            let cards = folder_view_items(&dir, &entries);
            assert_eq!(shot_count(&cards), 1);
            let shot = cards.iter().find(|c| c.is_photoshot).unwrap();
            assert_eq!(shot.display_path, preview.map(path));
            assert_eq!(shot.artifacts.len(), 3);
            for suffix in ["md", "xxxx.JPG", "edit.small.jpg"] {
                assert!(shot.artifacts.contains(&path(suffix)));
                assert!(!shot.members.contains(&path(suffix)));
            }
            for suffix in ["xxxx.JPG", "edit.small.jpg"] {
                let edit = cards.iter().find(|c| c.path == path(suffix)).unwrap();
                assert!(edit.is_rendering);
                assert_eq!(edit.display_path.as_ref(), Some(&edit.path));
            }
        }
        assert_eq!(shot_members_for_ops(&dir.join(name("ARW"))).len(), 4);
        let edit = dir.join(name("xxxx.JPG"));
        assert_eq!(shot_members_for_ops(&edit), vec![edit]);
    }

    #[test]
    fn longest_capture_wins_and_jpeg_only_groups_ignore_listing_order() {
        let (_dir_root, dir) = crate::test_dir();
        for name in [
            "A.ARW", "A.v2.ARW", "A.v2.jpg", "A.v2.edit.jpg", "A.v2.md",
            "B.edit.jpeg", "B.jpg", "B.md", "C.edit.jpg",
        ] {
            touch(&dir, name);
        }
        let entries = folders::list_directory(&dir, false).unwrap();
        let (shots, cards, _) = project(&entries);
        assert_eq!(shot_count(&cards), 4);
        let group = |name| {
            shots.iter().find(|s| s.name == name).unwrap().group_files()
                .map(|m| m.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(group("A"), ["A.ARW"]);
        assert_eq!(group("A.v2"), ["A.v2.ARW", "A.v2.jpg", "A.v2.edit.jpg", "A.v2.md"]);
        assert_eq!(group("B.jpg"), ["B.jpg", "B.edit.jpeg", "B.md"]);
        assert_eq!(group("C.edit.jpg"), ["C.edit.jpg"]);
    }

    #[test]
    fn extra_jpegs_are_separate_renderings() {
        let (_dir_root, dir) = crate::test_dir();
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
    fn mixed_case_xmp_extensions_preserve_native_paths_and_metadata() {
        for name in ["a.xmp", "a.XMP", "a.XmP", "a.JPG.XmP"] {
            let folder = tempfile::tempdir().unwrap();
            let dir = folders::canonical_directory(folder.path()).unwrap();
            let photo = dir.join("a.JPG");
            fs::write(&photo, include_bytes!("../../scripts/fixtures/alpha.jpg")).unwrap();
            fs::write(dir.join(name), include_bytes!("../../scripts/fixtures/alpha.xmp")).unwrap();
            assert_eq!(shot_members_for_ops(&photo), [photo.clone(), dir.join(name)]);
            let data = crate::metadata::read_metadata(&photo).unwrap();
            assert_eq!(data.rating.as_deref(), Some("4"));
            let point = crate::metadata::photo_geo_point(&photo, false).unwrap().unwrap();
            assert_eq!((point.latitude, point.longitude), (30., 40.));
        }
    }

    #[test]
    fn jpeg_sidecars_prefer_the_full_name_and_preserve_native_case() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folders::canonical_directory(folder.path()).unwrap();
        let photo = dir.join("photo.jpg");
        let direct = if cfg!(windows) { "PHOTO.JPG.XMP" } else { "photo.jpg.xmp" };
        for name in ["photo.jpg", "photo.xmp", direct] {
            touch(&dir, name);
        }
        let entries = folders::list_directory(&dir, true).unwrap();
        let (_, _, names) = project(&entries);
        assert_eq!(entries[names.jpeg_sidecar(&photo).unwrap()].name, direct);
    }

    #[cfg(not(windows))]
    #[test]
    fn jpeg_sidecars_require_an_exact_stem() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        touch(dir, "photo.jpg");
        touch(dir, "PHOTO.XMP");
        let (_, _, names) = project(&folders::list_directory(dir, true).unwrap());
        assert_eq!(names.jpeg_sidecar(&dir.join("photo.jpg")), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ambiguous_sidecars_are_excluded_from_group_operations() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in ["a.jpg", "a.XMP", "a.Xmp", "A.XMP"] {
            touch(dir, name);
        }
        let members = || {
            let (shots, _, _) = project(&folders::list_directory(dir, true).unwrap());
            shots[0].group_files().map(|m| m.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(members(), ["a.jpg"]);
        touch(dir, "a.xmp");
        assert_eq!(members(), ["a.jpg", "a.xmp"]);
    }

    #[test]
    fn jpeg_only_files_remain_photoshots() {
        let (_dir_root, dir) = crate::test_dir();
        touch(&dir, "one.jpg");
        touch(&dir, "two.jpeg");
        let entries = folders::list_directory(&dir, false).unwrap();
        let items = folder_view_items(&dir, &entries);
        assert_eq!(shot_count(&items), 2);
        assert!(items.iter().all(|item| item.is_photoshot));
    }

    #[test]
    fn capture_stem_strips_arw_jpeg_suffix() {
        assert_eq!(capture(Path::new("DSC01260.ARW.jpg")), "DSC01260");
        assert_eq!(capture(Path::new("DSC01260.ARW")), "DSC01260");
        assert_eq!(capture(Path::new("photo.jpg")), "photo");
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
    fn concurrent_raw_consumers_see_a_complete_preview() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("embedded.ARW");
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(16, 12)
            .write_to(&mut bytes, image::ImageFormat::Jpeg)
            .unwrap();
        fs::write(&raw, [b"II*\0".as_slice(), bytes.get_ref().as_slice()].concat()).unwrap();
        std::thread::scope(|s| {
            let thumb = s.spawn(|| crate::thumbnails::load_thumbnail(&raw).unwrap());
            let chart = s.spawn(|| crate::histogram::image_histogram(&raw).unwrap());
            let path = render_arw_preview(&raw).unwrap();
            assert_eq!(fs::read(path).unwrap(), *bytes.get_ref());
            assert!(thumb.join().unwrap().file_path.is_some());
            assert_eq!(chart.join().unwrap().red.iter().sum::<u32>(), 192);
        });
    }
}
