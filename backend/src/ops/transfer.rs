use super::*;
use crate::outcome::Review;
use std::{collections::HashMap, sync::Arc};

use super::sidecars::{DestinationReaders, SourceSidecars};

mod execution;
use execution::execute;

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

pub enum TransferScope {
    Photos,
    // Only the listed children of each clipboard root can join its operation.
    Clipboard(HashMap<String, Vec<String>>),
}

// The renderer identifies the selected subtree. Only use native members of
// the same shot, and never add siblings created since Copy or Cut.
fn clipboard_unit(
    path: &Path,
    dir: &crate::folder_cache::Directory,
    children: &[String],
) -> Result<TransferUnit, String> {
    const CHANGED: &str = "Photo group changed. Select it again.";
    let primary = dir.canonical.join(path.file_name().ok_or(CHANGED)?);
    let shot = dir.shot_for_member(&primary).ok_or(CHANGED)?;
    let wanted: HashSet<_> = children.iter().map(String::as_str).collect();
    let extras: Vec<_> = shot
        .group_files()
        .filter(|m| m.path != primary && wanted.contains(crate::folders::ui_path(&m.path).as_str()))
        .map(|m| m.path.clone())
        .collect();
    if extras.len() != children.len() {
        return Err(CHANGED.into());
    }
    Ok(TransferUnit { primary, extras })
}

pub(super) fn source_units(scope: &TransferScope, sources: &[String]) -> Result<Sources, String> {
    let mut parents = HashMap::new();
    let mut units = Vec::new();
    for raw in sources {
        let path = crate::storage::Address::parse(raw).native()?;
        let children = match scope {
            TransferScope::Photos => None,
            TransferScope::Clipboard(groups) => match groups.get(raw) {
                Some(files) if !files.is_empty() => Some(files),
                _ => {
                    let unit = TransferUnit { primary: path, extras: vec![] };
                    units.push((raw.clone(), unit));
                    continue;
                }
            },
        };
        let parent = path.parent().ok_or("Cannot transfer a root")?;
        if !parents.contains_key(parent) {
            parents.insert(
                parent.to_owned(),
                crate::folder_cache::open_directory(parent, true)?,
            );
        }
        let dir = &parents[parent];
        let unit = match children {
            Some(paths) => clipboard_unit(&path, dir, paths)?,
            None => indexed_unit(&path, dir),
        };
        units.push((raw.clone(), unit));
    }
    let groups = group_sidecars(independent(units));
    let sidecars = if groups.iter().all(|(_, unit)| unit.extras.is_empty()) {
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
    Ok(source_units(&TransferScope::Photos, sources)?
        .units
        .into_iter()
        .map(|(raw, _)| raw)
        .collect())
}

fn prepare(scope: &TransferScope, sources: &[String], dest: &Path) -> Result<Vec<Planned>, String> {
    let Sources { units, mut sidecars } = source_units(scope, sources)?;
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
            let mut previous = (conflict && matches!(scope, TransferScope::Photos))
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

impl TransferScope {
    pub fn plan(&self, sources: &[String], dest: &Path) -> Result<Vec<TransferReview>, String> {
        let dest = crate::folders::canonical_directory(dest)?;
        Ok(prepare(self, sources, &dest)?
            .into_iter()
            .map(|p| p.review)
            .collect())
    }

    pub fn execute(
        &self,
        sources: &[String],
        dest: &Path,
        reviewed: &[TransferReview],
        choices: &[ConflictChoice],
        moving: bool,
    ) -> Result<FileOpResult, TransferError> {
        let dest = crate::folders::canonical_directory(dest)?;
        let batch = prepare(self, sources, &dest)?;
        if choices.len() != batch.len() || !batch.iter().map(|p| &p.review).eq(reviewed) {
            return Err(TransferError::ReviewChanged);
        }
        execute(batch, &dest, choices, moving).map_err(TransferError::Failed)
    }
}

#[cfg(test)]
pub(super) fn transfer_paths(
    sources: &[String],
    dest: &Path,
    conflict: ConflictChoice,
    moving: bool,
) -> Result<FileOpResult, String> {
    let dest = crate::folders::canonical_directory(dest)?;
    let batch = prepare(&TransferScope::Photos, sources, &dest)?;
    let choices = vec![conflict; batch.len()];
    execute(batch, &dest, &choices, moving)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::ui_path;

    #[test]
    fn clipboard_subtrees_keep_their_own_children_and_conflict_decisions() {
        let (_source, src) = crate::test_dir();
        let (_destination, dst) = crate::test_dir();
        let file = |name| ui_path(&src.join(name));
        for name in ["A.ARW", "A.ARW.jpg", "A.crop.jpg", "A.crop.amba", "A.xmp", "B.jpg"] {
            fs::write(src.join(name), name).unwrap();
        }
        let roots = [file("A.ARW.jpg"), file("A.crop.jpg")];
        let scope = TransferScope::Clipboard([(file("A.crop.jpg"), vec![file("A.crop.amba")])].into());
        let published = clipboard_paths(&roots, true, &scope).unwrap();
        assert_eq!(published, ["A.ARW.jpg", "A.crop.jpg", "A.crop.amba"].map(|n| src.join(n)));
        fs::write(dst.join("A.crop.amba"), "keep").unwrap();
        let plan = scope.plan(&roots, &dst).unwrap();
        assert_eq!(plan.len(), 2);
        assert!(!plan[0].conflict && plan[1].conflict);
        let choices = [ConflictChoice::KeepBoth; 2];
        scope.execute(&roots, &dst, &plan, &choices, false).unwrap();
        for ext in ["jpg", "amba"] {
            assert_eq!(fs::read_to_string(dst.join(format!("A.crop (1).{ext}"))).unwrap(), format!("A.crop.{ext}"));
        }
        assert_eq!(fs::read_to_string(dst.join("A.crop.amba")).unwrap(), "keep");
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 4);
        let unrelated = TransferScope::Clipboard([(file("A.crop.jpg"), vec![file("B.jpg")])].into());
        assert!(unrelated.plan(&roots, &dst).is_err());
    }

    #[test]
    fn explorer_move_only_replaces_the_selected_file() {
        let (_source, src) = crate::test_dir();
        let (_destination, dst) = crate::test_dir();
        for dir in [&src, &dst] {
            fs::write(dir.join("shot.jpg"), b"old").unwrap();
            fs::write(dir.join("shot.xmp"), b"metadata").unwrap();
        }
        fs::write(src.join("shot.jpg"), b"new").unwrap();
        let files = [ui_path(&src.join("shot.jpg"))];
        let scope = TransferScope::Clipboard(HashMap::new());
        let plan = scope.plan(&files, &dst).unwrap();
        assert_eq!(plan[0].members.len(), 1);
        assert!(plan[0].obsolete.is_empty());
        let result = scope.execute(&files, &dst, &plan, &[ConflictChoice::Replace], true).unwrap();
        assert!(result.partial_failure.is_none());
        assert!(!src.join("shot.jpg").exists());
        assert_eq!(fs::read(dst.join("shot.jpg")).unwrap(), b"new");
        for dir in [&src, &dst] {
            assert_eq!(fs::read(dir.join("shot.xmp")).unwrap(), b"metadata");
        }
    }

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
            let plan = TransferScope::Photos.plan(&paths, dst.path()).unwrap();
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
        let plan = TransferScope::Photos.plan(&paths, dst.path()).unwrap();
        assert_eq!(plan[0].obsolete.len(), 1);
        fs::write(dst.path().join("a.jpeg"), "sibling").unwrap();
        let replace = [ConflictChoice::Replace];
        assert!(matches!(
            TransferScope::Photos.execute(&paths, dst.path(), &plan, &replace, false),
            Err(TransferError::ReviewChanged)
        ));
        let plan = TransferScope::Photos.plan(&paths, dst.path()).unwrap();
        assert!(plan[0].obsolete.is_empty());
        TransferScope::Photos.execute(&paths, dst.path(), &plan, &replace, false).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(&sidecar).unwrap(), b"shared");

        fs::write(&incoming, "different").unwrap();
        fs::write(src.path().join("a.XMP"), "private").unwrap();
        let plan = TransferScope::Photos.plan(&paths, dst.path()).unwrap();
        assert!(matches!(
            TransferScope::Photos.execute(&paths, dst.path(), &plan, &replace, true),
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
                let plan = prepare(&TransferScope::Photos, &paths, dst.path()).unwrap();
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
        let plan = TransferScope::Photos.plan(&paths, &dest).unwrap();
        let choices = [ConflictChoice::KeepBoth, ConflictChoice::Replace];
        assert!(TransferScope::Photos.execute(&paths, &dest, &plan, &choices, true).is_err());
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
        let plan = prepare(&TransferScope::Photos, &paths, dst.path()).unwrap();
        fs::write(src.path().join("b.jpg"), "modified later").unwrap();
        let result = execute(plan, dst.path(), &[ConflictChoice::KeepBoth; 2], true).unwrap();
        assert_eq!(result.outcomes.len(), 2);
        assert_eq!(result.outcomes[0].status, Status::Completed);
        assert_eq!(result.outcomes[1].code, Some("changed"));
        assert!(dst.path().join("a.jpg").exists());
        assert!(src.path().join("b.jpg").exists());
    }
}
