use crate::{
    folders::{is_jpeg_path, names_equal},
    photoshot::Photoshot,
};
use serde::Deserialize;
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

pub fn extra_dest_name(extra: &Path, old_primary: &Path, new_primary_name: &str) -> String {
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

pub fn rename_members(shot: &Photoshot, new_stem: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let path = &shot.path;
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
    Ok(moves)
}

pub fn transfer_choice(
    same_target: bool,
    moving: bool,
    conflicts: bool,
    choice: ConflictChoice,
) -> Option<ConflictChoice> {
    if same_target {
        Some(if moving {
            ConflictChoice::Skip
        } else {
            ConflictChoice::KeepBoth
        })
    } else {
        conflicts.then_some(choice)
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
    fn decisions_do_not_need_files() {
        use ConflictChoice::*;
        assert_eq!(transfer_choice(true, false, true, Replace), Some(KeepBoth));
        assert_eq!(transfer_choice(true, true, true, Replace), Some(Skip));
        assert_eq!(transfer_choice(false, true, false, Replace), None);
        assert_eq!(transfer_choice(false, true, true, Replace), Some(Replace));
        assert!(require_confirmation(["new"].iter(), &["old"]).is_err());
        assert_eq!(
            extra_dest_name(Path::new("x.ARW.jpg"), Path::new("x.ARW"), "y.ARW"),
            "y.ARW.jpg"
        );
        assert!(validate_name("../wrong").is_err());
    }
}
