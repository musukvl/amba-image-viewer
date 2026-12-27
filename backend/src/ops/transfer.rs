use super::*;
use crate::outcome::Review;
use std::{collections::HashMap, sync::Arc};

use super::sidecars::{DestinationReaders, SourceSidecars};

// The client returns these observations, never executable paths. Rebuild the
// native plan from the authorized inputs before applying any decisions.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferReview {
    pub(super) source: String,
    pub(super) conflict: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replace_blocked: Option<String>,
    members: Vec<Review>,
    destinations: Vec<Review>,
    obsolete: Vec<Review>,
    #[serde(default)]
    copy_only: Vec<usize>,
}

struct Planned {
    unit: TransferUnit,
    previous: Vec<PathBuf>,
    review: TransferReview,
    other_readers: HashMap<PathBuf, Vec<PathBuf>>,
    destination_readers: Arc<DestinationReaders>,
}

pub(super) struct Sources {
    pub units: Vec<(String, TransferUnit)>,
    pub sidecars: SourceSidecars,
}

pub(super) fn source_units(sources: &[String]) -> Result<Sources, String> {
    let mut parents = HashMap::new();
    let mut units = Vec::new();
    for raw in sources {
        let path = crate::storage::Address::parse(raw).native()?;
        let parent = path.parent().ok_or("Cannot transfer a root")?;
        if !parents.contains_key(parent) {
            parents.insert(
                parent.to_owned(),
                crate::folder_cache::open_directory(parent, true)?,
            );
        }
        let dir = &parents[parent];
        units.push((raw.clone(), indexed_unit(&path, dir)));
    }
    // Two JPEG cards can have one physical sidecar. Give them one
    // conflict decision and one stem so Keep both also stays consistent.
    let mut groups: Vec<(String, TransferUnit)> = Vec::new();
    let mut owners: HashMap<PathBuf, usize> = HashMap::new();
    for (raw, unit) in independent(units) {
        if let Some(owner) = unit.extras.iter().find_map(|p| owners.get(p).copied()) {
            let group = &mut groups[owner].1;
            group.extras.insert(0, unit.primary);
            for extra in unit.extras {
                if !group.extras.contains(&extra) {
                    owners.insert(extra.clone(), owner);
                    group.extras.push(extra);
                }
            }
        } else {
            for extra in &unit.extras {
                owners.insert(extra.clone(), groups.len());
            }
            groups.push((raw, unit));
        }
    }
    let sidecars = if owners.is_empty() {
        SourceSidecars::default()
    } else {
        let selected = groups.iter().flat_map(|(_, unit)| unit.members()).collect();
        SourceSidecars::new(parents.values().map(AsRef::as_ref), &selected)
    };
    Ok(Sources {
        units: groups,
        sidecars,
    })
}

#[cfg(test)]
pub(super) fn source_paths(sources: &[String]) -> Result<Vec<String>, String> {
    Ok(source_units(sources)?
        .units
        .into_iter()
        .map(|(raw, _)| raw)
        .collect())
}

fn prepare(sources: &[String], dest: &Path) -> Result<Vec<Planned>, String> {
    let Sources {
        units,
        mut sidecars,
    } = source_units(sources)?;
    let directory = crate::folder_cache::open_directory(dest, true)?;
    let destination_readers = Arc::new(DestinationReaders::new(&directory));
    units
        .into_iter()
        .map(|(source, unit)| {
            let path = &unit.primary;
            if !crate::storage::is_onedrive(path) {
                fs::symlink_metadata(path).map_err(|e| io_error_message(e, path))?;
                if folder_into_itself(path, dest) {
                    return Err("Cannot move or copy a folder into itself".into());
                }
            }
            let name = unit.primary.file_name().ok_or("Path not found")?;
            let primary_dest = dest.join(name);
            let mut members = vec![];
            let mut destinations = vec![];
            let mut conflict = false;
            let mut replace_blocked = None;
            for member in unit.members() {
                let target = dest.join(member.file_name().ok_or("Missing source name")?);
                let mut observed = Review::new(&target);
                let mut incoming = Review::new(member);
                if incoming.revision == "Unavailable" {
                    return Err("OneDrive file unavailable. Refresh and retry.".into());
                }
                if observed.revision != "NotFound" && !same_path(member, &target) {
                    conflict = true;
                    // Keep the ordinary source stamp for Keep Both if the provider
                    // cannot snapshot a whole tree. Never authorize Replace with it.
                    for (review, path) in
                        [(&mut incoming, member), (&mut observed, target.as_path())]
                    {
                        match crate::outcome::replacement_revision(path) {
                            Ok(stamp) => review.revision = stamp,
                            Err(_) => {
                                replace_blocked =
                                    Some("Cannot verify replacement. Skip it or keep both.".into())
                            }
                        }
                    }
                }
                members.push(incoming);
                destinations.push(observed);
            }
            if conflict
                && unit.extras.iter().any(|extra| {
                    destination_readers.shared_outside(extra.file_name().unwrap(), &unit)
                })
            {
                replace_blocked =
                    Some("Another photo uses this sidecar. Skip it or keep both.".into());
            }
            let mut previous = conflict
                .then(|| indexed_unit(&primary_dest, &directory))
                .filter(|old| same_path(&old.primary, &primary_dest))
                .map(|old| old.extras)
                .unwrap_or_default();
            // A companion shared with an untouched JPEG is not obsolete.
            // prepare runs again just before execution, including new readers.
            previous.retain(|p| !destination_readers.shared_outside(p.file_name().unwrap(), &unit));
            let obsolete = previous.iter().map(|p| Review::new(p)).collect();
            let review = TransferReview {
                copy_only: sidecars.copy_only(&unit),
                replace_blocked,
                source,
                conflict,
                members,
                destinations,
                obsolete,
            };
            let other_readers = sidecars.take_other_readers(&unit);
            Ok(Planned {
                unit,
                previous,
                review,
                other_readers,
                destination_readers: destination_readers.clone(),
            })
        })
        .collect()
}

pub fn plan_transfer(sources: &[String], dest: &Path) -> Result<Vec<TransferReview>, String> {
    let dest = crate::folders::canonical_directory(dest)?;
    Ok(prepare(sources, &dest)?
        .into_iter()
        .map(|p| p.review)
        .collect())
}

#[derive(Debug)]
pub enum TransferError {
    ReviewChanged,
    Failed(String),
}

impl From<String> for TransferError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

pub fn execute_transfer(
    sources: &[String],
    dest: &Path,
    reviewed: &[TransferReview],
    choices: &[ConflictChoice],
    moving: bool,
) -> Result<FileOpResult, TransferError> {
    let dest = crate::folders::canonical_directory(dest)?;
    let batch = prepare(sources, &dest)?;
    if choices.len() != batch.len() || !batch.iter().map(|p| &p.review).eq(reviewed) {
        return Err(TransferError::ReviewChanged);
    }
    execute(batch, &dest, choices, moving).map_err(TransferError::Failed)
}

fn execute(
    batch: Vec<Planned>,
    dest_dir: &Path,
    choices: &[ConflictChoice],
    move_items: bool,
) -> Result<FileOpResult, String> {
    // Reject invalid decisions before the first write. Once execution starts,
    // a failure must be returned alongside earlier physical outcomes.
    for (planned, &choice) in batch.iter().zip(choices) {
        if choice != ConflictChoice::Replace || !planned.review.conflict {
            continue;
        }
        if let Some(reason) = &planned.review.replace_blocked {
            return Err(reason.clone());
        }
        let unit = &planned.unit;
        for (i, source) in unit.members().enumerate() {
            let target = dest_dir.join(source.file_name().unwrap());
            let observed = &planned.review.destinations[i].revision;
            if observed == "NotFound" {
                continue;
            }
            if same_path(source, &target) {
                return Err("Cannot replace a file with itself".into());
            }
            if target.is_dir()
                && batch
                    .iter()
                    .any(|other| source_inside_dest(&other.unit.primary, &target))
            {
                return Err("Cannot replace a folder with an item inside it".into());
            }
            if !crate::storage::can_replace(&target) {
                return Err("Cannot replace a protected location".into());
            }
        }
    }

    let mut count = 0usize;
    let mut skipped = 0usize;
    let mut outcomes = Vec::new();
    let mut used = HashSet::new();
    // Process independent readers before the unit that owns their shared XMP.
    // Keep each decision paired with its original unit.
    let mut jobs: Vec<_> = batch.into_iter().zip(choices).collect();
    if move_items {
        jobs.sort_by_key(|(job, _)| !job.other_readers.is_empty());
    }
    for (planned, &conflict) in jobs {
        let Planned {
            unit,
            previous,
            review,
            other_readers,
            destination_readers,
        } = planned;
        let primary_name = unit
            .primary
            .file_name()
            .expect("validated in prepare")
            .to_owned();
        let extra_namer = |candidate: &OsStr| {
            unit.extras
                .iter()
                .map(|extra| extra_dest_name(extra, &unit.primary, candidate))
                .collect::<Vec<_>>()
        };

        let mut dest_name = primary_name.clone();
        let primary_dest = dest_dir.join(&dest_name);
        // A prior unit in this batch may have claimed this name. Never
        // apply an earlier Replace decision to a newly published file.
        let reserved = |name: &OsStr| destination_readers.reserved(name);
        let overlap = unit
            .members()
            .any(|p| used.contains(&dest_dir.join(p.file_name().unwrap())))
            || (!review.conflict && unit.extras.iter().any(|p| reserved(p.file_name().unwrap())));
        let decision = transfer_choice(
            same_path(&unit.primary, &primary_dest),
            move_items,
            review.conflict || overlap,
            if overlap && !(review.conflict && conflict == ConflictChoice::Skip) {
                ConflictChoice::KeepBoth
            } else {
                conflict
            },
        );
        let mut skip = || {
            for path in unit.members() {
                let mut o = Outcome::new(path, "skip");
                o.status = Status::Skipped;
                outcomes.push(o);
            }
            skipped += 1;
        };
        let mut replacing = false;
        if let Some(decision) = decision {
            match decision {
                ConflictChoice::Skip => {
                    skip();
                    continue;
                }
                ConflictChoice::KeepBoth => {
                    dest_name = if unit.extras.is_empty() {
                        keep_both_path(&primary_dest)
                            .file_name()
                            .unwrap()
                            .to_owned()
                    } else {
                        let Some(name) =
                            keep_both_primary_name(dest_dir, &primary_name, extra_namer, reserved)
                        else {
                            let mut outcome = Outcome::new(&unit.primary, "validate");
                            outcome.fail(
                                "validate",
                                "conflict",
                                "No safe name for the photo and its companions",
                            );
                            outcomes.push(outcome);
                            continue;
                        };
                        name
                    };
                }
                ConflictChoice::Replace => {
                    replacing = true;
                }
            }
        }

        let final_primary = dest_dir.join(&dest_name);
        let mut transfer_member = |source: &Path, dest: &Path, index: usize, moving: bool| {
            let replaced = replacing && review.destinations[index].revision != "NotFound";
            if !matches_revision(source, &review.members[index].revision)
                || (replacing && !matches_revision(dest, &review.destinations[index].revision))
            {
                let mut o = Outcome::new(source, "validate").to(dest);
                o.fail(
                    "validate",
                    "changed",
                    "File changed during transfer. Review it again.",
                );
                return o;
            }
            used.insert(dest.to_path_buf());
            transfer_file(
                source,
                dest,
                moving,
                replaced.then_some((
                    review.members[index].revision.as_str(),
                    review.destinations[index].revision.as_str(),
                )),
            )
        };
        let primary = transfer_member(&unit.primary, &final_primary, 0, move_items);
        let blocked = primary.status == Status::Failed;
        outcomes.push(primary);
        if !blocked {
            count += 1;
        }
        let mut new_extra_dests = Vec::new();
        let mut complete = !blocked;
        for (i, extra) in unit.extras.iter().enumerate() {
            let dest = dest_dir.join(extra_dest_name(extra, &unit.primary, &dest_name));
            let result = if blocked {
                let mut o = Outcome::new(extra, "companion").to(&dest);
                o.fail("companion", "dependencyFailed", "Primary transfer failed");
                o
            } else {
                // Keep metadata at the source if another JPEG stays behind.
                let moving = move_items
                    && !review.copy_only.contains(&(i + 1))
                    && !other_readers
                        .get(extra)
                        .is_some_and(|paths| paths.iter().any(|path| !name_available(path)))
                    && (complete
                        || !extra
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("xmp")));
                transfer_member(extra, &dest, i + 1, moving)
            };
            complete &= result.status == Status::Completed;
            outcomes.push(result);
            new_extra_dests.push(dest);
        }
        if complete && replacing {
            for (old, expected) in previous.into_iter().zip(&review.obsolete) {
                if old.exists() && !new_extra_dests.iter().any(|d| same_path(&old, d)) {
                    let mut o = Outcome::new(&old, "trash");
                    if revision(&old) != expected.revision || used.contains(&old) {
                        o.fail(
                            "validate",
                            "changed",
                            "Previous companion changed and was retained",
                        );
                    } else if !crate::storage::can_replace(&old) {
                        o.fail(
                            "validate",
                            "protected",
                            "Cannot remove a protected location",
                        );
                    } else if let Err(e) = trash_existing(&old) {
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

#[cfg(test)]
pub(super) fn transfer_paths(
    sources: &[String],
    dest: &Path,
    conflict: ConflictChoice,
    moving: bool,
) -> Result<FileOpResult, String> {
    let dest = crate::folders::canonical_directory(dest)?;
    let batch = prepare(sources, &dest)?;
    let choices = vec![conflict; batch.len()];
    execute(batch, &dest, &choices, moving)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::ui_path;

    #[cfg(unix)]
    #[test]
    fn directory_alias_keeps_selected_preview_and_distinct_leaf_links() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("real");
        let alias = root.path().join("alias");
        let dst = tempfile::tempdir().unwrap();
        fs::create_dir(&src).unwrap();
        std::os::unix::fs::symlink(&src, &alias).unwrap();
        for name in ["a.ARW", "a.jpg", "a.xmp", "b.jpg"] {
            fs::write(src.join(name), name).unwrap();
        }
        std::os::unix::fs::symlink("b.jpg", src.join("link")).unwrap();
        for parent in [&src, &alias] {
            let paths = ["a.jpg", "b.jpg", "link"].map(|n| ui_path(&parent.join(n)));
            let plan = plan_transfer(&paths, dst.path()).unwrap();
            let names = |paths: Vec<String>| {
                paths
                    .into_iter()
                    .map(|p| PathBuf::from(p).file_name().unwrap().to_owned())
                    .collect::<HashSet<_>>()
            };
            let expected = ["a.ARW", "a.jpg", "a.xmp", "b.jpg", "link"]
                .map(OsString::from)
                .into();
            assert_eq!(
                names(
                    plan.into_iter()
                        .flat_map(|u| u.members)
                        .map(|m| m.path)
                        .collect()
                ),
                expected
            );
            assert_eq!(
                names(
                    preview_delete(&paths)
                        .unwrap()
                        .into_iter()
                        .map(|m| m.path)
                        .collect()
                ),
                expected
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn keep_both_reserves_dangling_links_for_all_members() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        for name in ["b.jpg", "b.jpeg", "b.xmp"] {
            fs::write(src.path().join(name), name).unwrap();
        }
        for name in ["b.xmp", "b (1).jpg"] {
            std::os::unix::fs::symlink("missing", dst.path().join(name)).unwrap();
        }
        let paths = [ui_path(&src.path().join("b.jpg"))];
        let result = transfer_paths(&paths, dst.path(), ConflictChoice::KeepBoth, true).unwrap();
        assert!(result.partial_failure.is_none());
        assert_eq!(fs::read(dst.path().join("b (2).jpg")).unwrap(), b"b.jpg");
        assert_eq!(fs::read(dst.path().join("b (2).xmp")).unwrap(), b"b.xmp");
        assert_eq!(fs::read(src.path().join("b.xmp")).unwrap(), b"b.xmp");
        assert!(dst.path().join("b.xmp").is_symlink());
    }

    #[test]
    fn replacing_a_jpeg_keeps_metadata_of_a_destination_sibling() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let incoming = src.path().join("a.jpg");
        let target = dst.path().join("a.jpg");
        let sidecar = dst.path().join("a.XMP");
        fs::write(&incoming, "new").unwrap();
        fs::write(&target, "old").unwrap();
        fs::write(&sidecar, "shared").unwrap();
        let paths = [ui_path(&incoming)];
        let plan = plan_transfer(&paths, dst.path()).unwrap();
        assert_eq!(plan[0].obsolete.len(), 1);
        fs::write(dst.path().join("a.jpeg"), "sibling").unwrap();
        let replace = [ConflictChoice::Replace];
        assert!(matches!(
            execute_transfer(&paths, dst.path(), &plan, &replace, false),
            Err(TransferError::ReviewChanged)
        ));
        let plan = plan_transfer(&paths, dst.path()).unwrap();
        assert!(plan[0].obsolete.is_empty());
        execute_transfer(&paths, dst.path(), &plan, &replace, false).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(&sidecar).unwrap(), b"shared");

        fs::write(&incoming, "different").unwrap();
        fs::write(src.path().join("a.XMP"), "private").unwrap();
        let plan = plan_transfer(&paths, dst.path()).unwrap();
        assert!(matches!(
            execute_transfer(&paths, dst.path(), &plan, &replace, true),
            Err(TransferError::Failed(_))
        ));
        assert_eq!(fs::read(target).unwrap(), b"new");
        assert_eq!(fs::read(sidecar).unwrap(), b"shared");
        assert!(incoming.exists());
    }

    #[test]
    fn shared_metadata_follows_actual_move_outcomes_in_both_orders() {
        for reverse in [false, true] {
            for scenario in ["skip", "fail", "move"] {
                let src = tempfile::tempdir().unwrap();
                let dst = tempfile::tempdir().unwrap();
                let reader = src.path().join("a.ARW.jpg");
                let primary = src.path().join("a.jpg");
                let xmp = src.path().join("a.xmp");
                fs::write(&reader, "processed").unwrap();
                fs::write(&primary, "camera").unwrap();
                fs::write(&xmp, "rating").unwrap();
                let mut paths = [ui_path(&reader), ui_path(&primary)];
                if reverse {
                    paths.reverse();
                }
                if scenario == "skip" {
                    fs::write(dst.path().join("a.ARW.jpg"), "unrelated").unwrap();
                }
                let plan = prepare(&paths, dst.path()).unwrap();
                if scenario == "fail" {
                    fs::write(&reader, "changed").unwrap();
                }
                let result = execute(plan, dst.path(), &[ConflictChoice::Skip; 2], true).unwrap();
                assert_eq!(result.partial_failure.is_some(), scenario == "fail");
                assert_eq!(reader.exists(), scenario != "move");
                assert_eq!(xmp.exists(), scenario != "move");
                assert!(!primary.exists());
                let stem = if scenario == "skip" { "a (1)" } else { "a" };
                assert_eq!(
                    fs::read(dst.path().join(format!("{stem}.jpg"))).unwrap(),
                    b"camera"
                );
                assert_eq!(
                    fs::read(dst.path().join(format!("{stem}.xmp"))).unwrap(),
                    b"rating"
                );
                if scenario == "skip" {
                    assert!(!dst.path().join("a.xmp").exists());
                    assert_eq!(
                        fs::read(dst.path().join("a.ARW.jpg")).unwrap(),
                        b"unrelated"
                    );
                }
            }
        }
    }

    #[test]
    fn invalid_last_choice_prevents_every_write() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("b.jpg");
        fs::write(&first, "first").unwrap();
        let dest = root.path().join("batch");
        let nested = dest.join("set/set");
        fs::create_dir_all(&nested).unwrap();
        let paths = [ui_path(&first), ui_path(&nested)];
        let plan = plan_transfer(&paths, &dest).unwrap();
        let choices = [ConflictChoice::KeepBoth, ConflictChoice::Replace];
        assert!(execute_transfer(&paths, &dest, &plan, &choices, true).is_err());
        assert!(first.exists() && nested.exists());
        assert!(!dest.join("b.jpg").exists());
    }

    #[test]
    fn late_change_reports_the_previous_move_and_failed_path() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let paths = ["a.jpg", "b.jpg"].map(|name| {
            let path = src.path().join(name);
            fs::write(&path, "original").unwrap();
            ui_path(&path)
        });
        let plan = prepare(&paths, dst.path()).unwrap();
        fs::write(src.path().join("b.jpg"), "modified later").unwrap();
        let result = execute(plan, dst.path(), &[ConflictChoice::KeepBoth; 2], true).unwrap();
        assert_eq!(result.outcomes.len(), 2);
        assert_eq!(result.outcomes[0].status, Status::Completed);
        assert_eq!(result.outcomes[1].code, Some("changed"));
        assert!(dst.path().join("a.jpg").exists());
        assert!(src.path().join("b.jpg").exists());
    }
}
