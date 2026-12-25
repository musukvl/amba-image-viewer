use std::sync::Mutex;

use arboard::{Clipboard, Error};

use crate::{folders, ops};

// On X11 the owner must keep serving the file list after the copy command returns.
#[derive(Default)]
pub struct FileClipboard(Mutex<Option<Clipboard>>);

impl FileClipboard {
    fn access<T>(
        &self,
        action: impl FnOnce(&mut Clipboard) -> Result<T, Error>,
    ) -> Result<T, String> {
        let mut handle = self.0.lock().map_err(|_| "Clipboard unavailable")?;
        if handle.is_none() {
            *handle = Some(Clipboard::new().map_err(|err| err.to_string())?);
        }
        action(handle.as_mut().unwrap()).map_err(|err| err.to_string())
    }

    pub fn write(&self, sources: &[String]) -> Result<(), String> {
        let paths = ops::selection_paths(sources)?
            .iter()
            .map(|path| folders::decode_ui_path(path))
            .collect::<Vec<_>>();
        // arboard resolves symlinks and cannot round-trip non-UTF8 file URLs.
        if paths.is_empty() || paths.iter().any(|p| p.is_symlink() || p.to_str().is_none()) {
            return Err("Selection requires the internal clipboard".into());
        }
        self.access(|clipboard| clipboard.set().file_list(&paths))
    }

    pub fn read(&self) -> Result<Vec<String>, String> {
        let files = self.access(|clipboard| match clipboard.get().file_list() {
            Err(Error::ContentNotAvailable) => Ok(Vec::new()),
            result => result,
        })?;
        let sources = files
            .into_iter()
            .filter(|path| path.is_absolute() && path.file_name().is_some())
            .map(|path| folders::ui_path(&folders::simplify_path(path)))
            .collect::<Vec<_>>();
        // The UI handles conflicts one at a time. Collapse paired files before that loop.
        Ok(ops::independent_sources(&sources))
    }
}
