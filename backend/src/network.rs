use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::folders::{self, FolderEntry, OpenFolderResult};

#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use std::process::Command;
#[cfg(not(windows))]
static HOST_CACHE: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);
static MOUNT_CACHE: Mutex<Option<(Instant, Vec<(String, String, String)>)>> = Mutex::new(None);
const MOUNT_CACHE_TTL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmbUrl {
    pub host: String,
    pub share: Option<String>,
    pub rest: Vec<String>,
}

pub fn looks_like_network_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    is_smb_url(trimmed) || is_unc_path(trimmed)
}

pub fn is_smb_url(raw: &str) -> bool {
    raw.trim().to_ascii_lowercase().starts_with("smb://")
}

pub fn is_unc_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if let Some(verbatim) = trimmed.strip_prefix(r"\\?\") {
        return verbatim.starts_with(r"UNC\");
    }
    trimmed.starts_with(r"\\") || trimmed.starts_with("//")
}

pub fn is_smb_server_url(raw: &str) -> bool {
    parse_network_url(raw)
        .map(|url| url.share.is_none())
        .unwrap_or(false)
}

pub fn parse_network_url(raw: &str) -> Option<SmbUrl> {
    let trimmed = raw.trim();
    if is_smb_url(trimmed) {
        return parse_smb_url(trimmed);
    }
    if is_unc_path(trimmed) {
        return parse_unc_path(trimmed);
    }
    None
}

pub fn parse_smb_url(raw: &str) -> Option<SmbUrl> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower.strip_prefix("smb://")?;
    let original_rest = &trimmed[trimmed.len() - rest.len()..];
    parse_host_and_path(original_rest)
}

fn parse_unc_path(raw: &str) -> Option<SmbUrl> {
    if !is_unc_path(raw) {
        return None;
    }
    let trimmed = raw.trim();
    let trimmed = trimmed
        .strip_prefix(r"\\?\UNC\")
        .unwrap_or_else(|| trimmed.trim_start_matches(['\\', '/']));
    parse_host_and_path(&trimmed.replace('\\', "/"))
}

fn parse_host_and_path(raw: &str) -> Option<SmbUrl> {
    let without_auth = raw.rsplit_once('@').map(|(_, host)| host).unwrap_or(raw);
    let mut parts = without_auth.split('/').filter(|part| !part.is_empty());
    let host_port = parts.next()?.trim();
    if host_port.is_empty() {
        return None;
    }
    let host = host_port
        .split(':')
        .next()
        .unwrap_or(host_port)
        .trim()
        .trim_end_matches('.')
        .to_string();
    if host.is_empty() {
        return None;
    }
    let share = parts.next().map(percent_decode);
    let rest = parts.map(percent_decode).collect();
    Some(SmbUrl { host, share, rest })
}

pub fn smb_url(host: &str, share: Option<&str>, rest: &[String]) -> String {
    let mut url = format!("smb://{}", host.trim().trim_end_matches('.'));
    if let Some(share) = share {
        url.push('/');
        url.push_str(&percent_encode(share));
        for segment in rest {
            url.push('/');
            url.push_str(&percent_encode(segment));
        }
    }
    url
}

pub fn parent_network_url(raw: &str) -> Option<String> {
    let parsed = parse_network_url(raw)?;
    if parsed.share.is_none() || parsed.rest.is_empty() {
        return Some(smb_url(&parsed.host, None, &[]));
    }
    let mut rest = parsed.rest;
    rest.pop();
    Some(smb_url(&parsed.host, parsed.share.as_deref(), &rest))
}

pub fn network_ui_path(path: &Path) -> Option<String> {
    if let Some(url) = gvfs_smb_url(path) {
        return Some(url);
    }
    if let Some(url) = mounted_share_url(path) {
        return Some(url);
    }
    #[cfg(windows)]
    {
        if let Some(text) = path.to_str() {
            if let Some(parsed) = parse_unc_path(text) {
                return Some(smb_url(
                    &parsed.host,
                    parsed.share.as_deref(),
                    &parsed.rest,
                ));
            }
        }
    }
    None
}

pub fn resolve_local_path(raw: &str) -> Result<PathBuf, String> {
    let parsed = parse_network_url(raw).ok_or_else(|| "Path not found".to_string())?;
    let share = parsed
        .share
        .as_deref()
        .ok_or_else(|| "Open a share on the network device".to_string())?;
    if let Some(root) = existing_share_root(&parsed.host, share) {
        return Ok(join_rest(root, &parsed.rest));
    }
    mount_share(&parsed.host, share)?;
    if let Some(root) = existing_share_root(&parsed.host, share) {
        return Ok(join_rest(root, &parsed.rest));
    }
    Err(format!(
        "Could not open network location smb://{}/{}",
        parsed.host, share
    ))
}

pub fn is_network_local_path(path: &Path) -> bool {
    network_ui_path(path).is_some()
}

pub fn list_network_locations(mapped_only: bool) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    let hosts = windows::hosts(mapped_only)?;
    #[cfg(not(windows))]
    let hosts = {
        if mapped_only {
            if let Ok(mut cache) = MOUNT_CACHE.lock() {
                *cache = None;
            }
            return Ok(server_roots(mounted_smb_hosts()));
        }
        if let Ok(mut cache) = HOST_CACHE.lock() {
            *cache = None;
        }
        discovered_hosts()
    };
    Ok(server_roots(hosts))
}

fn server_roots(hosts: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut locations = Vec::new();
    for host in hosts {
        if seen.insert(host_key(&host)) {
            locations.push(smb_url(&host, None, &[]));
        }
    }
    locations.sort_by(|left, right| left.to_lowercase().cmp(&right.to_lowercase()));
    locations
}

pub fn list_smb_server(raw: &str) -> Result<OpenFolderResult, String> {
    let parsed = parse_network_url(raw).ok_or_else(|| "Path not found".to_string())?;
    if parsed.share.is_some() {
        return Err("Path is not a network device".to_string());
    }
    #[cfg(windows)]
    let host = parsed.host;
    #[cfg(not(windows))]
    let host = if mounted_shares(&parsed.host).is_empty() {
        reachable_host(&parsed.host).unwrap_or_else(|| canonical_host(&parsed.host))
    } else {
        parsed.host
    };
    let shares = list_shares(&host)?;
    let entries = shares
        .into_iter()
        .map(|share| FolderEntry {
            is_jpeg: false,
            is_hidden: false,
            is_dir: true,
            size: 0,
            modified_ms: None,
            created_ms: None,
            path: smb_url(&host, Some(&share), &[]),
            name: share,
            is_arw: false,
            is_photoshot: false,
            is_rendering: false,
            display_path: None,
            members: Vec::new(),
            native: Default::default(),
        })
        .collect::<Vec<_>>();
    Ok(OpenFolderResult {
        path: smb_url(&host, None, &[]),
        item_count: entries.len(),
        jpeg_count: 0,
        shot_count: 0,
        shots: Vec::new(),
        entries,
    })
}

pub fn list_smb_server_entries(raw: &str) -> Result<Vec<FolderEntry>, String> {
    Ok(list_smb_server(raw)?.entries)
}

fn join_rest(root: PathBuf, rest: &[String]) -> PathBuf {
    rest.iter().fold(root, |path, segment| path.join(segment))
}

fn existing_share_root(host: &str, share: &str) -> Option<PathBuf> {
    for candidate in host_candidates(host) {
        if let Some(root) = gvfs_share_root(&candidate, share) {
            if root.is_dir() {
                return Some(root);
            }
        }
        if let Some(root) = platform_share_root(&candidate, share) {
            if root.is_dir() {
                return Some(root);
            }
        }
    }
    scan_gvfs_share_root(host, share).or_else(|| scan_mounted_share_root(host, share))
}

#[cfg(windows)]
fn host_candidates(host: &str) -> Vec<String> {
    // Let Windows resolve the supplied name without probing .local aliases.
    vec![host.to_string()]
}

#[cfg(not(windows))]
fn host_candidates(host: &str) -> Vec<String> {
    let canonical = canonical_host(host);
    let mut hosts = vec![host.to_string(), canonical];
    if !host.contains('.') {
        hosts.push(format!("{host}.local"));
    }
    hosts.sort();
    hosts.dedup();
    hosts
}

#[cfg(not(windows))]
fn canonical_host(host: &str) -> String {
    let key = host_key(host);
    for (alias, canonical) in cached_hosts() {
        if host_key(&alias) == key || host_key(&canonical) == key {
            return canonical;
        }
    }
    if !host.contains('.') {
        let local = format!("{host}.local");
        if host_reachable_quick(&local) {
            return local;
        }
    }
    host.to_string()
}

#[cfg(not(windows))]
fn reachable_host(host: &str) -> Option<String> {
    for candidate in host_candidates(host) {
        if host_reachable_quick(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn host_key(host: &str) -> String {
    host.trim()
        .trim_end_matches('.')
        .trim_end_matches(".local")
        .to_ascii_lowercase()
}

#[cfg(not(windows))]
fn cached_hosts() -> Vec<(String, String)> {
    if let Ok(guard) = HOST_CACHE.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    let discovered = discover_host_pairs();
    if let Ok(mut guard) = HOST_CACHE.lock() {
        *guard = Some(discovered.clone());
    }
    discovered
}

#[cfg(not(windows))]
fn discovered_hosts() -> Vec<String> {
    cached_hosts()
        .into_iter()
        .map(|(_, canonical)| canonical)
        .collect()
}

#[cfg(not(windows))]
fn discover_host_pairs() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for host in gio_network_hosts() {
        pairs.push((host.clone(), canonical_discovered_host(&host)));
    }
    for host in avahi_smb_hosts() {
        pairs.push((host.clone(), host));
    }
    for host in mounted_smb_hosts() {
        pairs.push((host.clone(), host));
    }
    pairs
}

#[cfg(not(windows))]
fn canonical_discovered_host(host: &str) -> String {
    if host.contains('.') {
        return host.to_string();
    }
    let local = format!("{host}.local");
    if avahi_smb_hosts()
        .iter()
        .any(|known| host_key(known) == host_key(host))
        || host_reachable_quick(&local)
    {
        local
    } else {
        host.to_string()
    }
}

#[cfg(not(windows))]
fn gio_network_hosts() -> Vec<String> {
    command_stdout("gio", &["list", "-d", "network:///"], 3)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains('\t'))
        .map(ToOwned::to_owned)
        .collect()
}

#[cfg(not(windows))]
fn avahi_smb_hosts() -> Vec<String> {
    command_stdout("avahi-browse", &["-rtp", "_smb._tcp"], 2)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(';');
            if parts.next()? != "=" {
                return None;
            }
            let _iface = parts.next()?;
            let _proto = parts.next()?;
            let _name = parts.next()?;
            let _service = parts.next()?;
            let _domain = parts.next()?;
            let hostname = parts.next()?.trim().trim_end_matches('.');
            if hostname.is_empty() {
                None
            } else {
                Some(hostname.to_string())
            }
        })
        .collect()
}

#[cfg(not(windows))]
fn smb_mounts() -> Vec<(String, String)> {
    let mut mounts: Vec<_> = mount_table_shares()
        .into_iter()
        .map(|(server, share, _)| (server, share))
        .collect();
    if let Some(reader) = gvfs_root().and_then(|root| fs::read_dir(root).ok()) {
        mounts.extend(reader.flatten().filter_map(|entry| {
            parse_gvfs_smb_name(&entry.file_name().to_string_lossy())
        }));
    }
    mounts
}

#[cfg(not(windows))]
fn mounted_smb_hosts() -> Vec<String> {
    smb_mounts().into_iter().map(|(server, _)| server).collect()
}

#[cfg(not(windows))]
fn mounted_shares(host: &str) -> Vec<String> {
    let mut shares: Vec<_> = smb_mounts()
        .into_iter()
        .filter(|(server, share)| host_key(server) == host_key(host) && is_visible_share(share))
        .map(|(_, share)| share)
        .collect();
    shares.sort();
    shares.dedup();
    shares
}

fn gvfs_root() -> Option<PathBuf> {
    if let Ok(runtime) = env::var("XDG_RUNTIME_DIR") {
        let path = PathBuf::from(runtime).join("gvfs");
        if path.is_dir() {
            return Some(path);
        }
    }
    None
}

fn parse_gvfs_smb_name(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("smb-share:")?;
    let mut server = None;
    let mut share = None;
    for part in rest.split(',') {
        if let Some(value) = part.strip_prefix("server=") {
            server = Some(value.to_string());
        } else if let Some(value) = part.strip_prefix("share=") {
            share = Some(value.to_string());
        }
    }
    Some((server?, share?))
}

fn gvfs_share_root(host: &str, share: &str) -> Option<PathBuf> {
    let root = gvfs_root()?;
    Some(root.join(format!("smb-share:server={host},share={share}")))
}

fn scan_gvfs_share_root(host: &str, share: &str) -> Option<PathBuf> {
    let root = gvfs_root()?;
    let reader = fs::read_dir(root).ok()?;
    for entry in reader.flatten() {
        let name = entry.file_name();
        let Some((server, mounted_share)) = parse_gvfs_smb_name(&name.to_string_lossy()) else {
            continue;
        };
        if host_key(&server) == host_key(host) && mounted_share.eq_ignore_ascii_case(share) {
            let path = entry.path();
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    None
}

fn gvfs_smb_url(path: &Path) -> Option<String> {
    let root = gvfs_root()?;
    let relative = path.strip_prefix(&root).ok()?;
    let mut components = relative.components();
    let share_dir = components.next()?.as_os_str().to_str()?;
    let (server, share) = parse_gvfs_smb_name(share_dir)?;
    let rest = components
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    Some(smb_url(&server, Some(&share), &rest))
}

fn mount_share(host: &str, share: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let unc = format!(r"\\{host}\{share}");
        if Path::new(&unc).is_dir() {
            return Ok(());
        }
        return Err(format!("Could not open network location {unc}"));
    }
    #[cfg(not(windows))]
    {
        for candidate in host_candidates(host) {
            let url = smb_url(&candidate, Some(share), &[]);
            let _ = command_stdout("gio", &["mount", &url], 12);
            if existing_share_root(&candidate, share).is_some() {
                return Ok(());
            }
        }
        Err(format!(
            "Could not mount network location smb://{host}/{share}"
        ))
    }
}

fn list_shares(host: &str) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        return windows::shares(host);
    }
    #[cfg(not(windows))]
    {
        // Finder and kernel-mounted SMB shares remain browsable without GIO.
        let mounted = mounted_shares(host);
        if !mounted.is_empty() && !command_exists("gio") {
            return Ok(mounted);
        }
        let mut last_error = "Could not list network shares".to_string();
        for candidate in host_candidates(host) {
            let url = format!("smb://{candidate}/");
            match command_stdout("gio", &["list", "-d", &url], 6) {
                Ok(output) => {
                    let mut shares = output
                        .lines()
                        .map(str::trim)
                        .filter(|name| is_visible_share(name))
                        .map(ToOwned::to_owned)
                        .collect::<Vec<_>>();
                    shares.extend(mounted);
                    shares.sort();
                    shares.dedup();
                    return Ok(shares);
                }
                Err(err) => last_error = err,
            }
        }
        if mounted.is_empty() { Err(last_error) } else { Ok(mounted) }
    }
}

fn is_visible_share(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.ends_with('$')
}

#[cfg(not(windows))]
fn host_reachable_quick(host: &str) -> bool {
    command_stdout("gio", &["list", "-d", &format!("smb://{host}/")], 3).is_ok()
}

#[cfg(not(windows))]
fn command_stdout(program: &str, args: &[&str], timeout_secs: u64) -> Result<String, String> {
    let mut command = if cfg!(unix) && command_exists("timeout") {
        let mut wrapped = Command::new("timeout");
        wrapped.arg(timeout_secs.to_string()).arg(program).args(args);
        wrapped
    } else {
        let mut direct = Command::new(program);
        direct.args(args);
        direct
    };
    let output = command
        .output()
        .map_err(|err| format!("Could not run {program}: {err}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!("{program} failed"))
        } else {
            Err(stderr)
        }
    }
}

#[cfg(not(windows))]
fn command_exists(program: &str) -> bool {
    #[cfg(unix)]
    {
        Command::new("sh")
            .args(["-c", &format!("command -v {program} >/dev/null 2>&1")])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = program;
        false
    }
}

pub(crate) fn percent_encode(input: &str) -> String {
    let mut encoded = String::new();
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(*byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&input[index + 1..index + 3], 16) {
                decoded.push(value);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn platform_share_root(host: &str, share: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let unc = PathBuf::from(format!(r"\\{host}\{share}"));
        if unc.is_dir() {
            return Some(unc);
        }
    }
    scan_mounted_share_root(host, share)
}

fn scan_mounted_share_root(host: &str, share: &str) -> Option<PathBuf> {
    for (mounted_host, mounted_share, target) in mount_table_shares() {
        if host_key(&mounted_host) == host_key(host) && mounted_share.eq_ignore_ascii_case(share) {
            let path = PathBuf::from(target);
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    None
}

fn mounted_share_url(path: &Path) -> Option<String> {
    for (host, share, target) in mount_table_shares() {
        let root = PathBuf::from(&target);
        if let Ok(relative) = path.strip_prefix(&root) {
            let rest = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            return Some(smb_url(&host, Some(&share), &rest));
        }
    }
    None
}

fn mount_table_shares() -> Vec<(String, String, String)> {
    if let Ok(guard) = MOUNT_CACHE.lock() {
        if let Some((cached_at, shares)) = guard.as_ref() {
            if cached_at.elapsed() < MOUNT_CACHE_TTL {
                return shares.clone();
            }
        }
    }
    let shares = read_mount_table();
    if let Ok(mut guard) = MOUNT_CACHE.lock() {
        *guard = Some((Instant::now(), shares.clone()));
    }
    shares
}

fn read_mount_table() -> Vec<(String, String, String)> {
    let mut shares = Vec::new();
    #[cfg(unix)]
    {
        let output = command_stdout("mount", &[], 2).unwrap_or_default();
        for line in output.lines() {
            if let Some(parsed) = parse_mount_line(line) {
                shares.push(parsed);
            }
        }
    }
    shares
}

fn parse_mount_line(line: &str) -> Option<(String, String, String)> {
    // Linux: //server/share on /mnt/foo type cifs
    // macOS: //user@server/share on /Volumes/share
    let (source, rest) = line.split_once(" on ")?;
    let target = rest
        .rsplit_once(" type ")
        .or_else(|| rest.rsplit_once(" (smbfs"))
        .map_or(rest, |(path, _)| path)
        .trim();
    let source = source.trim();
    let unc = source
        .strip_prefix("//")
        .or_else(|| source.strip_prefix(r"\\"))?;
    let parsed = parse_unc_path(&format!("//{unc}"))?;
    let share = parsed.share?;
    if target.is_empty() {
        return None;
    }
    Some((parsed.host, share, target.to_string()))
}

pub fn open_network_folder(raw: &str, show_hidden: bool) -> Result<Option<OpenFolderResult>, String> {
    if !looks_like_network_path(raw) {
        return Ok(None);
    }
    if is_smb_server_url(raw) {
        return list_smb_server(raw).map(Some);
    }
    let local = resolve_local_path(raw)?;
    folders::folder_result(&local, show_hidden).map(Some)
}

pub fn list_network_folder(raw: &str, show_hidden: bool) -> Result<Option<Vec<FolderEntry>>, String> {
    if !looks_like_network_path(raw) {
        return Ok(None);
    }
    if is_smb_server_url(raw) {
        return list_smb_server_entries(raw).map(Some);
    }
    let local = resolve_local_path(raw)?;
    folders::list_directory(&local, show_hidden).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_linux_and_macos_smb_mount_paths() {
        for (line, path) in [
            ("//nas/photos on /mnt/photos type cifs (rw)", "/mnt/photos"),
            ("//user@nas/photos on /Volumes/My Photos (smbfs, nodev, nosuid)", "/Volumes/My Photos"),
        ] {
            assert_eq!(parse_mount_line(line), Some(("nas".into(), "photos".into(), path.into())));
        }
        assert_eq!(parse_mount_line("/dev/disk1 on / (apfs, local)"), None);
    }

    #[test]
    fn network_roots_merge_mapped_and_discovered_servers() {
        let hosts = ["NAS", "nas", "nas.local", "archive"].map(str::to_string);
        assert_eq!(server_roots(hosts.to_vec()), ["smb://archive", "smb://NAS"]);
    }

    #[test]
    fn local_windows_paths_are_not_network_shares() {
        for path in [r"C:\Photos\one.jpg", r"\\?\C:\Photos\one.jpg", r"Photos\one.jpg"] {
            assert!(!looks_like_network_path(path));
            assert_eq!(parse_unc_path(path), None);
            assert_eq!(network_ui_path(Path::new(path)), None);
        }
        assert_eq!(
            parse_unc_path(r"\\?\UNC\server\share\one.jpg"),
            parse_smb_url("smb://server/share/one.jpg")
        );
    }

    #[test]
    fn parses_smb_urls_and_unc_paths() {
        let parsed = parse_smb_url("smb://musukbox.local/photo/raw/2025-08-17").unwrap();
        assert_eq!(parsed.host, "musukbox.local");
        assert_eq!(parsed.share.as_deref(), Some("photo"));
        assert_eq!(parsed.rest, vec!["raw".to_string(), "2025-08-17".to_string()]);

        let server = parse_smb_url("SMB://musukbox.local/").unwrap();
        assert_eq!(server.host, "musukbox.local");
        assert!(server.share.is_none());

        let unc = parse_network_url(r"\\musukbox.local\photo\raw").unwrap();
        assert_eq!(unc.share.as_deref(), Some("photo"));
        assert_eq!(unc.rest, vec!["raw".to_string()]);
    }

    #[test]
    fn encodes_and_parents_smb_urls() {
        assert_eq!(
            smb_url(
                "musukbox.local",
                Some("photo"),
                &["Галерея камеры SkyDrive".to_string()]
            ),
            "smb://musukbox.local/photo/%D0%93%D0%B0%D0%BB%D0%B5%D1%80%D0%B5%D1%8F%20%D0%BA%D0%B0%D0%BC%D0%B5%D1%80%D1%8B%20SkyDrive"
        );
        assert_eq!(
            parent_network_url("smb://musukbox.local/photo/raw/2025-08-17").as_deref(),
            Some("smb://musukbox.local/photo/raw")
        );
        assert_eq!(
            parent_network_url("smb://musukbox.local/photo").as_deref(),
            Some("smb://musukbox.local")
        );
    }

    #[test]
    fn maps_gvfs_paths_to_smb_urls() {
        let Some(root) = gvfs_root() else {
            return;
        };
        let path = root.join("smb-share:server=musukbox.local,share=photo/raw/2025-08-17");
        assert_eq!(
            gvfs_smb_url(&path).as_deref(),
            Some("smb://musukbox.local/photo/raw/2025-08-17")
        );
    }

    #[test]
    fn mounted_photo_share_resolves_when_present() {
        let url = "smb://musukbox.local/photo/raw/2025-08-17";
        let Ok(local) = resolve_local_path(url) else {
            return;
        };
        assert!(local.is_dir(), "{}", local.display());
        assert_eq!(network_ui_path(&local).as_deref(), Some(url));
    }
}
