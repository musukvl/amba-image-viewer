use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::folders::io_error_message;
use crate::operation_plan::*;
use crate::outcome::{Outcome, Status, matches_revision, revision};
use crate::photo_io::change;
mod move_guard;
#[cfg(test)]
mod rename_tests;
mod sidecars;
mod transfer;
use move_guard::MoveGuard;
#[cfg(test)]
use transfer::transfer_paths;
pub use transfer::{TransferError, TransferReview, TransferScope};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOpResult {
    pub outcomes: Vec<Outcome>,
    pub message: String,
    pub partial_failure: Option<String>,
}

fn same_path(left: &Path, right: &Path) -> bool {
    if crate::storage::is_onedrive(left) || crate::storage::is_onedrive(right) {
        return left == right;
    }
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

// A second directory entry can have the same inode (a hard link). Only
// stage a case change when both spellings resolve to the one stored name.
fn case_alias(from: &Path, to: &Path) -> bool {
    from.parent() == to.parent()
        && from.file_name().zip(to.file_name()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
        && same_file(from, to)
        && stored_file_name(from).is_some_and(|actual| {
            stored_file_name(to).as_ref() == Some(&actual)
        })
}

fn finish_case_rename(temp: &Path, from: &Path, to: &Path) -> Result<(), String> {
    if let Err(err) = change(|| publish_new(temp, to)) {
        let mut message = io_error_message(err, to);
        if change(|| publish_new(temp, from)).is_err() {
            message.push_str(&format!(
                " Could not restore {}. Recover the original from {}.",
                from.display(), temp.display()
            ));
        }
        return Err(message);
    }
    Ok(())
}

fn rename_on_disk(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    if case_alias(from, to) {
        let temp = unique_rename_temp(from);
        change(|| publish_new(from, &temp)).map_err(|err| io_error_message(err, from))?;
        finish_case_rename(&temp, from, to)?;
    } else {
        change(|| publish_new(from, to)).map_err(|err| io_error_message(err, to))?;
    }
    match stored_file_name(to) {
        Some(stored) if Some(OsStr::new(&stored)) == to.file_name() => Ok(()),
        _ => Err(format!("Could not verify the rename. Check {} and {}.", from.display(), to.display())),
    }
}

fn indexed_unit(path: &Path, dir: &crate::folder_cache::Directory) -> TransferUnit {
    // Membership is ordered primary first, followed by siblings. A rendering
    // or directly selected alternate is already its own primary.
    let mut members = crate::photoshot::operation_members(path, dir).into_iter();
    TransferUnit {
        primary: members.next().unwrap_or_else(|| path.to_owned()),
        extras: members.collect(),
    }
}

fn unit_for(path: &Path) -> TransferUnit {
    if let Some(dir) = path
        .parent()
        .and_then(|parent| crate::folder_cache::snapshot(parent, true).ok())
    {
        return indexed_unit(path, &dir);
    }
    TransferUnit {
        primary: path.to_owned(),
        extras: vec![],
    }
}

fn name_available(path: &Path) -> bool {
    // A dangling symlink still occupies a directory entry.
    matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

pub fn keep_both_path(dest: &Path) -> PathBuf {
    if name_available(dest) {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new(""));
    let original = dest.file_name().unwrap();
    let is_dir = dest.is_dir();
    for index in 1..10_000 {
        let candidate = parent.join(numbered_name_for(original, index, is_dir));
        if name_available(&candidate) {
            return candidate;
        }
    }
    dest.to_path_buf()
}

fn keep_both_primary_name(
    dest_dir: &Path,
    primary_name: &OsStr,
    extra_names_for_primary: impl Fn(&OsStr) -> Vec<OsString>,
    reserved: impl Fn(&OsStr) -> bool,
) -> Option<OsString> {
    let is_dir = dest_dir.join(primary_name).is_dir();
    for index in 0..10_000 {
        let candidate_name = numbered_name_for(primary_name, index, is_dir);
        let primary_dest = dest_dir.join(&candidate_name);
        let extra_busy = extra_names_for_primary(&candidate_name)
            .into_iter()
            .any(|extra_name| reserved(&extra_name) || !name_available(&dest_dir.join(extra_name)));
        if name_available(&primary_dest) && !extra_busy {
            return Some(candidate_name);
        }
    }
    None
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

// Transfer publications and rollbacks must never replace a file which
// appeared after the destination was checked.
fn publish_new(source: &Path, dest: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use windows::{
            Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
            core::HSTRING,
        };
        // Both NUL-terminated strings live until this synchronous call returns.
        unsafe {
            MoveFileExW(
                &HSTRING::from(source.as_os_str()),
                &HSTRING::from(dest.as_os_str()),
                MOVE_FILE_FLAGS(0),
            )
        }
        .map_err(|error| std::io::Error::from_raw_os_error(error.code().0 & 0xffff))
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, source, CWD, dest, RenameFlags::NOREPLACE).map_err(Into::into)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

fn copy_one(source: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(source) {
        return crate::onedrive::copy_to(source, dest);
    }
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
        #[cfg(windows)]
        {
            use windows::{Win32::Storage::FileSystem::CopyFileW, core::HSTRING};
            // Keep native copy behavior and fail if another writer won the name.
            unsafe {
                CopyFileW(
                    &HSTRING::from(source.as_os_str()),
                    &HSTRING::from(dest.as_os_str()),
                    true,
                )
            }
            .map_err(|e| {
                format!(
                    "Cannot copy {} to {}: {e}",
                    source.display(),
                    dest.display()
                )
            })?;
        }
        #[cfg(not(windows))]
        {
            let copy = || -> std::io::Result<()> {
                let mut input = fs::File::open(source)?;
                let mut output = fs::File::create_new(dest)?;
                std::io::copy(&mut input, &mut output)?;
                let permissions = input.metadata()?.permissions();
                if permissions != output.metadata()?.permissions() {
                    output.set_permissions(permissions)?;
                }
                Ok(())
            };
            copy().map_err(|err| io_error_message(err, dest))?;
        }
        preserve_modified(source, dest);
        Ok(())
    }
}

fn copy_dir(source: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir(dest).map_err(|err| io_error_message(err, dest))?;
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
    let source = canonical_key(source);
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
    expected: (&str, &str),
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) {
    if !crate::storage::can_replace(dest) {
        result.fail(
            "validate",
            "protected",
            "Cannot replace a protected location",
        );
        return;
    }
    if same_path(source, dest) || source_inside_dest(source, dest) {
        result.fail(
            "validate",
            "unsafeTarget",
            "Cannot replace a source or its ancestor",
        );
        return;
    }
    let (source_before, before) = expected;
    if !matches_revision(source, source_before) || !matches_revision(dest, before) {
        result.fail(
            "validate",
            "changed",
            "Replacement changed. Review it again.",
        );
        return;
    }
    let guard = if move_items {
        match MoveGuard::capture(source) {
            Ok(snapshot) => Some(snapshot),
            Err(e) => {
                result.fail("validate", "sourceUnavailable", e);
                return;
            }
        }
    } else {
        None
    };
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
    let rename = |a: &Path, b: &Path| change(|| publish_new(a, b));
    if let Err(e) = copy_one(source, &staged) {
        result.fail("stage", "copyFailed", e);
    } else if !matches_revision(source, source_before) || !matches_revision(dest, before) {
        result.fail("validate", "changed", "File changed during replacement");
    } else if let Err(e) = rename(dest, &old) {
        result.fail("backup", "renameFailed", e);
    } else {
        if !matches_revision(&old, before) {
            result.fail("publish", "changed", "Destination changed during backup");
        } else if let Err(e) = publish(&staged, dest) {
            result.fail("publish", "renameFailed", e);
        } else if let Err(e) = trash(&old) {
            result.fail("trash", "trashUnavailable", e);
            if rename(dest, &staged).is_err() {
                result.recovery_paths.push(crate::folders::ui_path(&old));
                let _ = dir.keep();
                return;
            }
        } else if let Some(guard) = guard {
            guard.finish(source, dest, result);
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

fn transfer_file(
    source: &Path,
    dest: &Path,
    moving: bool,
    replacing: Option<(&str, &str)>,
) -> Outcome {
    let step = if moving { "move" } else { "copy" };
    let mut result = Outcome::new(source, step).to(dest);
    if let Some(expected) = replacing {
        replace_path(
            source,
            dest,
            moving,
            &mut result,
            expected,
            |a, b| change(|| publish_new(a, b)),
            trash_existing,
        );
    } else if dest.symlink_metadata().is_ok() {
        result.fail(
            "validate",
            "changed",
            "Destination appeared during transfer",
        );
    } else if moving {
        if change(|| publish_new(source, dest)).is_err() {
            copy_then_remove(source, dest, &mut result, copy_one);
        }
    } else if let Err(e) = copy_one(source, dest) {
        result.fail(step, "transferFailed", e);
    }
    result
}

fn copy_then_remove(
    source: &Path,
    dest: &Path,
    result: &mut Outcome,
    copy: impl FnOnce(&Path, &Path) -> Result<(), String>,
) {
    let guard = match MoveGuard::capture(source) {
        Ok(snapshot) => snapshot,
        Err(e) => {
            result.fail("validate", "sourceUnavailable", e);
            return;
        }
    };
    if let Err(e) = copy(source, dest) {
        result.fail("copy", "copyFailed", e);
        if dest.exists() {
            result.recovery_paths.push(crate::folders::ui_path(dest));
        }
    } else {
        guard.finish(source, dest, result);
    }
}

fn folder_into_itself(source: &Path, dest_dir: &Path) -> bool {
    if !source.is_dir() {
        return false;
    }
    let source = canonical_key(source);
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
    let parent = path.parent().ok_or("Missing photo folder")?;
    let dir = crate::folder_cache::open_directory(parent, true)?;
    let name = path.file_name().ok_or("Missing photo name")?;
    let shot = dir.shot_for_member(&dir.canonical.join(name))
        .filter(|shot| shot.path.file_name() == Some(name))
        .ok_or("The photoshot changed. Select it again.")?;
    let mut moves = rename_members(shot, new_stem)?;
    let selected = moves.iter().map(|(from, _)| from.as_path()).collect();
    let sidecars = sidecars::SourceSidecars::new([dir.as_ref()], &selected);

    // Stage private copies of shared XMP files. A failed rename rolls these
    // back into the temporary directory, never over the original sidecar.
    let mut staging = None;
    let mut copies = Vec::new();
    for (i, (from, to)) in moves.iter_mut().enumerate() {
        if !sidecars.retains(from) || same_file(from, to) {
            continue;
        }
        if staging.is_none() {
            staging = Some(tempfile::tempdir_in(&dir.canonical)
                .map_err(|e| io_error_message(e, parent))?);
        }
        let copy = staging.as_ref().unwrap().path().join(i.to_string());
        copy_one(from, &copy)?;
        *from = copy;
        copies.push(i);
    }
    let mut changes = apply_renames(moves)?;
    for index in copies.into_iter().rev() {
        changes.remove(index);
    }
    Ok(changes)
}

fn apply_renames(moves: Vec<(PathBuf, PathBuf)>) -> Result<Vec<(String, String)>, String> {
    apply_renames_with(moves, rename_on_disk)
}

fn apply_renames_with(
    moves: Vec<(PathBuf, PathBuf)>,
    mut rename: impl FnMut(&Path, &Path) -> Result<(), String>,
) -> Result<Vec<(String, String)>, String> {
    let mut destinations = HashSet::new();
    for (from, to) in &moves {
        fs::symlink_metadata(from).map_err(|err| io_error_message(err, from))?;
        if !destinations.insert(to) || (from != to && !name_available(to) && !case_alias(from, to)) {
            return Err("Rename failed: name already exists".into());
        }
    }
    for (index, (from, to)) in moves.iter().enumerate() {
        if let Err(mut err) = rename(from, to) {
            for (original, renamed) in moves[..index].iter().rev() {
                if let Err(restore) = rename_on_disk(renamed, original) {
                    err.push_str(&format!(
                        " Could not restore {} from {}. {restore}",
                        original.display(), renamed.display()
                    ));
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

fn failures(outcomes: &[Outcome]) -> Option<String> {
    let messages: Vec<_> = outcomes.iter().filter_map(Outcome::details).collect();
    (!messages.is_empty()).then(|| messages.join("; "))
}

fn canonical_key(path: &Path) -> PathBuf {
    if crate::storage::is_onedrive(path) {
        return path.to_owned();
    }
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn independent_sources(sources: &[String]) -> Vec<String> {
    independent(
        sources
            .iter()
            .map(|source| {
                let path = crate::folders::decode_ui_path(source);
                (source.clone(), unit_for(&path))
            })
            .collect(),
    )
    .into_iter()
    .map(|(raw, _)| raw)
    .collect()
}

// Compare directory aliases consistently without conflating a link with its target.
fn entry_key(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => canonical_key(parent).join(name),
        _ => canonical_key(path),
    }
}

fn independent(units: Vec<(String, TransferUnit)>) -> Vec<(String, TransferUnit)> {
    if units.len() < 2 {
        return units;
    }
    let mut dirs = Vec::new();
    let mut covered = HashSet::new();
    for (source, unit) in &units {
        if crate::folders::entry_from_path(&unit.primary).is_ok_and(|entry| entry.is_dir) {
            dirs.push(entry_key(&unit.primary));
        }
        let selected = entry_key(&crate::folders::decode_ui_path(source));
        for extra in &unit.extras {
            let key = entry_key(extra);
            if key != selected {
                covered.insert(key);
            }
        }
    }
    let mut seen = HashSet::new();
    units
        .into_iter()
        .filter(|(source, unit)| {
            let primary = entry_key(&unit.primary);
            if dirs.iter().any(|d| *d != primary && primary.starts_with(d)) {
                return false;
            }
            if !covered.is_empty()
                && covered.contains(&entry_key(&crate::folders::decode_ui_path(source)))
            {
                return false;
            }
            seen.insert(primary)
        })
        .collect()
}

#[cfg(test)]
fn copy_paths(
    sources: &[String],
    dest_dir: &Path,
    conflict: ConflictChoice,
) -> Result<FileOpResult, String> {
    transfer_paths(sources, dest_dir, conflict, false)
}

#[cfg(test)]
fn move_paths(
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

enum SelectionPurpose {
    Copy,
    Cut,
    Delete,
}

// Expand logical items to physical files for the clipboard and deletion confirmation.
// Never rediscover members while deleting them, since removing the primary can change grouping.
fn selection_files(
    paths: &[String],
    purpose: SelectionPurpose,
) -> Result<Vec<(PathBuf, fs::FileType)>, String> {
    let sources = transfer::source_units(paths)?;
    let members = selection_members(sources.units, |path| {
        matches!(purpose, SelectionPurpose::Delete) && sources.sidecars.retains(path)
    });
    members
        .into_iter()
        .map(|path| {
            // Explorer and Nautilus can only move the whole list. Amba can copy a shared XMP
            // while moving its photo, leaving the other readers intact.
            if matches!(purpose, SelectionPurpose::Cut) && sources.sidecars.retains(&path) {
                return Err("Shared sidecars require a move within Amba".into());
            }
            let info = fs::symlink_metadata(&path).map_err(|err| io_error_message(err, &path))?;
            Ok((path, info.file_type()))
        })
        .collect()
}

pub fn clipboard_paths(paths: &[String], cut: bool) -> Result<Vec<PathBuf>, String> {
    let purpose = if cut {
        SelectionPurpose::Cut
    } else {
        SelectionPurpose::Copy
    };
    let files = selection_files(paths, purpose)?;
    // arboard resolves symlinks and cannot round-trip non-UTF8 file URLs.
    if files.is_empty()
        || files.iter().any(|(path, kind)| {
            !path.is_absolute()
                || kind.is_symlink()
                || path.to_str().is_none()
                || (cut && !crate::storage::can_replace(path))
        })
    {
        return Err("Selection requires the internal clipboard".into());
    }
    Ok(files.into_iter().map(|(path, _)| path).collect())
}

#[cfg(test)]
pub fn selection_paths(paths: &[String]) -> Result<Vec<String>, String> {
    Ok(clipboard_paths(paths, false)?
        .iter()
        .map(|path| crate::folders::ui_path(path))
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
    selection_files(paths, SelectionPurpose::Delete)?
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
    require_confirmation(plan.iter().map(|(_, _, target)| target), confirmed)?;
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

    #[test]
    fn changed_second_conflict_cancels_the_whole_review_before_writes() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let sources = ["A.jpg", "B.jpg"].map(|name| {
            let path = src.path().join(name);
            fs::write(&path, "new").unwrap();
            fs::write(dst.path().join(name), "old").unwrap();
            crate::folders::ui_path(&path)
        });
        let plan = TransferScope::Photos.plan(&sources, dst.path()).unwrap();
        assert!(plan.iter().all(|p| p.conflict));
        fs::write(dst.path().join("B.jpg"), "unreviewed").unwrap();
        let err = TransferScope::Photos.execute(
            &sources,
            dst.path(),
            &plan,
            &[ConflictChoice::Replace; 2],
            true,
        )
        .unwrap_err();
        assert!(matches!(err, TransferError::ReviewChanged));
        assert_eq!(fs::read(dst.path().join("A.jpg")).unwrap(), b"old");
        assert_eq!(fs::read(dst.path().join("B.jpg")).unwrap(), b"unreviewed");
        assert!(src.path().join("A.jpg").exists());
    }

    #[test]
    fn changes_to_absent_targets_or_shot_members_require_fresh_decisions() {
        for (in_source, name) in [
            (false, "A.jpg"),
            (false, "A.xmp"),
            (true, "A.ARW.jpg"),
            (true, "A.ARW"),
        ] {
            let src = tempfile::tempdir().unwrap();
            let dst = tempfile::tempdir().unwrap();
            let raw = src.path().join("A.ARW");
            fs::write(&raw, "source").unwrap();
            fs::write(src.path().join("A.jpg"), "camera").unwrap();
            fs::write(dst.path().join("A.ARW"), "old").unwrap();
            let sources = [crate::folders::ui_path(&raw)];
            let plan = TransferScope::Photos.plan(&sources, dst.path()).unwrap();
            let edited = if in_source { src.path() } else { dst.path() }.join(name);
            fs::write(&edited, "external edit").unwrap();
            assert!(
                TransferScope::Photos.execute(
                    &sources,
                    dst.path(),
                    &plan,
                    &[ConflictChoice::Replace],
                    true
                )
                .is_err(),
                "{name}"
            );
            assert_eq!(fs::read(edited).unwrap(), b"external edit");
            assert_eq!(fs::read(dst.path().join("A.ARW")).unwrap(), b"old");
        }
    }

    #[test]
    fn replacement_rechecks_nested_file_edits_before_copy_or_move() {
        for moving in [true, false] {
            for edit_source in [true, false] {
                let src = tempfile::tempdir().unwrap();
                let dst = tempfile::tempdir().unwrap();
                for dir in [src.path(), dst.path()] {
                    fs::create_dir_all(dir.join("set/sub")).unwrap();
                    fs::write(dir.join("set/sub/photo"), "old").unwrap();
                }
                let paths = [crate::folders::ui_path(&src.path().join("set"))];
                let plan = TransferScope::Photos.plan(&paths, dst.path()).unwrap();
                let dir = if edit_source { src.path() } else { dst.path() };
                let file = dir.join("set/sub/photo");
                fs::write(&file, "edited in place").unwrap();
                let result = TransferScope::Photos.execute(
                    &paths, dst.path(), &plan, &[ConflictChoice::Replace], moving,
                );
                assert!(matches!(result, Err(TransferError::ReviewChanged)));
                assert_eq!(fs::read(file).unwrap(), b"edited in place");
                assert!(src.path().join("set/sub/photo").exists());
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn replacement_stamp_survives_backup_rename_and_ignores_symlink_targets() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("folder");
        let backup = root.path().join("previous");
        let outside = root.path().join("outside");
        fs::create_dir(&dir).unwrap();
        fs::write(&outside, "external").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
        fs::write(dir.join("child"), "initial").unwrap();
        let stamp = crate::outcome::replacement_revision(&dir).unwrap();
        fs::write(&outside, "new contents").unwrap();
        fs::rename(dir, &backup).unwrap();
        assert!(matches_revision(&backup, &stamp));
        fs::write(backup.join("child"), "changed during staging").unwrap();
        assert!(!matches_revision(&backup, &stamp));
    }

    #[test]
    fn removed_companion_invalidates_an_approved_replacement() {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let shot = source.path().join("A.ARW");
        fs::write(&shot, "incoming").unwrap();
        fs::write(dest.path().join("A.ARW"), "before").unwrap();
        let xmp = dest.path().join("A.xmp");
        fs::write(&xmp, "old").unwrap();
        let paths = [crate::folders::ui_path(&shot)];
        let review = TransferScope::Photos.plan(&paths, dest.path()).unwrap();
        fs::remove_file(xmp).unwrap();
        assert!(
            TransferScope::Photos.execute(
                &paths,
                dest.path(),
                &review,
                &[ConflictChoice::Replace],
                true
            )
            .is_err()
        );
        assert_eq!(fs::read(dest.path().join("A.ARW")).unwrap(), b"before");
        assert!(shot.exists());
    }

    #[cfg(windows)]
    #[test]
    fn locked_second_member_preserves_first_outcome() {
        use std::os::windows::fs::OpenOptionsExt;
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let sources = ["a.jpg", "b.jpg"].map(|name| {
            let path = src.path().join(name);
            fs::write(&path, "image").unwrap();
            crate::folders::ui_path(&path)
        });
        let plan = TransferScope::Photos.plan(&sources, dst.path()).unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(src.path().join("b.jpg"))
            .unwrap();
        let result = TransferScope::Photos.execute(
            &sources,
            dst.path(),
            &plan,
            &[ConflictChoice::KeepBoth; 2],
            false,
        )
        .unwrap();
        assert_eq!(result.outcomes[0].status, Status::Completed);
        assert_eq!(result.outcomes[1].status, Status::Failed);
        drop(lock);
        assert_eq!(fs::read(dst.path().join("a.jpg")).unwrap(), b"image");
        assert_eq!(fs::read(src.path().join("b.jpg")).unwrap(), b"image");
    }

    #[test]
    fn batch_scans_each_directory_once_per_phase() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let sources: Vec<_> = (0..20)
            .map(|i| {
                let path = src.path().join(format!("{i}.jpg"));
                fs::write(&path, "image").unwrap();
                crate::folders::ui_path(&path)
            })
            .collect();
        crate::folders::LISTINGS.with(|n| n.set(0));
        let plan = TransferScope::Photos.plan(&sources, dst.path()).unwrap();
        let result = TransferScope::Photos.execute(
            &sources,
            dst.path(),
            &plan,
            &[ConflictChoice::KeepBoth; 20],
            false,
        )
        .unwrap();
        assert_eq!(result.outcomes.len(), 20);
        assert!(result.partial_failure.is_none());
        assert_eq!(crate::folders::LISTINGS.with(|n| n.get()), 4);
    }

    #[test]
    fn fallback_move_preserves_changed_source_or_incomplete_copy() {
        for case in ["edit", "truncate", "interrupt", "new child"] {
            let root = tempfile::tempdir().unwrap();
            let src = root.path().join("source");
            let dst = root.path().join("target");
            fs::create_dir(&src).unwrap();
            fs::write(src.join("image.jpg"), "original").unwrap();
            let mut outcome = Outcome::new(&src, "move").to(&dst);
            copy_then_remove(&src, &dst, &mut outcome, |a, b| {
                copy_one(a, b)?;
                match case {
                    "edit" => fs::write(a.join("image.jpg"), "external edit").unwrap(),
                    "truncate" => fs::write(b.join("image.jpg"), "bad").unwrap(),
                    "interrupt" => return Err("disconnected".into()),
                    _ => fs::write(a.join("new"), "late arrival").unwrap(),
                }
                Ok(())
            });
            assert_eq!(outcome.status, Status::Failed, "{case}");
            assert!(
                outcome
                    .recovery_paths
                    .contains(&crate::folders::ui_path(&dst))
            );
            if case == "new child" {
                assert_eq!(fs::read(src.join("new")).unwrap(), b"late arrival");
            } else {
                assert_eq!(
                    fs::read_to_string(src.join("image.jpg")).unwrap(),
                    if case == "edit" {
                        "external edit"
                    } else {
                        "original"
                    }
                );
            }
        }
    }

    #[test]
    fn copy_never_truncates_a_late_destination() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("source");
        let dst = root.path().join("target");
        fs::write(&src, "new").unwrap();
        fs::write(&dst, "late arrival").unwrap();
        assert!(copy_one(&src, &dst).is_err());
        assert!(publish_new(&src, &dst).is_err());
        assert_eq!(fs::read(&src).unwrap(), b"new");
        assert_eq!(fs::read(&dst).unwrap(), b"late arrival");
    }

    #[test]
    fn replacing_an_existing_raw_companion_keeps_the_shot_and_new_jpeg() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        for name in ["A.ARW", "A.jpg", "A.xmp"] {
            fs::write(dst.path().join(name), b"old").unwrap();
        }
        let jpg = src.path().join("A.jpg");
        fs::write(&jpg, b"new").unwrap();
        let result = copy_paths(
            &[crate::folders::ui_path(&jpg)],
            dst.path(),
            ConflictChoice::Replace,
        )
        .unwrap();
        assert!(result.partial_failure.is_none());
        assert_eq!(fs::read(dst.path().join("A.jpg")).unwrap(), b"new");
        assert_eq!(fs::read(dst.path().join("A.xmp")).unwrap(), b"old");
        assert_eq!(fs::read(dst.path().join("A.ARW")).unwrap(), b"old");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn non_utf8_shot_copy_keep_both_and_rename_use_native_paths() {
        use std::os::unix::ffi::OsStrExt;
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let raw = src.path().join(OsStr::from_bytes(b"\xff.ARW"));
        let jpg = src.path().join(OsStr::from_bytes(b"\xff.ARW.jpg"));
        fs::write(&raw, b"raw").unwrap();
        fs::write(&jpg, b"jpg").unwrap();
        for _ in 0..2 {
            let result = copy_paths(
                &[crate::folders::ui_path(&raw)],
                dst.path(),
                ConflictChoice::KeepBoth,
            )
            .unwrap();
            assert!(result.partial_failure.is_none());
        }
        assert_eq!(
            fs::read(dst.path().join(OsStr::from_bytes(b"\xff (1).ARW.jpg"))).unwrap(),
            b"jpg"
        );
        rename_target(&raw, "New", "shot").unwrap();
        assert_eq!(fs::read(src.path().join("New.ARW.jpg")).unwrap(), b"jpg");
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
                (&revision(&src), &revision(&dst)),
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
        let source = dir.join("photo.jpg");
        File::create(&source).unwrap();
        File::create(dir.join("photo.jpg.xmp")).unwrap();
        rename_target(&source, "Photo", "shot").unwrap();
        assert_eq!(listed_name(&dir, "photo.jpg"), "Photo.jpg");
        assert_eq!(listed_name(&dir, "photo.jpg.xmp"), "Photo.jpg.xmp");
    }

    #[test]
    fn rename_to_the_same_name_keeps_the_file() {
        let (_dir_root, dir) = crate::test_dir();
        let source = dir.join("photo.jpg");
        File::create(&source).unwrap();
        rename_target(&source, "photo.jpg", "file").unwrap();
        assert_eq!(listed_name(&dir, "photo.jpg"), "photo.jpg");
        assert!(source.exists());
    }

    #[test]
    fn rename_conflict_is_rejected() {
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_skip_src_root, skip_src) = crate::test_dir();
        let (_skip_dest_root, skip_dest) = crate::test_dir();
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

        let (_replace_src_root, replace_src) = crate::test_dir();
        let (_replace_dest_root, replace_dest) = crate::test_dir();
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

        let (_keep_src_root, keep_src) = crate::test_dir();
        let (_keep_dest_root, keep_dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
        write_pair(&src, "photo.jpg", "photo.jpg.xmp", b"jpeg", b"xmp");
        fs::write(dest.join("photo.jpg.xmp"), b"existing-xmp").unwrap();
        let conflicts = TransferScope::Photos.plan(
            &[src.join("photo.jpg").to_string_lossy().into_owned()],
            &dest,
        )
        .unwrap();
        assert_eq!(
            conflicts
                .into_iter()
                .filter(|item| item.conflict)
                .map(|item| item.source)
                .collect::<Vec<_>>(),
            vec![src.join("photo.jpg").to_string_lossy().into_owned()]
        );
    }

    #[test]
    fn shared_sidecar_is_transferred_once_in_either_order() {
        for moving in [false, true] {
            for names in [["a.jpg", "a.jpeg"], ["a.jpeg", "a.jpg"]] {
                let src = tempfile::tempdir().unwrap();
                let dst = tempfile::tempdir().unwrap();
                let paths = names.map(|name| {
                    let path = src.path().join(name);
                    fs::write(&path, name).unwrap();
                    crate::folders::ui_path(&path)
                });
                fs::write(src.path().join("a.xmp"), "rating").unwrap();
                assert_eq!(preview_delete(&paths).unwrap().len(), 3);
                let result = transfer_paths(&paths, dst.path(), ConflictChoice::KeepBoth, moving).unwrap();
                assert!(result.partial_failure.is_none());
                assert_eq!(result.outcomes.len(), 3);
                for name in ["a.jpg", "a.jpeg", "a.xmp"] {
                    assert!(dst.path().join(name).exists());
                    assert_eq!(src.path().join(name).exists(), !moving);
                }
            }
        }
    }

    #[test]
    #[cfg(unix)]
    fn shared_sidecar_selection_through_a_directory_alias() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("photos");
        let alias = root.path().join("alias");
        fs::create_dir(&source).unwrap();
        std::os::unix::fs::symlink(&source, &alias).unwrap();
        for name in ["a.jpg", "a.jpeg", "a.xmp"] {
            fs::write(source.join(name), name).unwrap();
        }
        let paths = ["a.jpg", "a.jpeg"].map(|name| crate::folders::ui_path(&alias.join(name)));
        for single in &paths {
            assert_eq!(preview_delete(std::slice::from_ref(single)).unwrap().len(), 1);
        }
        let all = preview_delete(&paths).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().filter(|item| item.path.ends_with("a.xmp")).count(), 1);
    }

    #[test]
    fn clipboard_cut_requires_all_readers_of_a_shared_sidecar() {
        let (_root, dir) = crate::test_dir();
        for name in ["a.jpg", "a.jpeg", "a.xmp"] {
            fs::write(dir.join(name), name).unwrap();
        }
        let paths = ["a.jpg", "a.jpeg"].map(|name| crate::folders::ui_path(&dir.join(name)));
        assert!(clipboard_paths(&paths[..1], true).is_err());
        assert_eq!(clipboard_paths(&paths[..1], false).unwrap().len(), 2);
        assert_eq!(clipboard_paths(&paths, true).unwrap().len(), 3);
    }

    #[test]
    fn shared_sidecar_survives_partial_move_and_delete_preview() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "a.jpeg", "a.xmp"] {
            fs::write(src.path().join(name), name).unwrap();
        }
        let paths = [crate::folders::ui_path(&src.path().join("a.jpg"))];
        assert!(clipboard_paths(&paths, true).is_err());
        assert_eq!(clipboard_paths(&paths, false).unwrap().len(), 2);
        assert_eq!(preview_delete(&paths).unwrap().len(), 1);
        let result = move_paths(&paths, dst.path(), ConflictChoice::KeepBoth).unwrap();
        assert!(result.partial_failure.is_none());
        assert_eq!(result.outcomes[1].step, "copy");
        for dir in [src.path(), dst.path()] {
            assert_eq!(fs::read(dir.join("a.xmp")).unwrap(), b"a.xmp");
        }
    }

    #[test]
    fn plan_a_cut_of_a_shot_and_its_alternate_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<_> = ["A.jpg", "A.ARW", "A.ARW.jpg", "A.xmp"]
            .iter()
            .map(|name| {
                let path = dir.path().join(name);
                fs::write(&path, name).unwrap();
                crate::folders::ui_path(&path)
            })
            .collect();
        assert_eq!(
            transfer::source_paths(&paths).unwrap(),
            vec![paths[1].clone()]
        );
        assert_eq!(transfer::source_paths(&paths[..1]).unwrap(), paths[..1]);
    }

    #[test]
    fn clipboard_round_trip_duplicates_a_photoshot_once_in_place() {
        let (_dir_root, dir) = crate::test_dir();
        let raw = dir.join("shot.ARW");
        write_pair(&dir, "shot.jpg", "shot.xmp", b"jpeg", b"xmp");
        fs::write(&raw, b"raw").unwrap();
        let selected = vec![crate::folders::ui_path(&raw)];
        let files = selection_paths(&selected).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(clipboard_paths(&selected, true).unwrap().len(), 3);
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_src_root, src) = crate::test_dir();
        let (_dest_root, dest) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
        write_pair(&dir, "photo.jpg", "photo.jpg.xmp", b"jpeg", b"xmp");
        let paths = &[dir.join("photo.jpg").to_string_lossy().into_owned()];
        delete_paths(paths, &preview_delete(paths).unwrap()).unwrap();
        assert!(!dir.join("photo.jpg").exists());
        assert!(!dir.join("photo.jpg.xmp").exists());
    }

    #[test]
    fn transferring_a_raw_includes_its_jpeg_and_sidecar() {
        for moving in [false, true] {
            let src = tempfile::tempdir().unwrap();
            let dest = tempfile::tempdir().unwrap();
            let members = ["a.arw", "a.jpg", "a.xmp"];
            for name in members {
                fs::write(src.path().join(name), name).unwrap();
            }
            let paths = [crate::folders::ui_path(&src.path().join("a.arw"))];
            let result = transfer_paths(&paths, dest.path(), ConflictChoice::KeepBoth, moving).unwrap();
            assert!(result.partial_failure.is_none());
            for name in members {
                assert_eq!(fs::read_to_string(dest.path().join(name)).unwrap(), name);
                assert_eq!(src.path().join(name).exists(), !moving);
            }
        }
    }

    #[test]
    fn renaming_processed_jpeg_without_raw_preserves_shared_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for name in ["a.jpg", "a.ARW.jpg"] {
            fs::write(dir.join(name), include_bytes!("../../scripts/fixtures/alpha.jpg")).unwrap();
        }
        let metadata = include_bytes!("../../scripts/fixtures/alpha.xmp");
        fs::write(dir.join("a.xmp"), metadata).unwrap();
        let mut entries = crate::folders::list_directory(dir, true).unwrap();
        for _ in 0..2 {
            entries.reverse();
            let (shots, _, _) = crate::photoshot::project(&entries);
            assert_eq!(shots[0].name, "a.ARW.jpg");
        }
        let original = dir.join("a.ARW.jpg");
        fs::write(dir.join("b.xmp"), "occupied").unwrap();
        assert!(rename_target(&original, "b", "shot").is_err());
        assert_eq!(fs::read(dir.join("b.xmp")).unwrap(), b"occupied");
        assert!(original.exists());
        fs::remove_file(dir.join("b.xmp")).unwrap();
        let changes = rename_target(&original, "b", "shot").unwrap();
        assert_eq!(changes.len(), 1);
        for name in ["a.jpg", "b.ARW.jpg"] {
            let info = crate::metadata::read_metadata(&dir.join(name)).unwrap();
            assert_eq!(info.rating.as_deref(), Some("4"));
            assert_eq!((info.latitude, info.longitude), (Some(30.), Some(40.)));
        }
        assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
    }

    #[test]
    fn rename_shot_preserves_all_suffixes_and_leaves_other_renderings_alone() {
        let (_dir_root, dir) = crate::test_dir();
        let suffixes = [".ARW", ".ARW.jpg", ".JPG", ".xmp", ".ARW.xmp", ".md", ".edit.small.JPG"];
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
    fn delete_plan_deduplicates_and_requires_reconfirmation_when_members_change() {
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
