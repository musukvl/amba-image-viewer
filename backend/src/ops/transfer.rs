use super::*;
use crate::outcome::Review;

// The client returns these observations, never executable paths. Rebuild the
// native plan from the authorized inputs before applying any decisions.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferReview {
    pub(super) source: String,
    pub(super) conflict: bool,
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
}

pub(super) struct Sources {
    pub units: Vec<(String, TransferUnit)>,
    pub retained: HashSet<PathBuf>,
}

pub(super) fn source_units(sources: &[String]) -> Result<Sources, String> {
    use std::collections::HashMap;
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
    let mut retained = HashSet::new();
    if !owners.is_empty() {
        let selected = groups
            .iter()
            .flat_map(|(_, unit)| {
                std::iter::once(&unit.primary)
                    .chain(&unit.extras)
                    .map(PathBuf::as_path)
            })
            .collect();
        for dir in parents.values() {
            retained.extend(dir.sidecars_in_use(&selected));
        }
    }
    Ok(Sources {
        units: groups,
        retained,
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
    let Sources { units, retained } = source_units(sources)?;
    let directory = crate::folder_cache::open_directory(dest, true)?;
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
            for member in std::iter::once(&unit.primary).chain(&unit.extras) {
                let target = dest.join(member.file_name().ok_or("Missing source name")?);
                let mut observed = Review::new(&target);
                let mut incoming = Review::new(member);
                if incoming.revision == "Unavailable" {
                    return Err("OneDrive file unavailable. Refresh and retry.".into());
                }
                if observed.revision != "NotFound" && !same_path(member, &target) {
                    conflict = true;
                    // Incomplete snapshots can still be skipped. They must
                    // never authorize replacement, even on a repeated error.
                    for (review, path) in [(&mut incoming, member), (&mut observed, &target)] {
                        review.revision = crate::outcome::replacement_revision(path)
                            .unwrap_or_else(|_| "tree:unavailable".into());
                    }
                }
                members.push(incoming);
                destinations.push(observed);
            }
            let previous = conflict
                .then(|| indexed_unit(&primary_dest, &directory))
                .filter(|old| same_path(&old.primary, &primary_dest))
                .map(|old| old.extras)
                .unwrap_or_default();
            let obsolete = previous.iter().map(|p| Review::new(p)).collect();
            let copy_only = unit
                .extras
                .iter()
                .enumerate()
                .filter_map(|(i, path)| retained.contains(path).then_some(i + 1))
                .collect();
            let review = TransferReview {
                copy_only,
                source,
                conflict,
                members,
                destinations,
                obsolete,
            };
            Ok(Planned {
                unit,
                previous,
                review,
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
        let unit = &planned.unit;
        for (i, source) in std::iter::once(&unit.primary)
            .chain(&unit.extras)
            .enumerate()
        {
            let target = dest_dir.join(source.file_name().unwrap());
            let observed = &planned.review.destinations[i].revision;
            if observed == "NotFound" {
                continue;
            }
            if observed == "tree:unavailable"
                || planned.review.members[i].revision == "tree:unavailable"
            {
                return Err("Cannot verify replacement. Skip it or keep both.".into());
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
    for (planned, &conflict) in batch.into_iter().zip(choices) {
        let Planned {
            unit,
            previous,
            review,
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
        let overlap = std::iter::once(&unit.primary)
            .chain(&unit.extras)
            .any(|p| used.contains(&dest_dir.join(p.file_name().unwrap())));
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
            for path in std::iter::once(&unit.primary).chain(&unit.extras) {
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
                        keep_both_primary_name(&dest_dir, &primary_name, &extra_namer)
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
