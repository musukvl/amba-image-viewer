//! Keep source handles inside the read call. Windows can reject replacement of
//! an open destination even if its handle allows FILE_SHARE_DELETE.
use std::{fs, io::{self, Read}, path::Path};

#[cfg(windows)]
static ACCESS: std::sync::RwLock<()> = std::sync::RwLock::new(());

// Scope the guard to the actual filesystem call, never a scan, decode or retry delay.
pub fn change<T>(operation: impl FnOnce() -> T) -> T {
    #[cfg(windows)]
    let _guard = ACCESS.write().unwrap_or_else(|e| e.into_inner());
    operation()
}

pub fn read_with<T>(
    path: &Path,
    read: impl FnOnce(&mut dyn Read) -> io::Result<T>,
) -> io::Result<T> {
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(path) {
        return read(&mut crate::onedrive::reader(path)?);
    }
    #[cfg(windows)]
    let _guard = ACCESS.read().unwrap_or_else(|e| e.into_inner());
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};
        options.share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0);
    }
    let mut file = options.open(path)?;
    read(&mut file)
}

pub fn bytes(path: &Path) -> io::Result<Vec<u8>> {
    read_with(path, |file| {
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        Ok(data)
    })
}

pub fn text(path: &Path) -> io::Result<String> {
    read_with(path, |file| {
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        Ok(text)
    })
}

pub fn prefix(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    read_with(path, |file| {
        let mut data = Vec::new();
        file.take(limit as u64).read_to_end(&mut data)?;
        Ok(data)
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{os::windows::fs::OpenOptionsExt, sync::mpsc, thread, time::Duration};

    #[test]
    fn a_replacement_waits_for_the_read_but_not_for_the_preview() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        let updated = dir.path().join("new.jpg");
        fs::write(&photo, b"before").unwrap();
        fs::write(&updated, b"after").unwrap();
        let (opened, ready) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let (finished, result) = mpsc::channel();
        thread::scope(|scope| {
            let source = &photo;
            let reader = scope.spawn(move || {
                read_with(source, |file| {
                    opened.send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(5)).unwrap();
                    let mut pixels = Vec::new();
                    file.read_to_end(&mut pixels)?;
                    Ok(pixels)
                }).unwrap()
            });
            ready.recv().unwrap();
            scope.spawn(move || {
                finished.send(change(|| fs::rename(updated, source))).unwrap();
            });
            assert!(result.recv_timeout(Duration::from_millis(50)).is_err());
            release.send(()).unwrap();
            let preview = reader.join().unwrap();
            result.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
            fs::File::options().read(true).write(true).share_mode(0).open(source).unwrap();
            assert_eq!(preview, b"before");
            assert_eq!(fs::read(source).unwrap(), b"after");
        });
    }
}

pub fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.into_temp_path().persist(path).map_err(|e| e.error)
}
