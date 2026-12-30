use std::{path::PathBuf, sync::Mutex};

#[cfg(not(windows))]
use arboard::{Clipboard, Error};
#[cfg(windows)]
use clipboard_win::{Clipboard, empty, formats, is_format_avail, raw, register_format, seq_num};

use crate::{folders, ops};

#[cfg(windows)]
const DROPEFFECT_MOVE: u32 = 2;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardFiles {
    pub sources: Vec<String>,
    cut_sequence: Option<u32>,
}

#[derive(Default)]
#[cfg_attr(windows, derive(Clone))]
pub struct FileClipboard {
    // On X11 the owner must keep serving the file list after Copy returns.
    #[cfg(not(windows))]
    handle: Mutex<Option<Clipboard>>,
    // Only a cut published or observed by this process may be consumed.
    #[cfg(windows)]
    cut_sequence: std::sync::Arc<Mutex<Option<u32>>>,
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
        {
            let sequence = self.write_windows(&paths, cut)?;
            if let Some(id) = sequence {
                let clipboard = self.clone();
                if let Err(err) = std::thread::Builder::new()
                    .name("clipboard-cut".into())
                    .spawn(move || clipboard.watch_cut(id, paths))
                {
                    self.check_cut(id, true)?;
                    return Err(err.to_string());
                }
            }
            Ok(sequence)
        }
        #[cfg(not(windows))]
        self.access(|clipboard| clipboard.set().file_list(&paths))
            .map(|_| None)
    }

    #[cfg(windows)]
    fn write_windows(&self, paths: &[PathBuf], cut: bool) -> Result<Option<u32>, String> {
        const DROPEFFECT_COPY: u32 = 1;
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
    fn watch_cut(&self, sequence: u32, paths: Vec<PathBuf>) {
        use notify::{RecursiveMode, Watcher};
        use std::{collections::HashSet, sync::mpsc, time::Duration};

        // Explorer can move CF_HDROP files without changing the clipboard.
        // Watch the original directories even if the viewer navigates away.
        let parents: HashSet<_> = paths.iter().filter_map(|path| path.parent()).collect();
        let (wake, events) = mpsc::sync_channel(1);
        let mut watcher = notify::recommended_watcher(move |_| {
            let _ = wake.try_send(());
        })
        .ok();
        let watching = watcher.as_mut().is_some_and(|watcher| {
            parents
                .iter()
                .all(|dir| watcher.watch(dir, RecursiveMode::NonRecursive).is_ok())
        });
        while seq_num().map(|n| n.get()) == Some(sequence) {
            // Check immediately after subscribing to cover a very fast paste.
            if sources_gone(&paths) && parents.iter().all(|dir| dir.is_dir()) {
                // check_cut compares again with the clipboard open. If another
                // process has it locked, retry without holding the clipboard.
                if self.check_cut(sequence, true).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if watching {
                if events.recv_timeout(Duration::from_secs(2)).is_ok() {
                    // Coalesce bursts from moving several files as one batch.
                    std::thread::sleep(Duration::from_millis(25));
                }
            } else {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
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
    fn files(&self) -> Result<(Vec<PathBuf>, Option<u32>), String> {
        let mut tracked = self
            .cut_sequence
            .lock()
            .map_err(|_| "Clipboard unavailable")?;
        let _clipboard = Clipboard::new_attempts(10).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        if is_format_avail(formats::CF_HDROP) {
            raw::get_file_list_path(&mut files).map_err(|e| e.to_string())?;
        }
        // Read both formats under one lock. Only an explicit move can remove
        // originals. Explorer's Copy advertises COPY | LINK (5).
        let mut bytes = [0; 4];
        let moving = !files.is_empty()
            && register_format("Preferred DropEffect").is_some_and(|format| {
                is_format_avail(format.get())
                    && raw::get(format.get(), &mut bytes).ok() == Some(4)
                    && u32::from_le_bytes(bytes) == DROPEFFECT_MOVE
            });
        let sequence = if moving {
            Some(seq_num().ok_or("Cannot track clipboard changes")?.get())
        } else {
            None
        };
        *tracked = sequence;
        Ok((files, sequence))
    }

    #[cfg(not(windows))]
    fn files(&self) -> Result<(Vec<PathBuf>, Option<u32>), String> {
        self.access(|clipboard| match clipboard.get().file_list() {
            Err(Error::ContentNotAvailable) => Ok(Vec::new()),
            result => result,
        })
        .map(|files| (files, None))
    }

    pub fn read(&self) -> Result<ClipboardFiles, String> {
        let (files, cut_sequence) = self.files()?;
        if cut_sequence.is_some()
            && files.iter().any(|path| {
                !path.is_absolute() || path.file_name().is_none() || path.to_str().is_none()
            })
        {
            return Err("Cannot move this clipboard selection".into());
        }
        let sources = files
            .into_iter()
            .filter(|path| path.is_absolute() && path.file_name().is_some())
            .map(|path| folders::ui_path(&folders::simplify_path(path)))
            .collect::<Vec<_>>();
        // A Windows cut is the exact set of files selected in Explorer.
        let sources = if cut_sequence.is_some() {
            sources
        } else {
            ops::independent_sources(&sources)
        };
        Ok(ClipboardFiles {
            sources,
            cut_sequence,
        })
    }
}

#[cfg(any(windows, test))]
fn sources_gone(paths: &[PathBuf]) -> bool {
    !paths.is_empty() && paths.iter().all(|path| {
        matches!(path.symlink_metadata(), Err(err) if err.kind() == std::io::ErrorKind::NotFound)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_finishes_only_after_all_sources_leave_their_original_paths() {
        let (_root, dir) = crate::test_dir();
        let paths = [
            dir.join("photo.jpg"),
            dir.join("photo.xmp"),
            dir.join("album"),
        ];
        std::fs::write(&paths[0], b"jpg").unwrap();
        std::fs::write(&paths[1], b"xmp").unwrap();
        std::fs::create_dir(&paths[2]).unwrap();
        assert!(!sources_gone(&[]));
        for (i, source) in paths.iter().enumerate() {
            assert!(!sources_gone(&paths));
            std::fs::rename(source, dir.join(format!("moved-{i}"))).unwrap();
        }
        assert!(sources_gone(&paths));
    }
}
