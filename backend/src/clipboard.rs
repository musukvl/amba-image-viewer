use std::{path::PathBuf, sync::Mutex};

#[cfg(not(windows))]
use arboard::{Clipboard, Error};
#[cfg(windows)]
use clipboard_win::{Clipboard, empty, formats, is_format_avail, raw, register_format, seq_num};

use crate::{folders, ops};

#[derive(Default)]
pub struct FileClipboard {
    // On X11 the owner must keep serving the file list after Copy returns.
    #[cfg(not(windows))]
    handle: Mutex<Option<Clipboard>>,
    // Only the exact cut published by this process may be consumed by Amba.
    #[cfg(windows)]
    cut_sequence: Mutex<Option<u32>>,
}

impl FileClipboard {
    #[cfg(not(windows))]
    fn access<T>(
        &self,
        action: impl FnOnce(&mut Clipboard) -> Result<T, Error>,
    ) -> Result<T, String> {
        let mut handle = self.handle.lock().map_err(|_| "Clipboard unavailable")?;
        if handle.is_none() {
            *handle = Some(Clipboard::new().map_err(|err| err.to_string())?);
        }
        action(handle.as_mut().unwrap()).map_err(|err| err.to_string())
    }

    pub fn write(&self, sources: &[String], cut: bool) -> Result<Option<u32>, String> {
        if cut && !cfg!(windows) {
            return Err("Cut requires the internal clipboard".into());
        }
        let paths = ops::clipboard_paths(sources, cut)?;
        if paths.is_empty()
            || paths.iter().any(|p| {
                !p.is_absolute()
                    || p.is_symlink()
                    || p.to_str().is_none()
                    || (cut && !crate::storage::can_replace(p))
            })
        {
            return Err("Selection requires the internal clipboard".into());
        }
        #[cfg(windows)]
        return self.write_windows(&paths, cut);
        #[cfg(not(windows))]
        self.access(|clipboard| clipboard.set().file_list(&paths))
            .map(|_| None)
    }

    #[cfg(windows)]
    fn write_windows(&self, paths: &[PathBuf], cut: bool) -> Result<Option<u32>, String> {
        const DROPEFFECT_COPY: u32 = 1;
        const DROPEFFECT_MOVE: u32 = 2;
        let names: Vec<_> = paths.iter().map(|p| p.to_str().unwrap()).collect();
        let effect = register_format("Preferred DropEffect").ok_or("Unknown drop effect")?;
        let action = if cut {
            DROPEFFECT_MOVE
        } else {
            DROPEFFECT_COPY
        };
        let mut owned = self
            .cut_sequence
            .lock()
            .map_err(|_| "Clipboard unavailable")?;
        let _clipboard = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        // Replace all formats together so Explorer cannot reuse an old cut effect.
        empty()
            .and_then(|_| raw::set_file_list(&names))
            .and_then(|_| raw::set_without_clear(effect.get(), &action.to_le_bytes()))
            .map_err(|e| e.to_string())?;
        *owned = None;
        if cut {
            let Some(sequence) = seq_num() else {
                empty().map_err(|e| e.to_string())?;
                return Err("Cannot track clipboard changes".into());
            };
            *owned = Some(sequence.get());
        }
        Ok(*owned)
    }

    #[cfg(windows)]
    pub fn check_cut(&self, sequence: u32, clear: bool) -> Result<bool, String> {
        let mut owned = self
            .cut_sequence
            .lock()
            .map_err(|_| "Clipboard unavailable")?;
        if *owned != Some(sequence) {
            return Ok(false);
        }
        // Hold the clipboard across comparison and clear. Even copying the same
        // paths again in another application supersedes this move.
        let _clipboard = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        if seq_num().map(|n| n.get()) != *owned {
            *owned = None;
            return Ok(false);
        }
        if clear {
            empty().map_err(|e| e.to_string())?;
            *owned = None;
        }
        Ok(true)
    }

    #[cfg(windows)]
    fn files(&self) -> Result<Vec<PathBuf>, String> {
        let _clipboard = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        if is_format_avail(formats::CF_HDROP) {
            raw::get_file_list_path(&mut files).map_err(|e| e.to_string())?;
        }
        Ok(files)
    }

    #[cfg(not(windows))]
    fn files(&self) -> Result<Vec<PathBuf>, String> {
        self.access(|clipboard| match clipboard.get().file_list() {
            Err(Error::ContentNotAvailable) => Ok(Vec::new()),
            result => result,
        })
    }

    pub fn read(&self) -> Result<Vec<String>, String> {
        let sources = self
            .files()?
            .into_iter()
            .filter(|path| path.is_absolute() && path.file_name().is_some())
            .map(|path| folders::ui_path(&folders::simplify_path(path)))
            .collect::<Vec<_>>();
        // The UI handles conflicts one at a time. Collapse paired files before that loop.
        Ok(ops::independent_sources(&sources))
    }
}
