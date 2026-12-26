use std::path::Path;

pub fn show(path: &Path, owner: Option<usize>) -> Result<(), String> {
    if !path.is_absolute() || !path.is_file() {
        return Err("Open with requires an accessible file".into());
    }
    choose(path, owner)
}

#[cfg(windows)]
fn choose(path: &Path, owner: Option<usize>) -> Result<(), String> {
    use windows::{
        Win32::{
            Foundation::{ERROR_CANCELLED, E_ABORT, HWND},
            UI::{
                Shell::{OAIF_EXEC, OPENASINFO, SHOpenWithDialog},
                WindowsAndMessaging::{
                    GetForegroundWindow, IsIconic, IsWindowVisible, SetForegroundWindow,
                },
            },
        },
        core::{HSTRING, PCWSTR},
    };

    let file = HSTRING::from(path.as_os_str());
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        oaifInFlags: OAIF_EXEC,
        ..Default::default()
    };
    let parent = owner.map(|handle| HWND(handle as *mut _));
    crate::shell::apartment(|| {
        // The UTF-16 filename stays alive until the modal Shell call returns.
        unsafe { SHOpenWithDialog(parent, &info) }
    })
    .or_else(|err| {
        if err.code() == ERROR_CANCELLED.to_hresult() || err.code() == E_ABORT {
            // The shell normally reactivates the owner. Only fill a focus gap
            // on cancellation, never take focus from another application.
            if let Some(hwnd) = parent {
                unsafe {
                    if GetForegroundWindow().0.is_null()
                        && IsWindowVisible(hwnd).as_bool()
                        && !IsIconic(hwnd).as_bool()
                    {
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
            Ok(())
        } else {
            Err(format!("Could not open the Windows app chooser: {err}"))
        }
    })
}

#[cfg(target_os = "macos")]
fn choose(path: &Path, _owner: Option<usize>) -> Result<(), String> {
    use std::process::Command;
    let choice = Command::new("/usr/bin/osascript")
        .args(["-e", r#"try
    return POSIX path of (choose application with prompt "Open with" as alias)
on error number -128
    return ""
end try"#])
        .output()
        .map_err(|err| format!("Could not start the app chooser: {err}"))?;
    if !choice.status.success() {
        return Err(String::from_utf8_lossy(&choice.stderr).into_owned());
    }
    let app = String::from_utf8(choice.stdout).map_err(|err| err.to_string())?;
    let app = app.trim_end_matches('\n');
    if app.is_empty() {
        return Ok(());
    }
    let result = Command::new("/usr/bin/open")
        .arg("-a")
        .arg(app)
        .arg(path)
        .output()
        .map_err(|err| err.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn choose(path: &Path, _owner: Option<usize>) -> Result<(), String> {
    // Keep GTK's main loop separate from the backend worker threads. Pass the
    // filename as an argument, including when it contains shell metacharacters.
    let result = std::process::Command::new("/usr/bin/python3")
        .args(["-I", "-c", include_str!("open_with_gtk.py")])
        .arg(path)
        .output()
        .map_err(|err| format!("Could not start the GTK app chooser: {err}"))?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn refuses_directories_and_missing_files_before_launching_the_chooser() {
        let dir = tempfile::tempdir().unwrap();
        assert!(super::show(dir.path(), None).is_err());
        assert!(super::show(&dir.path().join("missing.ARW"), None).is_err());
    }
}
