use std::{fs, io, path::Path};

// Windows SMB can report a brief sharing violation as access denied. Only retry
// the failed operation, never replay a whole shot or a partially written stream.
pub(crate) fn retry_io<T>(mut operation: impl FnMut(usize) -> io::Result<T>) -> io::Result<T> {
    let delays = [60, 120, 240, 480, 800];
    for (attempt, delay) in delays.into_iter().enumerate() {
        match operation(attempt) {
            Err(err) if cfg!(windows) && matches!(err.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    operation(delays.len())
}

pub(crate) fn update_jpeg(
    path: &Path,
    edit: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    if !crate::folders::is_jpeg_path(path) {
        return Err(format!("{} is not a JPEG", path.display()));
    }
    let jpeg = retry_io(|_| crate::photo_io::bytes(path))
        .map_err(|err| format!("Could not read JPEG: {err}"))?;
    let out = edit(&jpeg)?;
    replace_file(path, &out, Some(&jpeg))
}

// Stage beside the destination so a failed write cannot truncate an original.
pub(crate) fn replace_file(
    path: &Path,
    bytes: &[u8],
    original: Option<&[u8]>,
) -> Result<(), String> {
    use std::io::Write;
    if original == Some(bytes) {
        return Ok(());
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut tmp = retry_io(|_| tempfile::NamedTempFile::new_in(parent)).map_err(|err| {
        format!(
            "Could not create a temporary file in {}: {err}",
            parent.display()
        )
    })?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|err| format!("Could not write temporary file: {err}"))?;
    #[cfg(windows)]
    let mut hidden = false;
    if original.is_some() {
        let metadata = retry_io(|_| fs::symlink_metadata(path))
            .map_err(|err| format!("Could not check file attributes: {err}"))?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err("Cannot update a read-only file or link".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            hidden = metadata.file_attributes()
                & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN.0
                != 0;
        }
        #[cfg(unix)]
        // GVfs SMB reports a fixed mode and rejects even a no-op chmod.
        if tmp
            .as_file()
            .metadata()
            .map_err(|e| e.to_string())?
            .permissions()
            != metadata.permissions()
        {
            tmp.as_file()
                .set_permissions(metadata.permissions())
                .map_err(|err| format!("Could not preserve file permissions: {err}"))?;
        }
    }
    // Close the write handle before asking the server to rename the staged file.
    // A failed persist returns ownership of the same temporary path for retry.
    let mut staged = Some(tmp.into_temp_path());
    retry_io(|_| {
        if let Some(before) = original
            && crate::photo_io::bytes(path)? != before
        {
            return Err(io::Error::other(
                "File changed during save. Review it and try again.",
            ));
        }
        #[cfg(windows)]
        if hidden {
            // TempPath::persist resets all attributes to NORMAL on Windows.
            // Set the hidden bit before publication so a failed rename is retryable.
            use windows::{
                Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW},
                core::HSTRING,
            };
            let temp = staged.as_mut().unwrap();
            let name = HSTRING::from(temp.as_os_str());
            // The NUL-terminated path stays alive for the synchronous call.
            unsafe { SetFileAttributesW(&name, FILE_ATTRIBUTE_HIDDEN) }
                .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
            crate::photo_io::change(|| fs::rename(&*temp, path))?;
            temp.disable_cleanup(true);
            return Ok(());
        }
        let temp = staged
            .take()
            .expect("failed persist returns its temporary path");
        let result = crate::photo_io::change(|| {
            if original.is_some() {
                temp.persist(path)
            } else {
                temp.persist_noclobber(path)
            }
        });
        result.map_err(|err| {
            staged = Some(err.path);
            err.error
        })
    })
    .map_err(|err| {
        format!(
            "Could not {} file: {err}",
            if original.is_some() {
                "replace"
            } else {
                "create"
            }
        )
    })
}
