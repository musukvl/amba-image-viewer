use std::sync::Mutex;

use arboard::{Clipboard, Error};

use crate::{folders, ops};

// On X11 the owner must keep serving the file list after the copy command returns.
#[derive(Default)]
pub struct FileClipboard(Mutex<Option<Clipboard>>);

impl FileClipboard {
    fn access<T, E: std::fmt::Display>(
        &self,
        action: impl FnOnce(&mut Clipboard) -> Result<T, E>,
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
        if paths.is_empty()
            || paths
                .iter()
                .any(|p| !p.is_absolute() || p.is_symlink() || p.to_str().is_none())
        {
            return Err("Selection requires the internal clipboard".into());
        }
        #[cfg(windows)]
        return self.access(|_| {
            use clipboard_win::{Clipboard, empty, raw, register_format};
            // arboard adds CF_HDROP to the previous owner's formats on Windows.
            // Replace them together so Explorer cannot reuse an old cut effect.
            let names: Vec<_> = paths.iter().map(|p| p.to_str().unwrap()).collect();
            let effect = register_format("Preferred DropEffect").ok_or("Unknown drop effect")?;
            let _clipboard = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
            const DROPEFFECT_COPY: u32 = 1;
            empty()
                .and_then(|_| raw::set_file_list(&names))
                .and_then(|_| raw::set_without_clear(effect.get(), &DROPEFFECT_COPY.to_le_bytes()))
                .map_err(|e| e.to_string())
        });
        #[cfg(not(windows))]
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
