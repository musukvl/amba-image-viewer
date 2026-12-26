use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::folders::{io_error_message, is_jpeg_path, names_equal};
use crate::outcome::{Outcome, Status, revision};
use crate::photo_io::change;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoice {
    Replace,
    Skip,
    KeepBoth,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOpResult {
    pub outcomes: Vec<Outcome>,
    pub message: String,
    pub partial_failure: Option<String>,
}

struct TransferUnit {
    primary: PathBuf,
    extras: Vec<PathBuf>,
}

fn validate_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err("Rename failed: invalid name".into());
    }
    Ok(trimmed)
}

fn same_path(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

fn same_file(left: &Path, right: &Path) -> bool {
    match (fs::metadata(left), fs::metadata(right)) {
        (Ok(left_meta), Ok(right_meta)) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                return left_meta.dev() == right_meta.dev() && left_meta.ino() == right_meta.ino();
            }
            #[cfg(not(unix))]
            {
                let _ = (left_meta, right_meta);
                same_path(left, right)
            }
        }
        _ => same_path(left, right),
    }
}

fn stored_file_name(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    let wanted = path.file_name()?.to_str()?;
    let mut case_match = None;
    for entry in fs::read_dir(parent).ok()?.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name == wanted {
            return Some(name.to_string());
        }
        if name.eq_ignore_ascii_case(wanted) {
            case_match = Some(name.to_string());
        }
    }
    case_match
}

fn unique_rename_temp(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    parent.join(format!(".amba-rename-{}-{stamp}", std::process::id()))
}

fn rename_on_disk(from: &Path, to: &Path) -> Result<(), String> {
    let from_name = stored_file_name(from).unwrap_or_else(|| {
        from.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string()
    });
    let to_name = to
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    if from_name == to_name {
        return Ok(());
    }
    let case_only = from_name.eq_ignore_ascii_case(&to_name) && same_file(from, to);
    if case_only {
        let temp = unique_rename_temp(from);
        change(|| fs::rename(from, &temp)).map_err(|err| io_error_message(err, from))?;
        if let Err(err) = change(|| fs::rename(&temp, to)) {
            let _ = change(|| fs::rename(&temp, from));
            return Err(io_error_message(err, to));
        }
    } else {
        change(|| fs::rename(from, to)).map_err(|err| io_error_message(err, from))?;
    }
    match stored_file_name(to) {
        Some(stored) if stored == to_name => Ok(()),
        _ => Err("Rename failed: name unchanged".into()),
    }
}

fn unit_for(path: &Path) -> TransferUnit {
    let members = crate::photoshot::shot_members_for_ops(path);
    let primary = if crate::photoshot::is_rendering_path(path) {
        path.to_path_buf()
    } else if let Some(shot) = crate::photoshot::shot_for_path(path) {
        if members.len() > 1 {
            shot.path
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };
    let extras = members
        .into_iter()
        .filter(|member| !same_path(member, &primary))
        .collect();
    TransferUnit { primary, extras }
}

fn extra_dest_name(extra: &Path, old_primary: &Path, new_primary_name: &str) -> String {
    let extra_name = extra
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if is_jpeg_path(old_primary) && extra_name.to_ascii_lowercase().ends_with(".xmp") {
        return sidecar_name_for(new_primary_name, extra, old_primary);
    }
    let old_stem = old_primary
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let new_stem = Path::new(new_primary_name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(new_primary_name);
    if extra_name.len() >= old_stem.len()
        && (extra_name.starts_with(old_stem)
            || (cfg!(windows)
                && extra_name
                    .to_ascii_lowercase()
                    .starts_with(&old_stem.to_ascii_lowercase())))
    {
        format!("{new_stem}{}", &extra_name[old_stem.len()..])
    } else {
        extra_name.to_string()
    }
}

fn sidecar_name_for(new_jpeg_name: &str, old_sidecar: &Path, old_jpeg: &Path) -> String {
    let old_sidecar_name = old_sidecar
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let old_jpeg_name = old_jpeg
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if names_equal(old_sidecar_name, &format!("{old_jpeg_name}.xmp")) {
        format!("{new_jpeg_name}.xmp")
    } else {
        let stem = Path::new(new_jpeg_name)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or(new_jpeg_name);
        format!("{stem}.xmp")
    }
}

fn split_name(name: &str) -> (String, Option<String>) {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name)
        .to_string();
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_string);
    (stem, ext)
}

fn looks_like_file_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "jpg" | "jpeg" | "jpe" | "arw" | "png" | "gif" | "webp" | "xmp" | "tif" | "tiff" | "txt"
    )
}

pub fn numbered_name_for(name: &str, index: u32, is_dir: bool) -> String {
    if index == 0 {
        return name.to_string();
    }
    if is_dir {
        return format!("{name} ({index})");
    }
    let (stem, ext) = split_name(name);
    match ext {
        Some(ext) if looks_like_file_extension(&ext) => format!("{stem} ({index}).{ext}"),
        _ => format!("{name} ({index})"),
    }
}

pub fn keep_both_path(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new(""));
    let original = dest
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let is_dir = dest.is_dir();
    for index in 1..10_000 {
        let candidate = parent.join(numbered_name_for(original, index, is_dir));
        if !candidate.exists() {
            return candidate;
        }
    }
    dest.to_path_buf()
}

fn keep_both_primary_name(
    dest_dir: &Path,
    primary_name: &str,
    extra_names_for_primary: impl Fn(&str) -> Vec<String>,
) -> String {
    let is_dir = dest_dir.join(primary_name).is_dir();
    for index in 0..10_000 {
        let candidate_name = numbered_name_for(primary_name, index, is_dir);
        let primary_dest = dest_dir.join(&candidate_name);
        let extra_busy = extra_names_for_primary(&candidate_name)
            .into_iter()
            .any(|extra_name| dest_dir.join(extra_name).exists());
        if !primary_dest.exists() && !extra_busy {
            return candidate_name;
        }
    }
    primary_name.to_string()
}

fn preserve_modified(source: &Path, dest: &Path) {
    if let Ok(modified) = fs::metadata(source).and_then(|metadata| metadata.modified()) {
        if let Ok(file) = fs::OpenOptions::new().write(true).open(dest) {
            let _ = file.set_modified(modified);
        }
    }
}

fn copy_symlink(source: &Path, dest: &Path) -> Result<bool, String> {
    let metadata = fs::symlink_metadata(source).map_err(|err| io_error_message(err, source))?;
    if !metadata.file_type().is_symlink() {
        return Ok(false);
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| io_error_message(err, parent))?;
    }
    let target = fs::read_link(source).map_err(|err| io_error_message(err, source))?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&target, dest).map_err(|err| io_error_message(err, dest))?;
        return Ok(true);
    }
    #[cfg(windows)]
    {
        let result = if source.is_dir() {
            std::os::windows::fs::symlink_dir(&target, dest)
        } else {
            std::os::windows::fs::symlink_file(&target, dest)
        };
        result.map_err(|err| io_error_message(err, dest))?;
        return Ok(true);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, dest);
        Ok(false)
    }
}

fn copy_one(source: &Path, dest: &Path) -> Result<(), String> {
    if same_path(source, dest) {
        return Err("Cannot copy a file onto itself".into());
    }
    if copy_symlink(source, dest)? {
        return Ok(());
    }
    if source.is_dir() {
        copy_dir(source, dest)?;
        preserve_modified(source, dest);
        Ok(())
    } else {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|err| io_error_message(err, parent))?;
        }
        fs::copy(source, dest).map_err(|err| io_error_message(err, source))?;
        preserve_modified(source, dest);
        Ok(())
    }
}

fn copy_dir(source: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|err| io_error_message(err, dest))?;
    for item in fs::read_dir(source).map_err(|err| io_error_message(err, source))? {
        let item = item.map_err(|err| io_error_message(err, source))?;
        copy_one(&item.path(), &dest.join(item.file_name()))?;
    }
    Ok(())
}

fn trash_existing(path: &Path) -> Result<(), String> {
    change(|| trash::delete(path)).map_err(|err| format!("Could not move to Trash: {err}"))
}

fn source_inside_dest(source: &Path, dest: &Path) -> bool {
    let source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let dest = fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    source != dest && source.starts_with(&dest)
}

// Copy into an isolated sibling first. Never remove a move source before
// publication, and keep the previous destination recoverable until Trash accepts it.
fn replace_path(
    source: &Path,
    dest: &Path,
    move_items: bool,
    result: &mut Outcome,
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) {
    if same_path(source, dest) || source_inside_dest(source, dest) {
        result.fail(
            "validate",
            "unsafeTarget",
            "Cannot replace a source or its ancestor",
        );
        return;
    }
    let before = revision(dest);
    let source_before = revision(source);
    let dir = match tempfile::Builder::new()
        .prefix(".amba-replace-")
        .tempdir_in(dest.parent().unwrap())
    {
        Ok(dir) => dir,
        Err(e) => {
            result.fail("stage", "createFailed", e);
            return;
        }
    };
    let staged = dir.path().join("incoming");
    let old = dir.path().join("previous");
    let rename = |a: &Path, b: &Path| change(|| fs::rename(a, b));
    if let Err(e) = copy_one(source, &staged) {
        result.fail("stage", "copyFailed", e);
    } else if before != revision(dest) || source_before != revision(source) {
        result.fail("validate", "changed", "File changed during replacement");
    } else if let Err(e) = rename(dest, &old) {
        result.fail("backup", "renameFailed", e);
    } else {
        if let Err(e) = publish(&staged, dest) {
            result.fail("publish", "renameFailed", e);
        } else if let Err(e) = trash(&old) {
            result.fail("trash", "trashUnavailable", e);
            if rename(dest, &staged).is_err() {
                result.recovery_paths.push(crate::folders::ui_path(&old));
                let _ = dir.keep();
                return;
            }
        } else if move_items {
            if source_before != revision(source) {
                result.fail("cleanup", "changed", "Source changed and was retained");
            } else if let Err(e) = change(|| {
                fs::symlink_metadata(source).and_then(|m| delete_one(source, m.file_type()))
            }) {
                result.fail("cleanup", "sourceRetained", e);
            }
        }
        if matches!(result.step, "publish" | "trash")
            && (!matches!(dest.symlink_metadata(),Err(e) if e.kind() == std::io::ErrorKind::NotFound)
                || rename(&old, dest).is_err())
        {
            result.recovery_paths.push(crate::folders::ui_path(&old));
            let _ = dir.keep();
            return;
        }
    }
    let path = dir.path().to_owned();
    if let Err(err) = dir.close() {
        result.recovery_paths.push(crate::folders::ui_path(&path));
        let prior = result.error.take().unwrap_or_default();
        result.fail("cleanup", "cleanupFailed", format!("{prior} {err}"));
    }
}

fn transfer_file(source: &Path, dest: &Path, moving: bool, replacing: bool) -> Outcome {
    let step = if moving { "move" } else { "copy" };
    let mut result = Outcome::new(source, step).to(dest);
    if replacing && dest.symlink_metadata().is_ok() {
        replace_path(
            source,
            dest,
            moving,
            &mut result,
            |a, b| change(|| fs::rename(a, b)),
            trash_existing,
        );
    } else if dest.symlink_metadata().is_ok() {
        result.fail(
            "validate",
            "changed",
            "Destination appeared during transfer",
        );
    } else if let Err(e) = if moving {
        move_one(source, dest)
    } else {
        copy_one(source, dest)
    } {
        result.fail(step, "transferFailed", e);
    }
    result
}

fn move_one(source: &Path, dest: &Path) -> Result<(), String> {
    if same_path(source, dest) {
        return Ok(());
    }
    if change(|| fs::rename(source, dest)).is_ok() {
        return Ok(());
    }
    copy_one(source, dest)?;
    if source.is_dir() {
        change(|| fs::remove_dir_all(source)).map_err(|err| io_error_message(err, source))
    } else {
        change(|| fs::remove_file(source)).map_err(|err| io_error_message(err, source))
    }
}

fn folder_into_itself(source: &Path, dest_dir: &Path) -> bool {
    if !source.is_dir() {
        return false;
    }
    let source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let dest = fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());
    dest == source || dest.starts_with(&source)
}

// Return the actual UI paths, including SMB escaping, so the viewer can follow
// the same member and the folder tree can follow a renamed ancestor.
pub fn rename_target(
    path: &Path,
    new_name: &str,
    kind: &str,
) -> Result<Vec<(String, String)>, String> {
    let new_name = validate_name(new_name)?;
    let info = fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    let raw = crate::folders::ui_path(path);
    if path.file_name().is_none()
        || crate::network::parse_network_url(&raw).is_some_and(|url| url.rest.is_empty())
    {
        return Err("Cannot rename a drive or network share".into());
    }
    match kind {
        "folder" | "file"
            if (kind == "folder" && info.is_dir()) || (kind == "file" && info.is_file()) =>
        {
            apply_renames(vec![(path.to_owned(), path.with_file_name(new_name))])
        }
        "shot" if info.is_file() => rename_shot(path, new_name),
        _ => Err("The rename target changed. Select it again.".into()),
    }
}

fn rename_shot(path: &Path, new_stem: &str) -> Result<Vec<(String, String)>, String> {
    if let Some(parent) = path.parent() {
        crate::folder_cache::invalidate(parent);
    }
    let shot = crate::photoshot::shot_for_path(path)
        .filter(|shot| shot.path.file_name() == path.file_name())
        .ok_or("The photoshot changed. Select it again.")?;
    let old_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Missing shot name")?;
    let mut moves = Vec::new();
    for member in shot.members() {
        // Preserve the exact extension chain and casing, including .ARW.jpg and .ARW.xmp.
        let suffix = member
            .name
            .get(old_stem.len()..)
            .filter(|suffix| {
                suffix.starts_with('.')
                    && member.name[..old_stem.len()].eq_ignore_ascii_case(old_stem)
            })
            .ok_or("A photoshot member has an unexpected name")?;
        let dest = member.path.with_file_name(format!("{new_stem}{suffix}"));
        moves.push((member.path.clone(), dest));
    }
    apply_renames(moves)
}

fn apply_renames(moves: Vec<(PathBuf, PathBuf)>) -> Result<Vec<(String, String)>, String> {
    let mut destinations = HashSet::new();
    for (from, to) in &moves {
        fs::symlink_metadata(from).map_err(|err| io_error_message(err, from))?;
        if !destinations.insert(to) || (to.symlink_metadata().is_ok() && !same_file(from, to)) {
            return Err("Rename failed: name already exists".into());
        }
    }
    for (index, (from, to)) in moves.iter().enumerate() {
        if let Err(mut err) = rename_on_disk(from, to) {
            for (original, renamed) in moves[..index].iter().rev() {
                if (original.exists() && !same_file(original, renamed))
                    || rename_on_disk(renamed, original).is_err()
                {
                    err.push_str(&format!(" Could not restore {}.", original.display()));
                }
            }
            return Err(err);
        }
    }
    Ok(moves
        .iter()
        .map(|(from, to)| (crate::folders::ui_path(from), crate::folders::ui_path(to)))
        .collect())
}

fn canonical_key(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn independent_sources(sources: &[String]) -> Vec<String> {
    let paths: Vec<PathBuf> = sources
        .iter()
        .map(|source| crate::folders::decode_ui_path(source))
        .collect();
    let selected: HashSet<PathBuf> = paths.iter().map(|path| canonical_key(path)).collect();
    let selected_dirs: Vec<PathBuf> = paths
        .iter()
        .filter(|path| path.is_dir())
        .map(|path| canonical_key(path))
        .collect();
    let mut covered_extras = HashSet::new();
    for path in &paths {
        let source_key = canonical_key(path);
        for extra in unit_for(path).extras {
            // A selected preview can itself be an extra of its RAW primary.
            let key = canonical_key(&extra);
            if key != source_key {
                covered_extras.insert(key);
            }
        }
    }

    let mut seen_primaries = HashSet::new();
    sources
        .iter()
        .filter(|source| {
            let path = crate::folders::decode_ui_path(source);
            let key = canonical_key(&path);
            if selected_dirs
                .iter()
                .any(|dir| key != *dir && key.starts_with(dir) && selected.contains(dir))
            {
                return false;
            }
            if covered_extras.contains(&key) {
                return false;
            }
            let primary = canonical_key(&unit_for(&path).primary);
            seen_primaries.insert(primary)
        })
        .cloned()
        .collect()
}

fn transfer_paths(
    sources: &[String],
    dest_dir: &Path,
    conflict: ConflictChoice,
    move_items: bool,
) -> Result<FileOpResult, String> {
    let dest_dir = crate::folders::canonical_directory(dest_dir)?;
    for source in sources {
        if let Some(parent) = crate::folders::decode_ui_path(source).parent() {
            crate::folder_cache::open_directory(parent, true)?;
        }
    }
    crate::folder_cache::open_directory(&dest_dir, true)?;
    let sources = independent_sources(sources);
    let mut count = 0usize;
    let mut skipped = 0usize;
    let mut outcomes = Vec::new();

    for source in sources {
        let source_path = crate::folders::decode_ui_path(&source);
        fs::metadata(&source_path).map_err(|err| io_error_message(err, &source_path))?;
        if folder_into_itself(&source_path, &dest_dir) {
            return Err("Cannot move or copy a folder into itself".into());
        }

        let unit = unit_for(&source_path);
        let primary_name = unit
            .primary
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| "Path not found".to_string())?
            .to_string();
        let extra_namer = |candidate: &str| {
            unit.extras
                .iter()
                .map(|extra| extra_dest_name(extra, &unit.primary, candidate))
                .collect::<Vec<_>>()
        };

        let mut dest_name = primary_name.clone();
        let primary_dest = dest_dir.join(&dest_name);
        let copying_onto_self = !move_items && same_path(&unit.primary, &primary_dest);
        let conflict_exists = copying_onto_self || dest_conflict_for_unit(&unit, &dest_dir);
        let mut skip = || {
            for path in std::iter::once(&unit.primary).chain(&unit.extras) {
                let mut o = Outcome::new(path, "skip");
                o.status = Status::Skipped;
                outcomes.push(o);
            }
            skipped += 1;
        };
        if move_items && same_path(unit.primary.parent().unwrap_or(Path::new("")), &dest_dir) {
            skip();
            continue;
        }

        let mut replacing = false;
        if conflict_exists {
            match if copying_onto_self {
                ConflictChoice::KeepBoth
            } else {
                conflict
            } {
                ConflictChoice::Skip => {
                    skip();
                    continue;
                }
                ConflictChoice::KeepBoth => {
                    dest_name = if unit.extras.is_empty() {
                        keep_both_path(&primary_dest)
                            .file_name()
                            .and_then(|value| value.to_str())
                            .unwrap_or(&primary_name)
                            .to_string()
                    } else {
                        keep_both_primary_name(&dest_dir, &primary_name, &extra_namer)
                    };
                }
                ConflictChoice::Replace => {
                    if same_path(&unit.primary, &primary_dest) {
                        return Err("Cannot replace a file with itself".into());
                    }
                    if primary_dest.exists()
                        && primary_dest.is_dir()
                        && source_inside_dest(&unit.primary, &primary_dest)
                    {
                        return Err("Cannot replace a folder with an item inside it".into());
                    }
                    replacing = true;
                }
            }
        }

        let final_primary = dest_dir.join(&dest_name);
        let previous_extras = if replacing {
            unit_for(&final_primary).extras
        } else {
            Vec::new()
        };
        let primary = transfer_file(&unit.primary, &final_primary, move_items, replacing);
        let blocked = primary.status == Status::Failed;
        outcomes.push(primary);
        if !blocked {
            count += 1;
        }
        let mut new_extra_dests = Vec::new();
        let mut complete = !blocked;
        for extra in &unit.extras {
            let dest = dest_dir.join(extra_dest_name(extra, &unit.primary, &dest_name));
            let result = if blocked {
                let mut o = Outcome::new(extra, "companion").to(&dest);
                o.fail("companion", "dependencyFailed", "Primary transfer failed");
                o
            } else {
                transfer_file(extra, &dest, move_items, replacing)
            };
            complete &= result.status == Status::Completed;
            outcomes.push(result);
            new_extra_dests.push(dest);
        }
        if complete {
            for old in previous_extras {
                if old.exists() && !new_extra_dests.iter().any(|d| same_path(&old, d)) {
                    let mut o = Outcome::new(&old, "trash");
                    if let Err(e) = trash_existing(&old) {
                        o.fail("trash", "trashUnavailable", e);
                    }
                    outcomes.push(o);
                }
            }
        }
    }
    let verb = if move_items { "Moved" } else { "Copied" };
    let mut message = format!("{verb} {count} items");
    if skipped > 0 {
        message.push_str(&format!(", skipped {skipped}"));
    }
    Ok(FileOpResult {
        message,
        partial_failure: failures(&outcomes),
        outcomes,
    })
}

fn failures(outcomes: &[Outcome]) -> Option<String> {
    let messages: Vec<_> = outcomes.iter().filter_map(Outcome::details).collect();
    (!messages.is_empty()).then(|| messages.join("; "))
}

fn dest_conflict_for_unit(unit: &TransferUnit, dest_dir: &Path) -> bool {
    let Some(primary_name) = unit.primary.file_name().and_then(|value| value.to_str()) else {
        return false;
    };
    let primary_dest = dest_dir.join(primary_name);
    if primary_dest.exists() && !same_path(&unit.primary, &primary_dest) {
        return true;
    }
    for extra in &unit.extras {
        let extra_dest = dest_dir.join(extra_dest_name(extra, &unit.primary, primary_name));
        if extra_dest.exists() && !same_path(extra, &extra_dest) {
            return true;
        }
    }
    false
}

pub fn preview_conflicts(sources: &[String], dest_dir: &Path) -> Result<Vec<String>, String> {
    let dest_dir = crate::folders::canonical_directory(dest_dir)?;
    for source in sources {
        if let Some(parent) = crate::folders::decode_ui_path(source).parent() {
            crate::folder_cache::open_directory(parent, true)?;
        }
    }
    crate::folder_cache::open_directory(&dest_dir, true)?;
    let sources = independent_sources(sources);
    let mut conflicts = Vec::new();
    for source in sources {
        let source_path = crate::folders::decode_ui_path(&source);
        fs::metadata(&source_path).map_err(|err| io_error_message(err, &source_path))?;
        let unit = unit_for(&source_path);
        if dest_conflict_for_unit(&unit, &dest_dir) {
            conflicts.push(source);
        }
    }
    Ok(conflicts)
}

pub fn copy_paths(
    sources: &[String],
    dest_dir: &Path,
    conflict: ConflictChoice,
) -> Result<FileOpResult, String> {
    transfer_paths(sources, dest_dir, conflict, false)
}

pub fn move_paths(
    sources: &[String],
    dest_dir: &Path,
    conflict: ConflictChoice,
) -> Result<FileOpResult, String> {
    transfer_paths(sources, dest_dir, conflict, true)
}

pub fn create_folder(parent: &Path, name: &str) -> Result<FileOpResult, String> {
    let name = validate_name(name)?;
    let parent = crate::folders::canonical_directory(parent)?;
    let dest = parent.join(name);
    if dest.exists() {
        return Err("Rename failed: name already exists".into());
    }
    fs::create_dir(&dest).map_err(|err| io_error_message(err, &dest))?;
    Ok(FileOpResult {
        message: format!("Created folder {name}"),
        outcomes: vec![Outcome::new(&dest, "create")],
        partial_failure: None,
    })
}

// Expand logical items to physical files for the clipboard and deletion confirmation.
// Never rediscover members while deleting them, since removing the primary can change grouping.
fn selection_files(paths: &[String]) -> Result<Vec<(PathBuf, fs::FileType)>, String> {
    let mut parents = HashSet::new();
    for raw in paths {
        let path = crate::folders::decode_ui_path(raw);
        if let Some(parent) = path.parent() {
            if parents.insert(parent.to_path_buf()) {
                crate::folder_cache::invalidate(parent);
            }
        }
    }
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    for raw in independent_sources(paths) {
        let source = crate::folders::decode_ui_path(&raw);
        let unit = unit_for(&source);
        for target in std::iter::once(unit.primary).chain(unit.extras) {
            if seen.insert(target.clone()) {
                let info =
                    fs::symlink_metadata(&target).map_err(|err| io_error_message(err, &target))?;
                targets.push((target, info.file_type()));
            }
        }
    }
    Ok(targets)
}

pub fn selection_paths(paths: &[String]) -> Result<Vec<String>, String> {
    Ok(selection_files(paths)?
        .iter()
        .map(|(path, _)| crate::folders::ui_path(path))
        .collect())
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteTarget {
    revision: String,
    path: String,
    is_dir: bool,
}

fn delete_plan(paths: &[String]) -> Result<Vec<(PathBuf, fs::FileType, DeleteTarget)>, String> {
    selection_files(paths)?
        .into_iter()
        .map(|(path, kind)| {
            let raw = crate::folders::ui_path(&path);
            let share_root =
                crate::network::parse_network_url(&raw).is_some_and(|url| url.rest.is_empty());
            if !path.is_absolute() || path.file_name().is_none() || share_root {
                return Err(format!("Cannot delete a drive or network share: {raw}"));
            }
            let revision = revision(&path);
            Ok((
                path,
                kind,
                DeleteTarget {
                    revision,
                    path: raw,
                    is_dir: kind.is_dir(),
                },
            ))
        })
        .collect()
}

pub fn preview_delete(paths: &[String]) -> Result<Vec<DeleteTarget>, String> {
    Ok(delete_plan(paths)?
        .into_iter()
        .map(|(_, _, target)| target)
        .collect())
}

fn delete_one(path: &Path, kind: fs::FileType) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if kind.is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    if kind.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn delete_paths(paths: &[String], confirmed: &[DeleteTarget]) -> Result<FileOpResult, String> {
    let plan = delete_plan(paths)?;
    if !plan.iter().map(|(_, _, target)| target).eq(confirmed) {
        return Err("The selection changed. Review the files again before deleting.".into());
    }
    let mut outcomes = Vec::new();
    for (path, kind, target) in plan {
        let mut o = Outcome::new(&path, "delete");
        if revision(&path) != target.revision {
            o.fail(
                "validate",
                "changed",
                "Review this file again before deleting",
            );
        } else if let Err(e) = change(|| delete_one(&path, kind)) {
            o.fail("delete", "deleteFailed", e);
        }
        outcomes.push(o);
    }
    let count = outcomes
        .iter()
        .filter(|o| o.status == Status::Completed)
        .count();
    Ok(FileOpResult {
        message: format!("Deleted {count} items"),
        partial_failure: failures(&outcomes),
        outcomes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-ops-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        crate::folders::canonical_directory(&dir).unwrap()
    }

    #[test]
    fn failed_publish_and_unavailable_trash_restore_both_originals() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source");
        let dst = dir.path().join("dest");
        fs::write(&src, "new").unwrap();
        fs::write(&dst, "old").unwrap();
        for publish in [false, true] {
            let mut result = Outcome::new(&src, "move").to(&dst);
            replace_path(
                &src,
                &dst,
                true,
                &mut result,
                |a, b| {
                    if publish {
                        fs::rename(a, b)
                    } else {
                        Err(std::io::ErrorKind::PermissionDenied.into())
                    }
                },
                |_| Err("Trash unavailable".into()),
            );
            assert_eq!(result.status, Status::Failed);
            assert_eq!(result.step, if publish { "trash" } else { "publish" });
            assert_eq!(fs::read(&src).unwrap(), b"new");
            assert_eq!(fs::read(&dst).unwrap(), b"old");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        }
    }

    #[test]
    fn same_path_replacement_requires_new_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        fs::write(&file, b"old").unwrap();
        let paths = [crate::folders::ui_path(&file)];
        let confirmed = preview_delete(&paths).unwrap();
        fs::remove_file(&file).unwrap();
        fs::write(&file, b"replacement").unwrap();
        assert!(delete_paths(&paths, &confirmed).is_err());
        assert_eq!(fs::read(file).unwrap(), b"replacement");
    }

    #[test]
    fn keep_both_adds_numeric_suffix() {
        let dir = temp_dir("keep-both");
        let dest = dir.join("photo.jpg");
        File::create(&dest).unwrap();
        let next = keep_both_path(&dest);
        assert_eq!(next.file_name().unwrap(), "photo (1).jpg");
        File::create(&next).unwrap();
        let third = keep_both_path(&dest);
        assert_eq!(third.file_name().unwrap(), "photo (2).jpg");
    }

    #[test]
    fn keep_both_suffix_for_extensionless_names() {
        assert_eq!(numbered_name_for("Album", 1, false), "Album (1)");
        assert_eq!(
            numbered_name_for("photo.jpg.xmp", 1, false),
            "photo.jpg (1).xmp"
        );
        assert_eq!(
            numbered_name_for("2024.12.24 Party", 1, false),
            "2024.12.24 Party (1)"
        );
        assert_eq!(
            numbered_name_for("2024.12.24 Party", 1, true),
            "2024.12.24 Party (1)"
        );
    }

    #[test]
    fn rename_trims_surrounding_spaces() {
        let dir = temp_dir("rename-trim");
        let source = dir.join("photo.jpg");
        File::create(&source).unwrap();
        rename_target(&source, " trip.jpg ", "file").unwrap();
        assert!(dir.join("trip.jpg").is_file());
        assert!(!dir.join(" trip.jpg ").exists());
    }

    fn listed_name(dir: &Path, expected: &str) -> String {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|name| name.eq_ignore_ascii_case(expected))
            .unwrap_or_default()
    }

    #[test]
    fn case_only_rename_changes_the_stored_name() {
        let dir = temp_dir("rename-case");
        let source = dir.join("photo.jpg");
        File::create(&source).unwrap();
        File::create(dir.join("photo.jpg.xmp")).unwrap();
        rename_target(&source, "Photo", "shot").unwrap();
        assert_eq!(listed_name(&dir, "photo.jpg"), "Photo.jpg");
        assert_eq!(listed_name(&dir, "photo.jpg.xmp"), "Photo.jpg.xmp");
    }

    #[test]
    fn rename_to_the_same_name_keeps_the_file() {
        let dir = temp_dir("rename-same");
        let source = dir.join("photo.jpg");
        File::create(&source).unwrap();
        rename_target(&source, "photo.jpg", "file").unwrap();
        assert_eq!(listed_name(&dir, "photo.jpg"), "photo.jpg");
        assert!(source.exists());
    }

    #[test]
    fn rename_conflict_is_rejected() {
        let dir = temp_dir("rename-conflict");
        let source = dir.join("photo.jpg");
        let dest = dir.join("trip.jpg");
        File::create(&source).unwrap();
        File::create(&dest).unwrap();
        let err = rename_target(&source, "trip.jpg", "file").unwrap_err();
        assert_eq!(err, "Rename failed: name already exists");
        assert!(source.exists());
        assert!(dest.exists());
    }

    #[test]
    fn rename_jpeg_also_renames_full_name_sidecar() {
        let dir = temp_dir("rename-sidecar");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        File::create(dir.join("photo.jpg.xmp")).unwrap();
        rename_target(&jpeg, "trip", "shot").unwrap();
        assert!(dir.join("trip.jpg").exists());
        assert!(dir.join("trip.jpg.xmp").exists());
        assert!(!dir.join("photo.jpg").exists());
        assert!(!dir.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn rename_jpeg_preserves_stem_sidecar_style() {
        let dir = temp_dir("rename-stem-sidecar");
        let jpeg = dir.join("photo.jpg");
        File::create(&jpeg).unwrap();
        File::create(dir.join("photo.xmp")).unwrap();
        rename_target(&jpeg, "trip", "shot").unwrap();
        assert!(dir.join("trip.jpg").exists());
        assert!(dir.join("trip.xmp").exists());
        assert!(!dir.join("photo.xmp").exists());
    }

    #[test]
    fn copy_folder_into_itself_fails() {
        let dir = temp_dir("copy-self");
        let nested = dir.join("album");
        fs::create_dir(&nested).unwrap();
        let err = copy_paths(
            &[nested.to_string_lossy().into_owned()],
            &nested,
            ConflictChoice::KeepBoth,
        )
        .unwrap_err();
        assert_eq!(err, "Cannot move or copy a folder into itself");
    }

    fn write_pair(dir: &Path, jpeg_name: &str, sidecar_name: &str, jpeg_bytes: &[u8], xmp: &[u8]) {
        fs::write(dir.join(jpeg_name), jpeg_bytes).unwrap();
        fs::write(dir.join(sidecar_name), xmp).unwrap();
    }

    #[test]
    fn copy_jpeg_also_copies_paired_sidecar() {
        let src = temp_dir("copy-sidecar-src");
        let dest = temp_dir("copy-sidecar-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"jpeg-a", b"xmp-a");
        copy_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"jpeg-a");
        assert_eq!(fs::read(dest.join("photo.jpg.xmp")).unwrap(), b"xmp-a");
        assert!(src.join("photo.jpg").exists());
        assert!(src.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn move_jpeg_also_moves_paired_sidecar() {
        let src = temp_dir("move-sidecar-src");
        let dest = temp_dir("move-sidecar-dest");
        write_pair(&src, "photo.jpg", "photo.xmp", b"jpeg-b", b"xmp-b");
        move_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"jpeg-b");
        assert_eq!(fs::read(dest.join("photo.xmp")).unwrap(), b"xmp-b");
        assert!(!src.join("photo.jpg").exists());
        assert!(!src.join("photo.xmp").exists());
    }

    #[test]
    fn copy_skip_leaves_destination_unchanged() {
        let src = temp_dir("copy-skip-src");
        let dest = temp_dir("copy-skip-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"new-jpeg", b"new-xmp");
        write_pair(&dest, "photo.jpg", "photo.jpg.xmp", b"old-jpeg", b"old-xmp");
        let result = copy_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::Skip,
        )
        .unwrap();
        assert!(result.message.contains("skipped 1"));
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"old-jpeg");
        assert_eq!(fs::read(dest.join("photo.jpg.xmp")).unwrap(), b"old-xmp");
    }

    #[test]
    fn copy_replace_overwrites_jpeg_and_sidecar() {
        let src = temp_dir("copy-replace-src");
        let dest = temp_dir("copy-replace-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"new-jpeg", b"new-xmp");
        write_pair(&dest, "photo.jpg", "photo.jpg.xmp", b"old-jpeg", b"old-xmp");
        copy_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::Replace,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"new-jpeg");
        assert_eq!(fs::read(dest.join("photo.jpg.xmp")).unwrap(), b"new-xmp");
    }

    #[test]
    fn copy_keep_both_renames_jpeg_and_sidecar() {
        let src = temp_dir("copy-keep-src");
        let dest = temp_dir("copy-keep-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"new-jpeg", b"new-xmp");
        write_pair(&dest, "photo.jpg", "photo.jpg.xmp", b"old-jpeg", b"old-xmp");
        copy_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"old-jpeg");
        assert_eq!(fs::read(dest.join("photo (1).jpg")).unwrap(), b"new-jpeg");
        assert_eq!(
            fs::read(dest.join("photo (1).jpg.xmp")).unwrap(),
            b"new-xmp"
        );
    }

    #[test]
    fn move_skip_replace_and_keep_both_honor_sidecar_conflicts() {
        let skip_src = temp_dir("move-skip-src");
        let skip_dest = temp_dir("move-skip-dest");
        write_pair(&skip_src, "photo.jpg", "photo.jpg.xmp", b"new", b"new-x");
        write_pair(&skip_dest, "photo.jpg", "photo.jpg.xmp", b"old", b"old-x");
        move_paths(
            &[skip_src.join("photo.jpg").to_string_lossy().into_owned()],
            &skip_dest,
            ConflictChoice::Skip,
        )
        .unwrap();
        assert!(skip_src.join("photo.jpg").exists());
        assert_eq!(fs::read(skip_dest.join("photo.jpg")).unwrap(), b"old");

        let replace_src = temp_dir("move-replace-src");
        let replace_dest = temp_dir("move-replace-dest");
        write_pair(&replace_src, "photo.jpg", "photo.jpg.xmp", b"new", b"new-x");
        write_pair(
            &replace_dest,
            "photo.jpg",
            "photo.jpg.xmp",
            b"old",
            b"old-x",
        );
        move_paths(
            &[replace_src.join("photo.jpg").to_string_lossy().into_owned()],
            &replace_dest,
            ConflictChoice::Replace,
        )
        .unwrap();
        assert!(!replace_src.join("photo.jpg").exists());
        assert_eq!(fs::read(replace_dest.join("photo.jpg")).unwrap(), b"new");
        assert_eq!(
            fs::read(replace_dest.join("photo.jpg.xmp")).unwrap(),
            b"new-x"
        );

        let keep_src = temp_dir("move-keep-src");
        let keep_dest = temp_dir("move-keep-dest");
        write_pair(&keep_src, "photo.jpg", "photo.jpg.xmp", b"new", b"new-x");
        write_pair(&keep_dest, "photo.jpg", "photo.jpg.xmp", b"old", b"old-x");
        move_paths(
            &[keep_src.join("photo.jpg").to_string_lossy().into_owned()],
            &keep_dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert!(!keep_src.join("photo.jpg").exists());
        assert_eq!(fs::read(keep_dest.join("photo.jpg")).unwrap(), b"old");
        assert_eq!(fs::read(keep_dest.join("photo (1).jpg")).unwrap(), b"new");
        assert_eq!(
            fs::read(keep_dest.join("photo (1).jpg.xmp")).unwrap(),
            b"new-x"
        );
    }

    #[test]
    fn preview_conflicts_includes_sidecar_destination() {
        let src = temp_dir("preview-src");
        let dest = temp_dir("preview-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"jpeg", b"xmp");
        fs::write(dest.join("photo.jpg.xmp"), b"existing-xmp").unwrap();
        let conflicts = preview_conflicts(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
        )
        .unwrap();
        assert_eq!(
            conflicts,
            vec![src.join("photo.jpg").to_string_lossy().into_owned()]
        );
    }

    #[test]
    fn clipboard_round_trip_duplicates_a_photoshot_once_in_place() {
        let dir = temp_dir("clipboard-shot");
        let raw = dir.join("shot.ARW");
        write_pair(&dir, "shot.jpg", "shot.xmp", b"jpeg", b"xmp");
        fs::write(&raw, b"raw").unwrap();
        let selected = vec![crate::folders::ui_path(&raw)];
        let files = selection_paths(&selected).unwrap();
        assert_eq!(files.len(), 3);
        let sources = independent_sources(&files);
        assert_eq!(sources, selected);
        copy_paths(&sources, &dir, ConflictChoice::KeepBoth).unwrap();
        for ext in ["ARW", "jpg", "xmp"] {
            assert_eq!(
                fs::read(dir.join(format!("shot (1).{ext}"))).unwrap(),
                fs::read(dir.join(format!("shot.{ext}"))).unwrap()
            );
        }
        assert_eq!(fs::read_dir(dir).unwrap().count(), 6);
    }

    #[test]
    fn copy_into_same_folder_keeps_original_file() {
        let dir = temp_dir("copy-same-file");
        let source = dir.join("photo.jpg");
        fs::write(&source, b"original-bytes").unwrap();
        copy_paths(
            &[source.to_string_lossy().into_owned()],
            &dir,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"original-bytes");
        assert_eq!(
            fs::read(dir.join("photo (1).jpg")).unwrap(),
            b"original-bytes"
        );
    }

    #[test]
    fn copy_folder_into_parent_keeps_original_tree() {
        let dir = temp_dir("copy-same-folder");
        let album = dir.join("album");
        fs::create_dir(&album).unwrap();
        fs::write(album.join("photo.jpg"), b"nested-bytes").unwrap();
        copy_paths(
            &[album.to_string_lossy().into_owned()],
            &dir,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(album.join("photo.jpg")).unwrap(), b"nested-bytes");
        assert_eq!(
            fs::read(dir.join("album (1)").join("photo.jpg")).unwrap(),
            b"nested-bytes"
        );
    }

    #[test]
    fn copy_replace_keeps_destination_when_source_cannot_be_read() {
        let src = temp_dir("copy-replace-fail-src");
        let dest = temp_dir("copy-replace-fail-dest");
        let source = src.join("photo.jpg");
        let dest_file = dest.join("photo.jpg");
        fs::write(&source, b"new-jpeg").unwrap();
        fs::write(&dest_file, b"old-jpeg").unwrap();
        #[cfg(windows)]
        let _exclusive = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&source)
                .unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&source, fs::Permissions::from_mode(0o000)).unwrap();
        }
        let result = copy_paths(
            &[source.to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::Replace,
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&source, fs::Permissions::from_mode(0o644));
        }
        assert_eq!(result.unwrap().outcomes[0].status, Status::Failed);
        assert_eq!(fs::read(&dest_file).unwrap(), b"old-jpeg");
    }

    #[test]
    fn replace_refuses_folder_that_contains_the_source() {
        let dir = temp_dir("replace-nested");
        let album = dir.join("Album");
        let inner = album.join("Album");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("photo.jpg"), b"inner").unwrap();
        fs::write(album.join("keep.jpg"), b"outer").unwrap();
        let err = move_paths(
            &[inner.to_string_lossy().into_owned()],
            &dir,
            ConflictChoice::Replace,
        )
        .unwrap_err();
        assert_eq!(err, "Cannot replace a folder with an item inside it");
        assert_eq!(fs::read(inner.join("photo.jpg")).unwrap(), b"inner");
        assert_eq!(fs::read(album.join("keep.jpg")).unwrap(), b"outer");
    }

    #[test]
    fn copy_replace_drops_old_sidecar_when_replacement_has_none() {
        let src = temp_dir("copy-replace-sidecar-src");
        let dest = temp_dir("copy-replace-sidecar-dest");
        fs::write(src.join("photo.jpg"), b"new-jpeg").unwrap();
        write_pair(&dest, "photo.jpg", "photo.jpg.xmp", b"old-jpeg", b"old-xmp");
        copy_paths(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::Replace,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"new-jpeg");
        assert!(!dest.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn move_jpeg_and_its_sidecar_together() {
        let src = temp_dir("move-pair-src");
        let dest = temp_dir("move-pair-dest");
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"jpeg-c", b"xmp-c");
        move_paths(
            &[
                src.join("photo.jpg").to_string_lossy().into_owned(),
                src.join("photo.jpg.xmp").to_string_lossy().into_owned(),
            ],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("photo.jpg")).unwrap(), b"jpeg-c");
        assert_eq!(fs::read(dest.join("photo.jpg.xmp")).unwrap(), b"xmp-c");
        assert!(!src.join("photo.jpg").exists());
        assert!(!src.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn delete_jpeg_also_deletes_paired_sidecar() {
        let dir = temp_dir("delete-sidecar");
        write_pair(&dir, "photo.jpg", "photo.jpg.xmp", b"jpeg", b"xmp");
        let paths = &[dir.join("photo.jpg").to_string_lossy().into_owned()];
        delete_paths(paths, &preview_delete(paths).unwrap()).unwrap();
        assert!(!dir.join("photo.jpg").exists());
        assert!(!dir.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn copy_photoshot_keeps_arw_jpeg_and_sidecar_together() {
        let src = temp_dir("copy-shot-src");
        let dest = temp_dir("copy-shot-dest");
        fs::write(src.join("AAAA.arw"), b"arw-bytes").unwrap();
        fs::write(src.join("AAAA.jpg"), b"jpeg-bytes").unwrap();
        fs::write(src.join("AAAA.xmp"), b"<x:xmpmeta></x:xmpmeta>").unwrap();
        copy_paths(
            &[src.join("AAAA.arw").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("AAAA.arw")).unwrap(), b"arw-bytes");
        assert_eq!(fs::read(dest.join("AAAA.jpg")).unwrap(), b"jpeg-bytes");
        assert!(dest.join("AAAA.xmp").is_file());
    }

    #[test]
    fn rename_shot_preserves_all_suffixes_and_leaves_other_renderings_alone() {
        let dir = temp_dir("rename-all-members");
        let suffixes = [".ARW", ".ARW.jpg", ".JPG", ".xmp", ".ARW.xmp"];
        for suffix in suffixes {
            fs::write(dir.join(format!("DSC1{suffix}")), suffix).unwrap();
        }
        fs::write(dir.join("DSC1-edit.jpg"), "edit").unwrap();
        let moves = rename_target(&dir.join("DSC1.ARW"), "Snow 2.5", "shot").unwrap();
        assert_eq!(moves.len(), suffixes.len());
        for suffix in suffixes {
            assert!(!dir.join(format!("DSC1{suffix}")).exists());
            assert_eq!(
                fs::read_to_string(dir.join(format!("Snow 2.5{suffix}"))).unwrap(),
                suffix
            );
        }
        assert!(dir.join("DSC1-edit.jpg").is_file());
    }

    #[test]
    fn rename_shot_checks_all_collisions_before_renaming_anything() {
        let dir = temp_dir("rename-shot-conflict");
        for name in ["DSC1.ARW", "DSC1.ARW.jpg", "DSC1.xmp", "Snow.xmp"] {
            fs::write(dir.join(name), name).unwrap();
        }
        assert!(rename_target(&dir.join("DSC1.ARW"), "Snow", "shot").is_err());
        assert!(dir.join("DSC1.ARW").is_file());
        assert!(dir.join("DSC1.ARW.jpg").is_file());
        assert!(dir.join("DSC1.xmp").is_file());
        assert_eq!(
            fs::read_to_string(dir.join("Snow.xmp")).unwrap(),
            "Snow.xmp"
        );
    }

    #[test]
    fn rename_folder_and_single_file_keep_other_members_intact() {
        let dir = temp_dir("rename-folder");
        let old = dir.join("old");
        let new = dir.join("new");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("DSC1.ARW"), "raw").unwrap();
        fs::write(old.join("DSC1.ARW.jpg"), "jpg").unwrap();
        let changed = rename_target(&old, "new", "folder").unwrap();
        assert_eq!(
            changed,
            vec![(crate::folders::ui_path(&old), crate::folders::ui_path(&new))]
        );
        assert!(!old.exists());
        rename_target(&new.join("DSC1.ARW.jpg"), "Only.jpg", "file").unwrap();
        assert!(new.join("DSC1.ARW").is_file());
        assert!(new.join("Only.jpg").is_file());
    }

    #[test]
    fn rename_photoshot_renames_paired_members() {
        let dir = temp_dir("rename-shot");
        fs::write(dir.join("AAAA.arw"), b"arw").unwrap();
        fs::write(dir.join("AAAA.arw.jpg"), b"jpeg").unwrap();
        fs::write(dir.join("AAAA.xmp"), b"<x/>").unwrap();
        rename_target(&dir.join("AAAA.arw"), "BBBB", "shot").unwrap();
        assert!(dir.join("BBBB.arw").is_file());
        assert!(dir.join("BBBB.arw.jpg").is_file());
        assert!(dir.join("BBBB.xmp").is_file());
        assert!(!dir.join("AAAA.arw").exists());
    }

    #[test]
    fn move_photoshot_keeps_arw_jpeg_and_sidecar_together() {
        let src = temp_dir("move-shot-src");
        let dest = temp_dir("move-shot-dest");
        fs::write(src.join("AAAA.arw"), b"arw-bytes").unwrap();
        fs::write(src.join("AAAA.jpg"), b"jpeg-bytes").unwrap();
        fs::write(src.join("AAAA.xmp"), b"<x:xmpmeta></x:xmpmeta>").unwrap();
        move_paths(
            &[src.join("AAAA.arw").to_string_lossy().into_owned()],
            &dest,
            ConflictChoice::KeepBoth,
        )
        .unwrap();
        assert!(!src.join("AAAA.arw").exists());
        assert!(!src.join("AAAA.jpg").exists());
        assert!(!src.join("AAAA.xmp").exists());
        assert_eq!(fs::read(dest.join("AAAA.arw")).unwrap(), b"arw-bytes");
        assert_eq!(fs::read(dest.join("AAAA.jpg")).unwrap(), b"jpeg-bytes");
        assert!(dest.join("AAAA.xmp").is_file());
    }

    #[test]
    fn delete_plan_deduplicates_and_requires_reconfirmation_when_members_change() {
        let dir = temp_dir("delete-plan");
        let raw = dir.join("a.arw");
        let jpeg = dir.join("a.jpg");
        let rendering = dir.join("a-edit.jpg");
        for path in [&raw, &jpeg, &rendering] {
            fs::write(path, b"photo").unwrap();
        }
        let paths = vec![
            crate::folders::ui_path(&raw),
            crate::folders::ui_path(&jpeg),
        ];
        let plan = preview_delete(&paths).unwrap();
        assert!(plan.iter().map(|target| &target.path).eq(&paths));
        fs::write(dir.join("a.xmp"), b"xmp").unwrap();
        assert!(delete_paths(&paths, &plan).unwrap_err().contains("changed"));
        assert_eq!(
            selection_paths(&[crate::folders::ui_path(&raw)]).unwrap(),
            vec![
                crate::folders::ui_path(&raw),
                crate::folders::ui_path(&jpeg),
                crate::folders::ui_path(&dir.join("a.xmp")),
            ]
        );
        assert_eq!(
            selection_paths(&[crate::folders::ui_path(&rendering)]).unwrap(),
            vec![crate::folders::ui_path(&rendering)]
        );
        assert_eq!(selection_paths(&paths).unwrap().len(), 3);
        assert!(raw.exists() && jpeg.exists() && rendering.exists());
    }

    #[test]
    fn delete_photoshot_removes_arw_jpeg_and_sidecar() {
        let dir = temp_dir("delete-shot");
        fs::write(dir.join("AAAA.arw"), b"arw-bytes").unwrap();
        fs::write(dir.join("AAAA.jpg"), b"jpeg-bytes").unwrap();
        fs::write(dir.join("AAAA.xmp"), b"<x:xmpmeta></x:xmpmeta>").unwrap();
        let paths = &[dir.join("AAAA.arw").to_string_lossy().into_owned()];
        delete_paths(paths, &preview_delete(paths).unwrap()).unwrap();
        assert!(!dir.join("AAAA.arw").exists());
        assert!(!dir.join("AAAA.jpg").exists());
        assert!(!dir.join("AAAA.xmp").exists());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    }

    #[test]
    fn delete_requires_fresh_confirmation_if_a_file_becomes_a_folder() {
        let dir = temp_dir("delete-type");
        let target = dir.join("item");
        fs::write(&target, b"file").unwrap();
        let paths = [crate::folders::ui_path(&target)];
        let before = preview_delete(&paths).unwrap();
        assert!(!before[0].is_dir);
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        let child = target.join("child");
        fs::write(&child, b"child").unwrap();
        assert!(
            delete_paths(&paths, &before)
                .unwrap_err()
                .contains("changed")
        );
        assert!(child.exists());
        let after = preview_delete(&paths).unwrap();
        assert!(after[0].is_dir);
        delete_paths(&paths, &after).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn deleting_alternate_jpeg_leaves_the_rest_of_the_shot_alone() {
        let dir = temp_dir("delete-alternate");
        for name in ["DSC.ARW", "DSC.ARW.jpg", "DSC.jpg", "DSC.xmp"] {
            fs::write(dir.join(name), b"member").unwrap();
        }
        let paths = [crate::folders::ui_path(&dir.join("DSC.jpg"))];
        let plan = preview_delete(&paths).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].path, paths[0]);
        delete_paths(&paths, &plan).unwrap();
        assert!(!dir.join("DSC.jpg").exists());
        for name in ["DSC.ARW", "DSC.ARW.jpg", "DSC.xmp"] {
            assert!(dir.join(name).exists());
        }
    }
}
