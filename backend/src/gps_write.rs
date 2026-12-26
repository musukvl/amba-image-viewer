#[cfg(test)]
use crate::gps_codec::EMPTY_XMP;
use crate::gps_codec::{updated_jpeg, updated_xmp};
use std::{fs, io, path::Path};

use crate::folders::{self, is_jpeg_path};
use crate::outcome::{Outcome, Review, Status};
use crate::photoshot;

// Windows SMB can report a brief sharing violation as access denied. Only retry
// the failed operation, never replay a whole shot or a partially written stream.
fn retry_io<T>(mut operation: impl FnMut(usize) -> io::Result<T>) -> io::Result<T> {
    let delays = [60, 120, 240, 480, 800];
    for (attempt, delay) in delays.into_iter().enumerate() {
        match operation(attempt) {
            Err(err) if cfg!(windows) && matches!(err.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    operation(delays.len())
}

pub fn write_jpeg_gps(path: &Path, latitude: f64, longitude: f64) -> Result<(), String> {
    if !is_jpeg_path(path) {
        return Err(format!("{} is not a JPEG", path.display()));
    }
    let jpeg = retry_io(|_| crate::photo_io::bytes(path))
        .map_err(|err| format!("Could not read JPEG: {err}"))?;
    let out = updated_jpeg(&jpeg, latitude, longitude)?;
    replace_file(path, &out, Some(&jpeg))
}

// Stage beside the destination so a failed write cannot truncate an original.
fn replace_file(path: &Path, bytes: &[u8], original: Option<&[u8]>) -> Result<(), String> {
    use std::io::Write;
    if original == Some(bytes) {
        return Ok(());
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut tmp = retry_io(|_| tempfile::NamedTempFile::new_in(parent)).map_err(|err| {
        format!(
            "Could not create a temporary file in {}: {err}",
            parent.display()
        )
    })?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|err| format!("Could not write temporary file: {err}"))?;
    #[cfg(windows)]
    let mut hidden = false;
    if original.is_some() {
        let metadata = retry_io(|_| fs::symlink_metadata(path))
            .map_err(|err| format!("Could not check file attributes: {err}"))?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err("Cannot update a read-only file or link".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            hidden = metadata.file_attributes()
                & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN.0
                != 0;
        }
        #[cfg(unix)]
        // GVfs SMB reports a fixed mode and rejects even a no-op chmod.
        if tmp
            .as_file()
            .metadata()
            .map_err(|e| e.to_string())?
            .permissions()
            != metadata.permissions()
        {
            tmp.as_file()
                .set_permissions(metadata.permissions())
                .map_err(|err| format!("Could not preserve file permissions: {err}"))?;
        }
    }
    // Close the write handle before asking the server to rename the staged file.
    // A failed persist returns ownership of the same temporary path for retry.
    let mut staged = Some(tmp.into_temp_path());
    retry_io(|_| {
        if let Some(before) = original {
            if crate::photo_io::bytes(path)? != before {
                return Err(io::Error::other(
                    "File changed during save. Review it and try again.",
                ));
            }
        }
        #[cfg(windows)]
        if hidden {
            // TempPath::persist resets all attributes to NORMAL on Windows.
            // Set the hidden bit before publication so a failed rename is retryable.
            use windows::{
                Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW},
                core::HSTRING,
            };
            let temp = staged.as_mut().unwrap();
            let name = HSTRING::from(temp.as_os_str());
            // The NUL-terminated path stays alive for the synchronous call.
            unsafe { SetFileAttributesW(&name, FILE_ATTRIBUTE_HIDDEN) }
                .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
            crate::photo_io::change(|| fs::rename(&*temp, path))?;
            temp.disable_cleanup(true);
            return Ok(());
        }
        let temp = staged
            .take()
            .expect("failed persist returns its temporary path");
        let result = crate::photo_io::change(|| {
            if original.is_some() {
                temp.persist(path)
            } else {
                temp.persist_noclobber(path)
            }
        });
        result.map_err(|err| {
            staged = Some(err.path);
            err.error
        })
    })
    .map_err(|err| {
        format!(
            "Could not {} file: {err}",
            if original.is_some() {
                "replace"
            } else {
                "create"
            }
        )
    })
}

fn xmp_targets(
    shot: &photoshot::Photoshot,
) -> (
    std::path::PathBuf,
    Option<&photoshot::ShotMember>,
    Option<&photoshot::ShotMember>,
) {
    let name = photoshot::xmp_name(shot.path.file_stem().unwrap());
    let canonical = shot
        .sidecars
        .iter()
        .find(|m| m.path.file_name().unwrap().eq_ignore_ascii_case(&name));
    let legacy = shot
        .sidecars
        .iter()
        .find(|m| !m.path.file_name().unwrap().eq_ignore_ascii_case(&name));
    let path = canonical
        .map(|m| m.path.clone())
        .unwrap_or_else(|| shot.path.with_file_name(name));
    (path, canonical, legacy)
}

fn write_xmp(
    path: &Path,
    source: Option<&Path>,
    latitude: f64,
    longitude: f64,
) -> Result<(), String> {
    let xml = match source {
        Some(file) => retry_io(|_| crate::photo_io::text(file))
            .map_err(|err| format!("{}: Could not read XMP: {err}", file.display()))?,
        None => String::new(),
    };
    let updated = updated_xmp(&xml, latitude, longitude)?;
    replace_file(
        path,
        &updated,
        (source == Some(path)).then_some(xml.as_bytes()),
    )
}

fn migrate_legacy(old: &Path, backup: bool, result: &mut Outcome) -> Result<(), String> {
    let contents = crate::photo_io::bytes(old).map_err(|e| e.to_string())?;
    if backup {
        let mut n = 0;
        loop {
            let mut name = old.as_os_str().to_owned();
            name.push(if n == 0 {
                ".bak".into()
            } else {
                format!(".{n}.bak")
            });
            let path = Path::new(&name);
            if !path.try_exists().map_err(|e| e.to_string())? {
                replace_file(path, &contents, None)?;
                result.recovery_paths.push(folders::ui_path(path));
                break;
            }
            n += 1;
        }
    }
    if crate::photo_io::bytes(old).map_err(|e| e.to_string())? != contents {
        return Err("File changed during save".into());
    }
    crate::photo_io::change(|| fs::remove_file(old)).map_err(|e| e.to_string())
}

type Targets = std::collections::BTreeMap<std::path::PathBuf, Option<photoshot::Photoshot>>;

fn position_targets(paths: &[String], revalidate: bool) -> Result<Targets, String> {
    let mut errors = Vec::new();
    let mut targets = std::collections::BTreeMap::new();
    // Opening the map can reuse the hidden-inclusive listing. Always enumerate
    // again before saving, even if an SMB directory timestamp hasn't changed.
    let mut directories = std::collections::HashMap::new();
    for raw in paths {
        let path = folders::decode_ui_path(raw);
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            errors.push(format!("{raw}: Select a photo to set its position"));
            continue;
        };
        let directory = directories.entry(parent.to_path_buf()).or_insert_with(|| {
            if revalidate {
                crate::folder_cache::open_directory(parent, true)
            } else {
                crate::folder_cache::snapshot(parent, true)
            }
        });
        let directory = match directory {
            Ok(directory) => directory,
            Err(err) => {
                errors.push(format!("{raw}: {err}"));
                continue;
            }
        };
        match directory.shot_for_member(&directory.canonical.join(name)) {
            Some(shot) if shot.arw.is_some() && !shot.is_rendering(&path) => {
                targets
                    .entry(shot.path.clone())
                    .or_insert_with(|| Some(shot.clone()));
            }
            _ if is_jpeg_path(&path) => {
                targets.insert(path, None);
            }
            _ => errors.push(format!("{raw}: Select a photo to set its position")),
        }
    }
    if errors.is_empty() {
        Ok(targets)
    } else {
        Err(errors.join("; "))
    }
}

#[derive(Debug, serde::Serialize)]
pub struct SaveResult {
    pub outcomes: Vec<Outcome>,
    pub reviewed: Vec<Review>,
}

enum Edit {
    Xmp(Option<std::path::PathBuf>),
    Legacy(bool),
    Jpeg,
}

fn edits(targets: Targets) -> Vec<Vec<(std::path::PathBuf, Edit)>> {
    targets
        .into_iter()
        .map(|(path, shot)| {
            let Some(shot) = shot else {
                return vec![(path, Edit::Jpeg)];
            };
            let (xmp, canonical, legacy) = xmp_targets(&shot);
            let source = canonical.or(legacy).map(|m| m.path.clone());
            let mut group = vec![(xmp, Edit::Xmp(source))];
            if let Some(old) = legacy {
                group.push((
                    old.path.clone(),
                    Edit::Legacy(canonical.is_some_and(|c| {
                        match (
                            crate::photo_io::bytes(&c.path),
                            crate::photo_io::bytes(&old.path),
                        ) {
                            (Ok(a), Ok(b)) => a != b,
                            _ => true,
                        }
                    })),
                ));
            }
            group.extend(shot.jpegs.into_iter().map(|jpeg| (jpeg.path, Edit::Jpeg)));
            group
        })
        .collect()
}

pub fn preview_positions(paths: &[String]) -> Result<Vec<Review>, String> {
    Ok(edits(position_targets(paths, false)?)
        .into_iter()
        .flatten()
        .map(|(path, _)| Review::new(&path))
        .collect())
}

pub fn save_positions(
    paths: &[String],
    latitude: f64,
    longitude: f64,
    reviewed: &[Review],
    retry: Option<&[String]>,
) -> Result<SaveResult, String> {
    if !(-90.0..=90.0).contains(&latitude)
        || !(-180.0..=180.0).contains(&longitude)
        || paths.is_empty()
    {
        return Err("Position or selection is invalid".into());
    }
    static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = SAVING.lock().map_err(|_| "Could not lock GPS writer")?;
    let groups = edits(position_targets(paths, true)?);
    let current: Vec<_> = groups
        .iter()
        .flatten()
        .map(|(path, _)| Review::new(path))
        .collect();
    if current != reviewed {
        return Err("Files changed. Reopen Set position and review the files again.".into());
    }
    let mut outcomes = Vec::new();
    let mut next = Vec::new();
    let mut checks = reviewed.iter();
    for group in groups {
        let mut blocked = false;
        for (path, edit) in group {
            let check = checks.next().unwrap();
            if retry.is_some_and(|paths| !paths.contains(&check.path)) {
                next.push(check.clone());
                continue;
            }
            let step = match edit {
                Edit::Xmp(_) => "writeXmp",
                Edit::Legacy(_) => "migrateLegacy",
                Edit::Jpeg => "writeJpeg",
            };
            let mut outcome = Outcome::new(&path, step);
            if blocked {
                outcome.fail(step, "dependencyFailed", "Sidecar save failed");
            } else if Review::new(&path) != *check {
                outcome.fail(step, "changed", "File changed during save");
            } else {
                let result = match &edit {
                    Edit::Xmp(source) => write_xmp(&path, source.as_deref(), latitude, longitude),
                    Edit::Legacy(backup) => migrate_legacy(&path, *backup, &mut outcome),
                    Edit::Jpeg => write_jpeg_gps(&path, latitude, longitude),
                };
                if let Err(e) = result {
                    outcome.fail(step, "writeFailed", e);
                }
            }
            if outcome.status == Status::Failed {
                next.push(check.clone());
                blocked |= !matches!(edit, Edit::Jpeg);
            } else {
                if !matches!(edit, Edit::Legacy(_)) {
                    next.push(Review::new(&path));
                }
                crate::folder_cache::invalidate(&path);
            }
            outcomes.push(outcome);
        }
    }
    Ok(SaveResult {
        outcomes,
        reviewed: next,
    })
}

#[cfg(test)]
fn set_photo_positions(paths: &[String], latitude: f64, longitude: f64) -> Result<String, String> {
    let count = position_targets(paths, true)?.len();
    let result = save_positions(paths, latitude, longitude, &preview_positions(paths)?, None)?;
    let errors: Vec<_> = result
        .outcomes
        .iter()
        .filter(|o| o.code != Some("dependencyFailed"))
        .filter_map(Outcome::details)
        .collect();
    if errors.is_empty() {
        Ok(format!("Set position for {count} photo"))
    } else {
        Err(format!("Could not write position: {}", errors.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-gps-write-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn jpeg(path: &Path) {
        image::RgbImage::from_pixel(12, 8, image::Rgb([10, 20, 30]))
            .save(path)
            .unwrap();
    }

    fn assert_gps(path: &Path, latitude: f64, longitude: f64) {
        let meta = metadata::read_metadata(path).unwrap();
        assert!((meta.latitude.unwrap() - latitude).abs() < 1e-6);
        assert!((meta.longitude.unwrap() - longitude).abs() < 1e-6);
    }

    #[test]
    fn existing_sidecar_is_never_overwritten_during_create() {
        let dir = temp_dir("create-conflict");
        let file = dir.join("A.xmp");
        fs::write(&file, "other edits").unwrap();
        assert!(replace_file(&file, b"new", None).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"other edits");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn short_sharing_violation_retries_the_staged_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("brief-lock");
        let file = dir.join("A.xmp");
        fs::write(&file, "before").unwrap();
        let reader = fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(reader);
        });
        replace_file(&file, b"after", Some(b"before")).unwrap();
        release.join().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"after");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn retry_does_not_replace_another_editors_changes() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("changed-during-lock");
        let file = dir.join("A.xmp");
        fs::write(&file, "other edits").unwrap();
        let _reader = fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let err = replace_file(&file, b"after", Some(b"before")).unwrap_err();
        assert!(err.contains("File changed"));
        assert_eq!(fs::read(&file).unwrap(), b"other edits");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn persistent_lock_names_the_xmp_and_preserves_every_original() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("persistent-lock");
        let raw = dir.join("A.ARW");
        let sidecar = dir.join("A.xmp");
        let photo = dir.join("A.ARW.jpg");
        fs::write(&raw, "raw").unwrap();
        fs::write(&sidecar, EMPTY_XMP).unwrap();
        jpeg(&photo);
        let before = fs::read(&photo).unwrap();
        let _reader = fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&sidecar)
            .unwrap();
        let err = set_photo_positions(&[folders::ui_path(&raw)], 42.0, 3.0).unwrap_err();
        assert!(err.contains("A.xmp") && err.contains("replace"), "{err}");
        assert!(!err.contains("A.ARW"));
        assert_eq!(fs::read_to_string(&sidecar).unwrap(), EMPTY_XMP);
        assert_eq!(fs::read(&photo).unwrap(), before);
        assert_eq!(fs::read(&raw).unwrap(), b"raw");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    }

    #[test]
    fn replace_preserves_permissions_and_rejects_read_only_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.xmp");
        fs::write(&path, b"old").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        replace_file(&path, b"updated", Some(b"old")).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions(), permissions);
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        assert!(replace_file(&path, b"rejected", Some(b"updated")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"updated");
    }

    #[test]
    fn save_rechecks_companions_after_repeated_position_previews() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("photo.ARW");
        fs::write(&raw, b"raw").unwrap();
        let paths = [folders::ui_path(&raw)];
        let reviewed = preview_positions(&paths).unwrap();
        assert_eq!(preview_positions(&paths).unwrap(), reviewed);
        crate::folders::LISTINGS.with(|count| count.set(0));

        let camera = dir.path().join("photo.JPG");
        jpeg(&camera);
        let before = fs::read(&camera).unwrap();
        let result = save_positions(&paths, 1., 2., &reviewed, None);
        assert!(matches!(result, Err(message) if message.contains("Files changed")));
        assert_eq!(crate::folders::LISTINGS.with(|count| count.get()), 1);
        assert_eq!(fs::read(&camera).unwrap(), before);
        assert!(!dir.path().join("photo.xmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn position_save_finds_new_companions_even_with_unchanged_folder_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("photo.ARW");
        let camera = dir.path().join("photo.JPG");
        fs::write(&raw, b"original").unwrap();
        let folder = fs::File::open(dir.path()).unwrap();
        let stamp = folder.metadata().unwrap().modified().unwrap();
        crate::folder_cache::snapshot(dir.path(), true).unwrap();
        jpeg(&camera);
        folder.set_modified(stamp).unwrap();
        set_photo_positions(&[folders::ui_path(&raw)], 10.5, 20.25).unwrap();
        assert_gps(&camera, 10.5, 20.25);
        assert_eq!(fs::read(&raw).unwrap(), b"original");
    }

    #[test]
    fn alternate_and_xmp_have_distinct_delete_and_gps_scope() {
        let dir = tempfile::tempdir().unwrap();
        let paths = [
            "DSC01505.ARW",
            "DSC01505.ARW.jpg",
            "DSC01505.jpg",
            "DSC01505.xmp",
        ]
        .map(|name| {
            let file = dir.path().join(name);
            fs::write(&file, []).unwrap();
            folders::ui_path(&folders::simplify_path(file.canonicalize().unwrap()))
        });
        for i in [2, 3] {
            let input = std::slice::from_ref(&paths[i]);
            assert_eq!(crate::ops::selection_paths(input).unwrap(), input);
            assert_eq!(
                preview_positions(input)
                    .unwrap()
                    .into_iter()
                    .map(|r| r.path)
                    .collect::<Vec<_>>(),
                [paths[3].clone(), paths[1].clone(), paths[2].clone()]
            );
        }
    }

    #[test]
    fn recheck_before_first_replace_and_retry_only_failed_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("A.ARW");
        let processed = dir.path().join("A.ARW.jpg");
        let camera = dir.path().join("A.jpg");
        fs::write(&raw, []).unwrap();
        jpeg(&processed);
        jpeg(&camera);
        let paths = [folders::ui_path(&raw)];
        let reviewed = preview_positions(&paths).unwrap();
        fs::write(&camera, b"changed").unwrap();
        assert!(save_positions(&paths, 1., 2., &reviewed, None).is_err());
        assert!(!dir.path().join("A.xmp").exists());
        jpeg(&camera);
        let original = camera.metadata().unwrap().permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&camera, locked).unwrap();
        let saved =
            save_positions(&paths, 1., 2., &preview_positions(&paths).unwrap(), None).unwrap();
        assert_eq!(
            saved.outcomes.iter().map(|o| o.status).collect::<Vec<_>>(),
            [Status::Completed, Status::Completed, Status::Failed]
        );
        assert_gps(&processed, 1., 2.);
        fs::set_permissions(&camera, original).unwrap();
        let failed = [saved.outcomes[2].path.clone()];
        let retried = save_positions(&paths, 1., 2., &saved.reviewed, Some(&failed)).unwrap();
        assert_eq!(retried.outcomes.len(), 1);
        assert_gps(&camera, 1., 2.);
        fs::write(&camera, b"another edit").unwrap();
        assert!(save_positions(&paths, 1., 2., &saved.reviewed, Some(&failed)).is_err());
        assert_eq!(fs::read(camera).unwrap(), b"another edit");
    }

    #[test]
    fn standalone_jpeg_uses_exif_only() {
        let dir = temp_dir("jpeg");
        let file = dir.join("photo.jpg");
        jpeg(&file);
        set_photo_positions(&[folders::ui_path(&file)], 59.437, 24.7536).unwrap();
        assert_gps(&file, 59.437, 24.7536);
        assert!(!dir.join("photo.xmp").exists());
    }

    #[test]
    fn all_companions_receive_exif_once_and_raw_stays_intact() {
        let dir = temp_dir("shot");
        let raw = dir.join("DSC06315.ARW");
        fs::write(&raw, b"camera original").unwrap();
        let processed = dir.join("DSC06315.ARW.JPEG");
        let camera = dir.join("DSC06315.JPG");
        let edit = dir.join("DSC06315-crop.jpg");
        for file in [&processed, &camera, &edit] {
            jpeg(file);
        }
        let edit_before = fs::read(&edit).unwrap();
        let sidecar = dir.join("DSC06315.xmp");
        let paths = [&raw, &camera, &processed].map(|p| folders::ui_path(p));
        let result = set_photo_positions(&paths, -10.5, 20.25).unwrap();
        assert_eq!(result, "Set position for 1 photo");
        let size = fs::metadata(&camera).unwrap().len();
        for path in [&raw, &processed, &camera] {
            assert_gps(path, -10.5, 20.25);
        }
        assert_eq!(metadata::read_sidecar_gps(&sidecar), Some((-10.5, 20.25)));
        set_photo_positions(&[folders::ui_path(&camera)], 2.25, -5.75).unwrap();
        assert_eq!(fs::metadata(&camera).unwrap().len(), size);
        assert_eq!(metadata::read_sidecar_gps(&sidecar), Some((2.25, -5.75)));
        for path in [&processed, &camera] {
            assert_gps(path, 2.25, -5.75);
            let meta = metadata::read_metadata(path).unwrap();
            assert!(meta.sidecar_path.is_none());
            assert_eq!(meta.name, path.file_name().unwrap().to_string_lossy());
            assert_eq!(image::image_dimensions(path).unwrap(), (12, 8));
        }
        assert_eq!(fs::read(&raw).unwrap(), b"camera original");
        assert_eq!(fs::read(&edit).unwrap(), edit_before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
    }

    #[test]
    fn processed_jpeg_uses_capture_stem_and_migrates_legacy_xmp_on_edit() {
        let dir = temp_dir("legacy");
        let raw = dir.join("name.with.dots.ARW");
        let processed = dir.join("name.with.dots.ARW.jpg");
        let legacy = dir.join("name.with.dots.ARW.xmp");
        let sidecar = dir.join("name.with.dots.xmp");
        fs::write(&raw, b"original").unwrap();
        jpeg(&processed);
        let xml = r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="4"
            xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="51N" exif:GPSLatitudeRef="N">
            <exif:GPSLongitude>6E</exif:GPSLongitude>
            <dc:subject xmlns:dc="http://purl.org/dc/elements/1.1/"><rdf:Bag><rdf:li>Sea &amp; sky</rdf:li></rdf:Bag></dc:subject>
        </rdf:Description>"#;
        fs::write(&legacy, xml).unwrap();
        assert_gps(&raw, 51.0, 6.0);
        assert!(legacy.exists() && !sidecar.exists());
        set_photo_positions(&[folders::ui_path(&processed)], -5.25, -4.5).unwrap();
        assert!(!legacy.exists());
        assert_eq!(metadata::read_sidecar_gps(&sidecar), Some((-5.25, -4.5)));
        let meta = metadata::read_metadata(&raw).unwrap();
        assert_eq!(meta.rating.as_deref(), Some("4"));
        assert_eq!(meta.keywords, ["Sea & sky"]);
        assert_gps(&processed, -5.25, -4.5);
    }

    #[test]
    fn existing_canonical_xmp_is_preserved_and_conflicting_legacy_is_backed_up() {
        let dir = temp_dir("conflict");
        let raw = dir.join("A.arw");
        fs::write(&raw, b"original").unwrap();
        fs::write(dir.join("A.ARW.xmp"), b"legacy edits").unwrap();
        let sidecar = dir.join("A.XMP");
        fs::write(
            &sidecar,
            EMPTY_XMP.replace("rdf:about", "xmp:Rating=\"5\" rdf:about"),
        )
        .unwrap();
        set_photo_positions(&[folders::ui_path(&raw)], 3.25, -4.5).unwrap();
        assert!(!dir.join("A.ARW.xmp").exists());
        assert_eq!(
            fs::read(dir.join("A.ARW.xmp.bak")).unwrap(),
            b"legacy edits"
        );
        assert_eq!(metadata::read_sidecar_gps(&sidecar), Some((3.25, -4.5)));
        assert_eq!(
            metadata::read_metadata(&raw).unwrap().rating.as_deref(),
            Some("5")
        );
    }

    #[test]
    fn identical_legacy_sidecar_is_removed_without_a_backup() {
        let dir = temp_dir("duplicate");
        let raw = dir.join("A.ARW");
        fs::write(&raw, b"raw").unwrap();
        for name in ["A.ARW.xmp", "A.xmp"] {
            fs::write(dir.join(name), EMPTY_XMP).unwrap();
        }
        set_photo_positions(&[folders::ui_path(&raw)], 0.0, 0.0).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(
            metadata::read_sidecar_gps(&dir.join("A.xmp")),
            Some((0.0, 0.0))
        );
    }

    #[test]
    fn invalid_xmp_is_never_replaced() {
        let dir = temp_dir("invalid");
        let raw = dir.join("A.ARW");
        let legacy = dir.join("A.ARW.xmp");
        fs::write(&raw, b"raw").unwrap();
        let processed = dir.join("A.ARW.JPG");
        jpeg(&processed);
        let before = fs::read(&processed).unwrap();
        fs::write(&legacy, b"<rdf:Description>").unwrap();
        assert!(set_photo_positions(&[folders::ui_path(&raw)], 0.0, 0.0).is_err());
        assert_eq!(fs::read(legacy).unwrap(), b"<rdf:Description>");
        assert_eq!(fs::read(processed).unwrap(), before);
        assert!(!dir.join("A.xmp").exists());
    }

    #[test]
    fn write_failure_is_reported_and_remaining_photos_are_still_written() {
        let dir = temp_dir("partial");
        let good = dir.join("good.jpg");
        let bad = dir.join("bad.jpg");
        image::RgbImage::from_pixel(12, 8, image::Rgb([10, 20, 30]))
            .save(&good)
            .unwrap();
        fs::write(&bad, b"not-a-jpeg").unwrap();
        let err = set_photo_positions(
            &[
                bad.to_string_lossy().into_owned(),
                good.to_string_lossy().into_owned(),
            ],
            59.437,
            24.7536,
        )
        .unwrap_err();
        assert!(err.contains("Could not write position"));
        assert!(err.contains("bad.jpg"));
        let meta = metadata::read_metadata(&good).unwrap();
        assert!((meta.latitude.unwrap() - 59.437).abs() < 0.0002);
        assert!(!dir.join("good.xmp").exists());
    }

    #[test]
    fn arw_only_shot_creates_sidecar_with_coordinates() {
        let dir = temp_dir("arw-only");
        let arw = dir.join("ONLY.ARW");
        fs::write(&arw, b"camera original").unwrap();
        let before = fs::read(&arw).unwrap();
        set_photo_positions(&[arw.to_string_lossy().into_owned()], 59.437, 24.7536).unwrap();
        let after = fs::read(&arw).unwrap();
        assert_eq!(before, after);
        let sidecar = dir.join("ONLY.xmp");
        assert!(sidecar.is_file());
        let xml = fs::read_to_string(&sidecar).unwrap();
        assert!(xml.contains("exif:GPSLatitude"));
        assert!(xml.contains("59,26.22000000N"));
        let meta = metadata::read_metadata(&arw).unwrap();
        assert!((meta.latitude.unwrap() - 59.437).abs() < 0.0002);
        assert!((meta.longitude.unwrap() - 24.7536).abs() < 0.0002);
        let points = metadata::folder_geo_points(&dir, false).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].latitude - 59.437).abs() < 0.0002);
    }
}
