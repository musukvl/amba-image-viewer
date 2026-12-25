use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{BHID_EnumItems, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN},
    },
    core::{GUID, PWSTR, Result},
};

// Each backend request has its own thread. Keep shell objects inside that thread.
pub fn apartment<T>(run: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let result = run();
    unsafe { CoUninitialize() };
    result
}

pub fn known_folder(id: &GUID) -> Result<IShellItem> {
    unsafe { SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None) }
}

pub fn children(parent: &IShellItem, mut visit: impl FnMut(IShellItem)) -> Result<()> {
    let items: IEnumShellItems = unsafe { parent.BindToHandler(None, &BHID_EnumItems)? };
    loop {
        let mut next = [None];
        unsafe { items.Next(&mut next, None)? };
        let [Some(item)] = next else { break };
        visit(item);
    }
    Ok(())
}

pub fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe { take_string(item.GetDisplayName(kind).ok()?) }
}

// SAFETY: value must be an owned NUL-terminated string allocated by the shell.
pub unsafe fn take_string(value: PWSTR) -> Option<String> {
    if value.is_null() {
        return None;
    }
    unsafe {
        let result = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast()));
        result
    }
}
