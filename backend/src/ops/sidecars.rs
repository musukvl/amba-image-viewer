//! Source operations respect actual readers. At the destination even a new
//! sidecar can affect an existing photo, so reserve potential names too.

use super::*;
use crate::folder_cache::Directory;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct SourceSidecars {
    retained: HashSet<PathBuf>,
    selected_readers: HashMap<PathBuf, Vec<PathBuf>>,
}

impl SourceSidecars {
    pub(super) fn new<'a>(
        directories: impl IntoIterator<Item = &'a Directory>,
        selected: &HashSet<&Path>,
    ) -> Self {
        let mut result = Self::default();
        for (sidecar, reader) in directories.into_iter().flat_map(Directory::sidecar_readers) {
            if !selected.contains(sidecar) {
                continue;
            }
            if selected.contains(reader) {
                result
                    .selected_readers
                    .entry(sidecar.to_owned())
                    .or_default()
                    .push(reader.to_owned());
            } else {
                result.retained.insert(sidecar.to_owned());
            }
        }
        result
    }

    pub(super) fn retains(&self, path: &Path) -> bool {
        self.retained.contains(path)
    }

    // Indices in the review include the primary at position zero.
    pub(super) fn copy_only(&self, unit: &TransferUnit) -> Vec<usize> {
        unit.members()
            .enumerate()
            .skip(1)
            .filter_map(|(i, path)| self.retains(path).then_some(i))
            .collect()
    }

    // Each companion has a single owner after source grouping. Readers in
    // other units can still be skipped or fail after the plan is confirmed.
    pub(super) fn take_other_readers(
        &mut self,
        unit: &TransferUnit,
    ) -> HashMap<PathBuf, Vec<PathBuf>> {
        let mut others = HashMap::new();
        for extra in &unit.extras {
            if let Some(mut paths) = self.selected_readers.remove(extra) {
                paths.retain(|p| p != &unit.primary && !unit.extras.contains(p));
                if !paths.is_empty() {
                    others.insert(extra.clone(), paths);
                }
            }
        }
        others
    }
}

#[derive(Default)]
pub(super) struct DestinationReaders(HashMap<OsString, Vec<OsString>>);

impl DestinationReaders {
    pub(super) fn new(dir: &Directory) -> Self {
        let mut readers = Self::default();
        for entry in dir.entries.iter().filter(|e| e.is_jpeg) {
            let path = &entry.native;
            let name = path.file_name().unwrap();
            for stem in [
                name,
                path.file_stem().unwrap(),
                crate::photoshot::capture(path),
            ] {
                let paths = readers.0.entry(Self::key(stem)).or_default();
                if paths.last().map(OsString::as_os_str) != Some(name) {
                    paths.push(name.to_owned());
                }
            }
        }
        readers
    }

    fn key(stem: &OsStr) -> OsString {
        if cfg!(windows) {
            stem.to_ascii_lowercase()
        } else {
            stem.to_owned()
        }
    }

    fn users(&self, name: &OsStr) -> &[OsString] {
        let path = Path::new(name);
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xmp"))
        {
            return &[];
        }
        self.0
            .get(&Self::key(path.file_stem().unwrap()))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn reserved(&self, name: &OsStr) -> bool {
        !self.users(name).is_empty()
    }

    pub(super) fn shared_outside(&self, name: &OsStr, unit: &TransferUnit) -> bool {
        self.users(name).iter().any(|reader| {
            !unit.members().any(|member| {
                let source = member.file_name().unwrap();
                source == reader || (cfg!(windows) && source.eq_ignore_ascii_case(reader))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sidecar_can_affect_processed_jpeg_but_not_named_edit() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        for name in ["a.ARW.jpg", "b.small.jpg"] {
            fs::write(path.join(name), name).unwrap();
        }
        let dir = crate::folder_cache::open_directory(path, true).unwrap();
        assert_eq!(dir.sidecar_readers().count(), 0);
        let readers = DestinationReaders::new(&dir);
        for name in ["a.XmP", "a.ARW.xmp", "a.ARW.jpg.xmp", "b.small.xmp"] {
            assert!(readers.reserved(OsStr::new(name)), "{name}");
        }
        for name in ["a.jpg", "b.xmp", "b.jpg.xmp"] {
            assert!(!readers.reserved(OsStr::new(name)), "{name}");
        }
    }

    #[test]
    fn selecting_another_reader_changes_retention_to_a_runtime_check() {
        let root = tempfile::tempdir().unwrap();
        let path = crate::folders::canonical_directory(root.path()).unwrap();
        let primary = path.join("a.jpg");
        let extra = path.join("a.XMP");
        let reader = path.join("a.ARW.jpg");
        for file in [&primary, &extra, &reader] {
            fs::write(file, "data").unwrap();
        }
        let dir = crate::folder_cache::open_directory(&path, true).unwrap();
        let unit = indexed_unit(&primary, &dir);
        let mut selected = unit.members().collect::<HashSet<_>>();
        let mut sidecars = SourceSidecars::new([dir.as_ref()], &selected);
        assert_eq!(sidecars.copy_only(&unit), [1]);
        assert!(sidecars.take_other_readers(&unit).is_empty());
        selected.insert(&reader);
        let mut all = SourceSidecars::new([dir.as_ref()], &selected);
        assert!(all.copy_only(&unit).is_empty());
        assert_eq!(all.take_other_readers(&unit)[&extra], [reader]);
    }
}
