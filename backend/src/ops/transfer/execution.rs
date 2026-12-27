use super::*;

pub(super) fn execute(
    batch: Vec<Planned>,
    dest_dir: &Path,
    choices: &[ConflictChoice],
    move_items: bool,
) -> Result<FileOpResult, String> {
    validate_replacements(&batch, dest_dir, choices)?;
    // Once writes start, report failures alongside earlier physical outcomes.
    let mut progress = Progress::default();
    // Process independent readers before the unit that owns their shared XMP.
    // Keep each decision paired with its original unit.
    let mut jobs: Vec<_> = batch.into_iter().zip(choices).collect();
    if move_items {
        jobs.sort_by_key(|(job, _)| !job.other_readers.is_empty());
    }

    for (planned, &choice) in jobs {
        match resolve_target(&planned, dest_dir, &progress.used, move_items, choice) {
            Target::Skip => {
                for path in planned.unit.members() {
                    let mut outcome = Outcome::new(path, "skip");
                    outcome.status = Status::Skipped;
                    progress.outcomes.push(outcome);
                }
                progress.skipped += 1;
            }
            Target::NoSafeName => {
                let mut outcome = Outcome::new(&planned.unit.primary, "validate");
                outcome.fail(
                    "validate",
                    "conflict",
                    "No safe name for the photo and its companions",
                );
                progress.outcomes.push(outcome);
            }
            Target::Write { name, replacing } => {
                progress.write_unit(planned, dest_dir, name, replacing, move_items);
            }
        }
    }
    let Progress {
        count,
        skipped,
        outcomes,
        ..
    } = progress;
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

fn validate_replacements(
    batch: &[Planned],
    dest_dir: &Path,
    choices: &[ConflictChoice],
) -> Result<(), String> {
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

    Ok(())
}

enum Target {
    Skip,
    NoSafeName,
    Write { name: OsString, replacing: bool },
}

// Resolve names just before writing. Earlier units may have claimed a name
// since the review, so a prior Replace cannot always be applied.
fn resolve_target(
    planned: &Planned,
    dest_dir: &Path,
    used: &HashSet<PathBuf>,
    move_items: bool,
    conflict: ConflictChoice,
) -> Target {
    let Planned {
        unit,
        review,
        destination_readers,
        ..
    } = planned;
    let primary_name = unit.primary.file_name().expect("validated in prepare");
    let primary_dest = dest_dir.join(primary_name);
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

    match decision {
        Some(ConflictChoice::Skip) => Target::Skip,
        Some(ConflictChoice::KeepBoth) => {
            let name = if unit.extras.is_empty() {
                keep_both_path(&primary_dest)
                    .file_name()
                    .unwrap()
                    .to_owned()
            } else {
                let extra_namer = |candidate: &OsStr| {
                    unit.extras
                        .iter()
                        .map(|extra| extra_dest_name(extra, &unit.primary, candidate))
                        .collect::<Vec<_>>()
                };

                let Some(name) =
                    keep_both_primary_name(dest_dir, primary_name, extra_namer, reserved)
                else {
                    return Target::NoSafeName;
                };
                name
            };
            Target::Write {
                name,
                replacing: false,
            }
        }
        None | Some(ConflictChoice::Replace) => Target::Write {
            name: primary_name.to_owned(),
            replacing: decision == Some(ConflictChoice::Replace),
        },
    }
}

#[derive(Default)]
struct Progress {
    count: usize,
    skipped: usize,
    outcomes: Vec<Outcome>,
    used: HashSet<PathBuf>,
}

impl Progress {
    fn write_unit(
        &mut self,
        planned: Planned,
        dest_dir: &Path,
        dest_name: OsString,
        replacing: bool,
        move_items: bool,
    ) {
        let Planned {
            unit,
            previous,
            review,
            other_readers,
            ..
        } = planned;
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
            self.used.insert(dest.to_path_buf());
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
        self.outcomes.push(primary);
        if !blocked {
            self.count += 1;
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
            self.outcomes.push(result);
            new_extra_dests.push(dest);
        }

        if complete && replacing {
            self.remove_obsolete(previous, &review.obsolete, &new_extra_dests);
        }
    }

    fn remove_obsolete(
        &mut self,
        previous: Vec<PathBuf>,
        obsolete: &[Review],
        new_extra_dests: &[PathBuf],
    ) {
        for (old, expected) in previous.into_iter().zip(obsolete) {
            if old.exists() && !new_extra_dests.iter().any(|d| same_path(&old, d)) {
                let mut o = Outcome::new(&old, "trash");
                if revision(&old) != expected.revision || self.used.contains(&old) {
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
                self.outcomes.push(o);
            }
        }
    }
}
