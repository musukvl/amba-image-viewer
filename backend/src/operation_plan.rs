use crate::photoshot::Photoshot;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoice {
    Replace,
    Skip,
    KeepBoth,
}

pub fn validate_name(name: &str) -> Result<&str, String> {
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

// Compare native stems without decoding arbitrary Unix bytes. Only the known
// extension chain needs to be text, including .ARW.jpg and .jpg.xmp.
fn suffix<'a>(member: &'a Path, stem: &OsStr) -> Option<&'a str> {
    let name = member.file_name()?.as_encoded_bytes();
    let prefix = stem.as_encoded_bytes();
    if !name.get(..prefix.len())?.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = std::str::from_utf8(&name[prefix.len()..]).ok()?;
    rest.starts_with('.').then_some(rest)
}

pub fn extra_dest_name(
    extra: &Path,
    old_primary: &Path,
    new_primary_name: impl AsRef<OsStr>,
) -> OsString {
    let new = Path::new(new_primary_name.as_ref());
    let original = extra.file_name().unwrap();
    if new.file_name() == old_primary.file_name() {
        return original.to_owned();
    }
    let Some(rest) = suffix(extra, old_primary.file_stem().unwrap()) else {
        return original.to_owned();
    };
    let mut name = new.file_stem().unwrap().to_owned();
    name.push(rest);
    name
}

fn looks_like_file_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "jpg" | "jpeg" | "jpe" | "arw" | "png" | "gif" | "webp" | "xmp" | "tif" | "tiff" | "txt"
    )
}

pub fn numbered_name_for(name: impl AsRef<OsStr>, index: u32, is_dir: bool) -> OsString {
    let name = name.as_ref();
    if index == 0 {
        return name.to_owned();
    }
    let path = Path::new(name);
    let ext = path
        .extension()
        .and_then(OsStr::to_str)
        .filter(|ext| !is_dir && looks_like_file_extension(ext));
    let mut out = if ext.is_some() {
        path.file_stem().unwrap()
    } else {
        name
    }
    .to_owned();
    out.push(format!(" ({index})"));
    if let Some(ext) = ext {
        out.push(format!(".{ext}"));
    }
    out
}

pub fn rename_members(shot: &Photoshot, new_stem: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let old_stem = shot.stem();
    shot.group_files()
        .map(|member| {
            let rest = suffix(&member.path, old_stem)
                .ok_or("A photoshot member has an unexpected name")?;
            Ok((
                member.path.clone(),
                member.path.with_file_name(format!("{new_stem}{rest}")),
            ))
        })
        .collect()
}

pub(crate) struct TransferUnit {
    pub primary: PathBuf,
    pub extras: Vec<PathBuf>,
}

impl TransferUnit {
    pub fn members(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.primary.as_path()).chain(self.extras.iter().map(PathBuf::as_path))
    }
}

pub(crate) fn group_sidecars(units: Vec<(String, TransferUnit)>) -> Vec<(String, TransferUnit)> {
    // Two JPEG cards can have one physical sidecar. Give them one
    // conflict decision and one stem so Keep both also stays consistent.
    let mut groups: Vec<(String, TransferUnit)> = Vec::new();
    let mut owners: HashMap<PathBuf, usize> = HashMap::new();
    for (raw, unit) in units {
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
    groups
}

pub(crate) fn selection_members(
    units: Vec<(String, TransferUnit)>,
    retain: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for (_, unit) in units {
        let extras = unit.extras.into_iter().filter(|path| !retain(path));
        for path in std::iter::once(unit.primary).chain(extras) {
            if seen.insert(path.clone()) {
                paths.push(path);
            }
        }
    }
    paths
}

pub fn transfer_choice(
    same_target: bool,
    moving: bool,
    reviewed_conflict: bool,
    overlap: bool,
    choice: ConflictChoice,
) -> Option<ConflictChoice> {
    if same_target {
        Some(if moving {
            ConflictChoice::Skip
        } else {
            ConflictChoice::KeepBoth
        })
    } else if reviewed_conflict && choice == ConflictChoice::Skip {
        Some(ConflictChoice::Skip)
    } else if overlap {
        // A prior Replace cannot authorize overwriting an earlier unit in this batch.
        Some(ConflictChoice::KeepBoth)
    } else {
        reviewed_conflict.then_some(choice)
    }
}

pub fn require_confirmation<'a, T: PartialEq + 'a>(
    actual: impl Iterator<Item = &'a T>,
    reviewed: &[T],
) -> Result<(), String> {
    if actual.eq(reviewed) {
        Ok(())
    } else {
        Err("The selection changed. Review the files again before deleting.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_sidecars_have_one_decision_and_are_retained_only_for_remaining_readers() {
        let unit = |name: &str| {
            (
                name.into(),
                TransferUnit {
                    primary: name.into(),
                    extras: vec!["a.xmp".into()],
                },
            )
        };
        let groups = || group_sidecars(vec![unit("a.jpg"), unit("a.jpeg")]);
        assert_eq!(groups().len(), 1);
        assert_eq!(
            selection_members(groups(), |_| false),
            ["a.jpg", "a.jpeg", "a.xmp"].map(PathBuf::from)
        );
        assert_eq!(
            selection_members(groups(), |p| p == Path::new("a.xmp")),
            ["a.jpg", "a.jpeg"].map(PathBuf::from)
        );
    }

    #[test]
    fn newly_claimed_names_cannot_be_replaced() {
        use ConflictChoice::*;
        assert_eq!(
            transfer_choice(false, true, true, true, Replace),
            Some(KeepBoth)
        );
        assert_eq!(transfer_choice(false, true, true, true, Skip), Some(Skip));
        assert_eq!(
            transfer_choice(false, false, false, true, Skip),
            Some(KeepBoth)
        );
    }

    #[test]
    fn decisions_do_not_need_files() {
        use ConflictChoice::*;
        assert_eq!(
            transfer_choice(true, false, true, false, Replace),
            Some(KeepBoth)
        );
        assert_eq!(
            transfer_choice(true, true, true, false, Replace),
            Some(Skip)
        );
        assert_eq!(transfer_choice(false, true, false, false, Replace), None);
        assert_eq!(
            transfer_choice(false, true, true, false, Replace),
            Some(Replace)
        );
        assert!(require_confirmation(["new"].iter(), &["old"]).is_err());
        assert_eq!(
            extra_dest_name(Path::new("x.ARW.jpg"), Path::new("x.ARW"), "y.ARW"),
            "y.ARW.jpg"
        );
        assert!(validate_name("../wrong").is_err());
    }
}
