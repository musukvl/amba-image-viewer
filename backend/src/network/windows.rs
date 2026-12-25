use super::{is_visible_share, parse_unc_path};
use ::windows::{
    Win32::{
        NetworkManagement::{NetManagement::NetApiBufferFree, WNet::WNetGetConnectionW},
        Storage::FileSystem::{
            GetLogicalDrives, NetShareEnum, SHARE_INFO_1, STYPE_DISKTREE, STYPE_MASK,
        },
        UI::Shell::{FOLDERID_NetworkFolder, SIGDN_DESKTOPABSOLUTEPARSING},
    },
    core::{HSTRING, PCWSTR, PWSTR, Result as WindowsResult},
};
use crate::shell;

fn explorer_hosts() -> WindowsResult<Vec<String>> {
    let mut hosts = Vec::new();
    let network = shell::known_folder(&FOLDERID_NetworkFolder)?;
    shell::children(&network, |item| {
        if let Some(server) = shell::name(&item, SIGDN_DESKTOPABSOLUTEPARSING)
            .and_then(|path| parse_unc_path(&path))
        {
            hosts.push(server.host);
        }
    })?;
    Ok(hosts)
}

pub(super) fn hosts(mapped_only: bool) -> Result<Vec<String>, String> {
    // Mapped drives can still work when network discovery is disabled.
    let mut hosts = Vec::new();
    let drives = unsafe { GetLogicalDrives() };
    for letter in b'A'..=b'Z' {
        if drives & (1 << (letter - b'A')) == 0 {
            continue;
        }
        let local = [letter as u16, b':' as u16, 0];
        let mut remote = [0u16; 1024];
        let mut len = remote.len() as u32;
        // SAFETY: local is NUL-terminated and len is the capacity in UTF-16 units.
        let status = unsafe {
            WNetGetConnectionW(PCWSTR(local.as_ptr()), Some(PWSTR(remote.as_mut_ptr())), &mut len)
        };
        if status.is_ok() {
            let end = remote.iter().position(|&c| c == 0).unwrap_or(remote.len());
            if let Some(share) = parse_unc_path(&String::from_utf16_lossy(&remote[..end])) {
                hosts.push(share.host);
            }
        }
    }
    if mapped_only {
        return Ok(hosts);
    }

    match shell::apartment(explorer_hosts) {
        Ok(computers) => hosts.extend(computers),
        Err(err) if hosts.is_empty() => return Err(format!("Could not list network devices: {err}")),
        Err(_) => {}
    }
    Ok(hosts)
}

pub(super) fn shares(host: &str) -> Result<Vec<String>, String> {
    let server = HSTRING::from(format!(r"\\{host}"));
    let mut buffer = std::ptr::null_mut();
    let (mut count, mut total) = (0, 0);
    let mut names = Vec::new();
    // SAFETY: level 1 returns count SHARE_INFO_1 records. Copy the names before
    // releasing the single NetAPI allocation, including on partial results.
    let status = unsafe {
        let status = NetShareEnum(&server, 1, &mut buffer, u32::MAX, &mut count, &mut total, None);
        if !buffer.is_null() {
            let shares = std::slice::from_raw_parts(buffer.cast::<SHARE_INFO_1>(), count as usize);
            for share in shares {
                if share.shi1_type.0 & STYPE_MASK.0 == STYPE_DISKTREE.0 {
                    if let Ok(name) = share.shi1_netname.to_string() {
                        if is_visible_share(&name) {
                            names.push(name);
                        }
                    }
                }
            }
            NetApiBufferFree(Some(buffer.cast()));
        }
        status
    };
    if status != 0 {
        let error = std::io::Error::from_raw_os_error(status as i32);
        return Err(format!("Could not list shares on {host}: {error}"));
    }
    Ok(names)
}
