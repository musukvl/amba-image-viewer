//! A copied tree can change before a move finishes. Never recursively delete
//! the source after a copy. Remove only the entries we verified, bottom up.
use super::{Outcome, Path, PathBuf, change, delete_one, fs, revision};
use std::io::{self, Read};

pub(super) struct MoveGuard(Vec<(PathBuf, String)>);

impl MoveGuard {
    pub fn capture(source: &Path) -> io::Result<Self> {
        fn walk(path: &Path, entries: &mut Vec<(PathBuf, String)>) -> io::Result<()> {
            let info = fs::symlink_metadata(path)?;
            let stamp = revision(path);
            if info.is_dir() {
                for child in fs::read_dir(path)? {
                    walk(&child?.path(), entries)?;
                }
            }
            entries.push((path.to_owned(), stamp));
            Ok(())
        }
        let mut entries = Vec::new();
        walk(source, &mut entries)?;
        Ok(Self(entries))
    }

    fn cleanup(&self, source: &Path, dest: &Path) -> io::Result<()> {
        let mut checked = Vec::new();
        for (path, expected) in &self.0 {
            let copy = if path == source {
                dest.to_owned()
            } else {
                dest.join(path.strip_prefix(source).unwrap())
            };
            let kind = fs::symlink_metadata(path)?.file_type();
            let stamp = revision(&copy);
            if revision(path) != *expected || !same_contents(path, &copy, kind)? {
                return Err(io::Error::other(format!(
                    "Source or copy changed at {}",
                    path.display()
                )));
            }
            checked.push((copy, stamp, kind));
        }
        for ((path, expected), (copy, stamp, kind)) in self.0.iter().zip(checked) {
            change(|| {
                if kind.is_dir() {
                    // Child removals change directory timestamps. A new child must survive.
                    if !fs::symlink_metadata(&copy)?.is_dir()
                        || !fs::symlink_metadata(path)?.is_dir()
                    {
                        return Err(io::Error::other("Directory changed during move"));
                    }
                    fs::remove_dir(path)
                } else {
                    if revision(path) != *expected || revision(&copy) != stamp {
                        return Err(io::Error::other(
                            "Source or destination changed during move",
                        ));
                    }
                    delete_one(path, kind)
                }
            })?;
        }
        Ok(())
    }

    pub fn finish(&self, source: &Path, dest: &Path, result: &mut Outcome) {
        if let Err(e) = self.cleanup(source, dest) {
            result.fail(
                "cleanup",
                "sourceRetained",
                format!("Check the source and copy before retrying. {e}"),
            );
            result.recovery_paths.push(crate::folders::ui_path(source));
            result.recovery_paths.push(crate::folders::ui_path(dest));
        }
    }
}

fn same_contents(a: &Path, b: &Path, kind: fs::FileType) -> io::Result<bool> {
    let other = fs::symlink_metadata(b)?;
    if kind.is_symlink() {
        return Ok(other.is_symlink() && fs::read_link(a)? == fs::read_link(b)?);
    }
    if kind.is_dir() {
        return Ok(other.is_dir());
    }
    if !kind.is_file() || !other.is_file() {
        return Ok(false);
    }
    let (mut original, mut copy) = (fs::File::open(a)?, fs::File::open(b)?);
    let mut left = vec![0; 128 * 1024];
    let mut right = vec![0; left.len()];
    loop {
        let n = original.read(&mut left)?;
        if n == 0 {
            return Ok(copy.read(&mut right)? == 0);
        }
        copy.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}
