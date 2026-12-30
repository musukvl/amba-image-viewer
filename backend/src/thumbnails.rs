use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

use image::ImageFormat;
use exif::{In, Reader, Tag};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::folders::{io_error_message, is_jpeg_path};

const THUMB_SIZE: u32 = 256;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailResult {
    pub path: String,
    pub file_path: Option<String>,
    pub mime: Option<String>,
    pub source: String,
    pub error: Option<String>,
}

fn thumbnail_dir() -> PathBuf {
    crate::state::runtime_dir().join("thumbnails")
}

fn absolute_path(path: &Path) -> PathBuf {
    if crate::storage::is_onedrive(path) {
        return path.to_owned();
    }
    crate::folders::simplify_path(
        fs::canonicalize(path)
            .or_else(|_| std::path::absolute(path))
            .unwrap_or_else(|_| path.to_path_buf()),
    )
}

pub fn cache_key_for(path: &Path, modified_ms: i64, size: u64) -> String {
    cache_key(path, modified_ms, size)
}

fn cache_key(path: &Path, modified_ms: i64, size: u64) -> String {
    let mut hasher = Sha256::new();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        hasher.update(absolute_path(path).as_os_str().as_bytes());
    }
    #[cfg(not(unix))]
    hasher.update(absolute_path(path).to_string_lossy().as_bytes());
    hasher.update(modified_ms.to_le_bytes());
    hasher.update(size.to_le_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn cache_path_for(path: &Path, modified_ms: i64, size: u64) -> PathBuf {
    thumbnail_dir().join(format!("{}.jpg", cache_key(path, modified_ms, size)))
}

fn orientation(exif: &exif::Exif, directory: In) -> Option<u32> {
    exif.get_field(Tag::Orientation, directory)?
        .value
        .get_uint(0)
        .filter(|value| (1..=8).contains(value))
}

fn jpeg_orientation(bytes: &[u8]) -> Option<u32> {
    let exif = Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    orientation(&exif, In::PRIMARY)
}

fn apply_orientation(image: image::DynamicImage, orientation: u32) -> image::DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn encode_jpeg_raw(image: image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Jpeg)
        .map_err(|err| format!("Could not encode thumbnail: {err}"))?;
    Ok(bytes)
}

const JPEG_HEADER_LIMIT: usize = 1024 * 1024;

enum HeaderMode<'a> {
    Preview,
    Metadata,
    App1(&'a mut Vec<Vec<u8>>),
}

pub(crate) fn read_jpeg_header_bytes(path: &Path) -> Result<Vec<u8>, String> {
    jpeg_header(path, HeaderMode::Preview)
}

pub(crate) fn jpeg_metadata_header(path: &Path) -> Result<Vec<u8>, String> {
    jpeg_header(path, HeaderMode::Metadata)
}

pub(crate) fn jpeg_app1_segments(path: &Path) -> Result<Vec<Vec<u8>>, String> {
    let mut segments = Vec::new();
    jpeg_header(path, HeaderMode::App1(&mut segments))?;
    Ok(segments)
}

fn jpeg_header(path: &Path, mode: HeaderMode<'_>) -> Result<Vec<u8>, String> {
    crate::photo_io::read_with(path, |file| {
        // Avoid a separate SMB request for each marker and length field.
        read_jpeg_header(std::io::BufReader::with_capacity(64 * 1024, file), mode)
    }).map_err(|err| io_error_message(err, path))
}

fn read_jpeg_header(mut file: impl Read, mut mode: HeaderMode<'_>) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, ErrorKind};
    let mut bytes = Vec::new();
    let mut start = [0u8; 2];
    let preview = matches!(mode, HeaderMode::Preview);
    let summary = matches!(mode, HeaderMode::Metadata);
    // Previews tolerate partial headers. A failed metadata scan must remain
    // retryable, otherwise the map would cache it as a photo without GPS.
    let read = |result: std::io::Result<()>| match result {
        Ok(()) => Ok(true),
        Err(e) if !summary && e.kind() == ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    };
    if !read(file.read_exact(&mut start))? || start != [0xFF, 0xD8] {
        return Ok(start.to_vec());
    }
    bytes.extend_from_slice(&start);

    // Keep at most one frame, EXIF packet and standard XMP packet for the
    // summary. The full inspector also needs all the extended XMP segments.
    let (mut frame, mut exif, mut xmp, mut wrapped) = (false, false, false, false);
    let mut payload = Vec::new();
    while !preview || bytes.len() < JPEG_HEADER_LIMIT {
        let mut marker = [0u8; 2];
        if !read(file.read_exact(&mut marker))? {
            break;
        }
        let mut code = marker[1];
        while code == 0xff {
            file.read_exact(std::slice::from_mut(&mut code))?;
        }
        if marker[0] != 0xff || code == 0 {
            if summary {
                return Err(Error::new(ErrorKind::InvalidData, "Invalid JPEG marker"));
            }
            break;
        }
        if code == 0xDA || code == 0xD9 {
            bytes.extend_from_slice(&[0xff, code]);
            break;
        }
        if code == 0x01 || (0xD0..=0xD8).contains(&code) {
            if preview {
                bytes.extend_from_slice(&[0xff, code]);
            }
            continue;
        }
        let mut length_bytes = [0u8; 2];
        if !read(file.read_exact(&mut length_bytes))? {
            break;
        }
        let length = u16::from_be_bytes(length_bytes) as usize;
        if length < 2 {
            if summary {
                return Err(Error::new(ErrorKind::InvalidData, "Invalid JPEG segment length"));
            }
            break;
        }
        let sof = matches!(code, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf);
        if !preview && code != 0xe1 && !(summary && sof && !frame) {
            let size = (length - 2) as u64;
            if std::io::copy(&mut file.by_ref().take(size), &mut std::io::sink())? != size {
                if summary {
                    return Err(Error::new(ErrorKind::UnexpectedEof, "Truncated JPEG segment"));
                }
                break;
            }
            continue;
        }
        payload.resize(length - 2, 0);
        if !read(file.read_exact(&mut payload))? {
            break;
        }
        if let HeaderMode::App1(segments) = &mut mode {
            segments.push(std::mem::take(&mut payload));
            continue;
        }
        if summary {
            let seen = if sof {
                &mut frame
            } else if payload.starts_with(b"Exif\0\0") {
                &mut exif
            } else if payload.starts_with(b"http://ns.adobe.com/xap/1.0/\0") {
                &mut xmp
            } else if memchr::memmem::find(&payload, b"<x:xmpmeta").is_some() {
                &mut wrapped
            } else {
                continue;
            };
            if std::mem::replace(seen, true) {
                continue;
            }
        }
        bytes.extend_from_slice(&[0xff, code]);
        bytes.extend_from_slice(&length_bytes);
        bytes.extend_from_slice(&payload);
    }
    Ok(bytes)
}

fn exif_embedded_thumbnail(exif: &exif::Exif) -> Option<&[u8]> {
    let offset = exif
        .get_field(Tag::JPEGInterchangeFormat, In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;
    let length = exif
        .get_field(Tag::JPEGInterchangeFormatLength, In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;
    let slice = exif.buf().get(offset..offset.checked_add(length)?)?;
    (slice.len() >= 4 && slice.starts_with(&[0xFF, 0xD8])).then_some(slice)
}

fn embedded_jpeg_thumbnail(headers: &[u8]) -> Option<Vec<u8>> {
    let exif = Reader::new().read_from_container(&mut Cursor::new(headers)).ok();
    let embedded = exif.as_ref().and_then(exif_embedded_thumbnail)
        .or_else(|| scan_embedded_jpeg(headers))?;

    // Binary EXIF data can contain both JPEG markers by chance. Validate even
    // unrotated previews before publishing them, or fall back to the full photo.
    let mut reader = image::ImageReader::with_format(Cursor::new(embedded), ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;

    // Cameras commonly store the thumbnail's rotation in IFD1, outside the
    // JPEG stream. A thumbnail can also be pre-rotated relative to the photo.
    let own = jpeg_orientation(embedded);
    let transform = exif.as_ref().and_then(|e| orientation(e, In::THUMBNAIL))
        .or(own)
        .or_else(|| exif.as_ref().and_then(|e| orientation(e, In::PRIMARY)))
        .unwrap_or(1);
    if transform == 1 && own.unwrap_or(1) == 1 {
        return Some(embedded.to_vec());
    }
    // Encoding removes the original EXIF so Chromium won't rotate it again.
    encode_jpeg_raw(apply_orientation(image, transform)).ok()
}

fn scan_embedded_jpeg(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut index = 2;
    while index + 3 < bytes.len() {
        if bytes[index] != 0xFF {
            break;
        }
        let marker = bytes[index + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let length = u16::from_be_bytes([bytes[index + 2], bytes[index + 3]]) as usize;
        if length < 2 || index + 2 + length > bytes.len() {
            break;
        }
        if marker == 0xE1 {
            let payload = &bytes[index + 4..index + 2 + length];
            if let Some(start) = payload.windows(2).position(|window| window == [0xFF, 0xD8]) {
                let slice = &payload[start..];
                if let Some(end) = slice.windows(2).rposition(|window| window == [0xFF, 0xD9]) {
                    return Some(&slice[..end + 2]);
                }
            }
        }
        index += 2 + length;
    }
    None
}

fn percent_encode_file_path(path: &str) -> String {
    let mut encoded = String::new();
    for byte in path.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                encoded.push(*byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn linux_file_uri(path: &Path) -> String {
    #[cfg(target_os = "linux")]
    if let Some(uri) = crate::onedrive::uri(path) {
        return uri;
    }
    let absolute = absolute_path(path);
    format!("file://{}", percent_encode_file_path(&absolute.to_string_lossy()))
}

#[cfg(test)]
thread_local! {
    static TEST_THUMBNAIL_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn linux_thumbnail_root() -> Option<PathBuf> {
    #[cfg(test)]
    {
        if let Some(root) = TEST_THUMBNAIL_ROOT.with(|slot| slot.borrow().clone()) {
            return Some(root);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(xdg).join("thumbnails"));
    }
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join(".cache/thumbnails"))
}

fn file_mtime_secs(path: &Path) -> Option<u64> {
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(path) {
        return crate::onedrive::preview_info(path)
            .ok()?
            .modified_ms
            .map(|ms| ms as u64 / 1000);
    }
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_text_map(bytes: &[u8]) -> Option<std::collections::HashMap<String, String>> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut texts = std::collections::HashMap::new();
    let mut index = 8;
    while index + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[index..index + 4].try_into().ok()?) as usize;
        let kind = &bytes[index + 4..index + 8];
        let data_start = index + 8;
        let data_end = data_start.checked_add(length)?;
        if data_end + 4 > bytes.len() {
            return None;
        }
        if kind == b"tEXt" {
            if let Some(split) = bytes[data_start..data_end].iter().position(|byte| *byte == 0) {
                let key = String::from_utf8_lossy(&bytes[data_start..data_start + split]).into_owned();
                let value =
                    String::from_utf8_lossy(&bytes[data_start + split + 1..data_end]).into_owned();
                texts.insert(key, value);
            }
        }
        index = data_end + 4;
        if kind == b"IEND" {
            break;
        }
    }
    Some(texts)
}

fn insert_png_text(png: &[u8], entries: &[(&str, &str)]) -> Option<Vec<u8>> {
    if png.len() < 12 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut iend = None;
    let mut index = 8;
    while index + 12 <= png.len() {
        let length = u32::from_be_bytes(png[index..index + 4].try_into().ok()?) as usize;
        let kind = &png[index + 4..index + 8];
        if kind == b"IEND" {
            iend = Some(index);
            break;
        }
        index = index.checked_add(12 + length)?;
    }
    let iend = iend?;
    let mut out = png[..iend].to_vec();
    for (key, value) in entries {
        let mut data = Vec::with_capacity(key.len() + 1 + value.len());
        data.extend_from_slice(key.as_bytes());
        data.push(0);
        data.extend_from_slice(value.as_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(b"tEXt");
        out.extend_from_slice(&data);
        let mut crc_input = b"tEXt".to_vec();
        crc_input.extend_from_slice(&data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    }
    out.extend_from_slice(&png[iend..]);
    Some(out)
}

fn os_thumbnail_is_fresh(path: &Path, candidate: &Path, uri: &str) -> bool {
    let Ok(bytes) = fs::read(candidate) else {
        return false;
    };
    let Some(texts) = png_text_map(&bytes) else {
        return false;
    };
    if texts.get("Thumb::URI").map(String::as_str) != Some(uri) {
        return false;
    }
    let Some(mtime) = texts.get("Thumb::MTime").and_then(|value| value.parse::<u64>().ok()) else {
        return false;
    };
    if file_mtime_secs(path) != Some(mtime) {
        return false;
    }
    if let Some(size) = texts
        .get("Thumb::Size")
        .and_then(|value| value.parse::<u64>().ok())
    {
        #[cfg(target_os = "linux")]
        if crate::storage::is_onedrive(path) {
            return crate::onedrive::preview_info(path).is_ok_and(|item| item.size == size);
        }
        if crate::folders::entry_from_path(path).map(|item| item.size).ok() != Some(size) {
            return false;
        }
    }
    true
}

fn os_thumbnail(path: &Path, sizes: &[&str]) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let uri = linux_file_uri(path);
        let relaxed_uri = uri.replace("%28", "(").replace("%29", ")");
        let root = linux_thumbnail_root()?;
        for candidate_uri in [uri.as_str(), relaxed_uri.as_str()] {
            let digest = md5_hex(candidate_uri.as_bytes());
            for size in sizes {
                let candidate = root.join(size).join(format!("{digest}.png"));
                if candidate.is_file() && os_thumbnail_is_fresh(path, &candidate, candidate_uri) {
                    return Some(candidate);
                }
            }
        }
    }
    let _ = (path, sizes);
    None
}

fn restrict_thumbnail_dir(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    let _ = dir;
}

fn store_linux_os_thumbnail(path: &Path, bytes: &[u8], pixels: u32) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let root = linux_thumbnail_root()?;
        let uri = linux_file_uri(path);
        let digest = md5_hex(uri.as_bytes());
        let size_dir = root.join(grid_sizes(pixels)[0]);
        fs::create_dir_all(&size_dir).ok()?;
        restrict_thumbnail_dir(&root);
        restrict_thumbnail_dir(&size_dir);
        let image = image::load_from_memory(bytes).ok()?;
        let oriented = apply_orientation(image, jpeg_orientation(bytes).unwrap_or(1));
        let thumb = oriented.thumbnail(pixels, pixels);
        let mut png = Vec::new();
        thumb
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .ok()?;
        let mtime = file_mtime_secs(path)?.to_string();
        let size = crate::folders::entry_from_path(path).ok()?.size.to_string();
        let png = insert_png_text(
            &png,
            &[
                ("Software", "Amba"),
                ("Thumb::URI", &uri),
                ("Thumb::MTime", &mtime),
                ("Thumb::Size", &size),
                ("Thumb::Mimetype", "image/jpeg"),
            ],
        )?;
        let dest = size_dir.join(format!("{digest}.png"));
        let tmp = size_dir.join(format!(
            ".{digest}.png.amba-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::write(&tmp, png).ok()?;
        if fs::rename(&tmp, &dest).is_err() {
            let _ = fs::remove_file(&tmp);
            return None;
        }
        restrict_thumbnail_dir(&size_dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o600));
        }
        Some(dest)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, bytes, pixels);
        None
    }
}

fn thumbnail_file_result(
    path: &Path,
    file_path: &Path,
    mime: &str,
    source: &str,
) -> ThumbnailResult {
    ThumbnailResult {
        path: crate::folders::ui_path(path),
        file_path: Some(crate::folders::ui_path(file_path)),
        mime: Some(mime.to_string()),
        source: source.into(),
        error: None,
    }
}

fn missing_thumbnail(path: &Path, error: impl Into<String>) -> ThumbnailResult {
    ThumbnailResult {
        path: crate::folders::ui_path(path),
        file_path: None,
        mime: None,
        source: "missing".into(),
        error: Some(error.into()),
    }
}

fn write_embedded_thumbnail(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let metadata = fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let cache_path = thumbnail_dir().join(format!(
        "{}-embedded-v2.jpg",
        cache_key(path, modified_ms, metadata.len())
    ));
    fs::create_dir_all(thumbnail_dir()).map_err(|err| io_error_message(err, &thumbnail_dir()))?;
    crate::photo_io::publish(&cache_path, bytes).map_err(|err| io_error_message(err, &cache_path))?;
    Ok(cache_path)
}

fn md5_hex(data: &[u8]) -> String {
    let value = md5_digest(data);
    format!("{value:032x}")
}

fn md5_digest(data: &[u8]) -> u128 {
    // Minimal MD5 for thumbnail cache lookup. Not used for security.
    fn left_rotate(value: u32, shift: u32) -> u32 {
        value.rotate_left(shift)
    }
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;
    let s: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            let start = i * 4;
            *word = u32::from_le_bytes(chunk[start..start + 4].try_into().unwrap());
        }
        let mut a = a0;
        let mut b = b0;
        let mut c = c0;
        let mut d = d0;
        for i in 0..64 {
            let (f, g) = if i < 16 {
                ((b & c) | ((!b) & d), i)
            } else if i < 32 {
                ((d & b) | ((!d) & c), (5 * i + 1) % 16)
            } else if i < 48 {
                (b ^ c ^ d, (3 * i + 5) % 16)
            } else {
                (c ^ (b | !d), (7 * i) % 16)
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(left_rotate(
                a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]),
                s[i],
            ));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    u128::from_be_bytes(out)
}

fn generated_thumbnail(
    path: &Path,
    bytes: &[u8],
    cache_path: &Path,
    pixels: u32,
) -> Result<ThumbnailResult, String> {
    if cache_path.is_file() {
        return Ok(thumbnail_file_result(path, cache_path, "image/jpeg", "generated"));
    }

    match image::load_from_memory(bytes) {
        Ok(image) => {
            let oriented = apply_orientation(image, jpeg_orientation(bytes).unwrap_or(1));
            let encoded = encode_jpeg_raw(oriented.thumbnail(pixels, pixels))?;
            fs::create_dir_all(thumbnail_dir()).map_err(|err| io_error_message(err, &thumbnail_dir()))?;
            crate::photo_io::publish(cache_path, &encoded).map_err(|err| io_error_message(err, cache_path))?;
            Ok(thumbnail_file_result(path, cache_path, "image/jpeg", "generated"))
        }
        Err(err) => Ok(missing_thumbnail(
            path,
            format!("Image cannot be decoded: {err}"),
        )),
    }
}

#[cfg(target_os = "linux")]
fn cloud_thumbnail(path: &Path) -> Result<ThumbnailResult, String> {
    let source = crate::photoshot::display_image_path(path);
    let item = crate::onedrive::preview_info(&source)?;
    let cache = cache_path_for(&source, item.modified_ms.unwrap_or_default(), item.size);
    if cache.is_file() {
        return Ok(thumbnail_file_result(
            path,
            &cache,
            "image/jpeg",
            "generated",
        ));
    }
    if let Some(file) = os_thumbnail(&source, FALLBACK_SIZES) {
        return Ok(thumbnail_file_result(path, &file, "image/png", "os"));
    }
    if let Some(bytes) = crate::onedrive::preview(&source, THUMB_SIZE as i32) {
        let thumb = generated_thumbnail(path, &bytes, &cache, THUMB_SIZE)?;
        if thumb.file_path.is_some() {
            return Ok(thumb);
        }
    }
    crate::workers::checkpoint()?;
    if item.is_jpeg {
        // Keep the stream open so a JPEG without EXIF does not need a second download.
        let stream = crate::onedrive::reader(&source).map_err(|e| e.to_string())?;
        let mut reader = std::io::BufReader::with_capacity(128 * 1024, stream);
        let mut original = Vec::new();
        reader
            .by_ref()
            .take(128 * 1024)
            .read_to_end(&mut original)
            .map_err(|e| e.to_string())?;
        if let Some(bytes) = embedded_jpeg_thumbnail(&original) {
            fs::create_dir_all(thumbnail_dir()).map_err(|e| e.to_string())?;
            crate::photo_io::publish(&cache, &bytes).map_err(|e| e.to_string())?;
            return Ok(thumbnail_file_result(
                path,
                &cache,
                "image/jpeg",
                "embedded",
            ));
        }
        crate::workers::checkpoint()?;
        reader
            .read_to_end(&mut original)
            .map_err(|e| e.to_string())?;
        if original.len() as u64 != item.size {
            return Err("Incomplete OneDrive download. Refresh and retry.".into());
        }
        return generated_thumbnail(path, &original, &cache, THUMB_SIZE);
    }
    crate::workers::checkpoint()?;
    let viewable = crate::photoshot::resolve_viewable_path(&source)?;
    let bytes = crate::photo_io::bytes(&viewable).map_err(|e| e.to_string())?;
    generated_thumbnail(path, &bytes, &cache, THUMB_SIZE)
}

const FALLBACK_SIZES: &[&str] = &["large", "x-large", "xx-large", "normal"];

fn grid_sizes(pixels: u32) -> &'static [&'static str] {
    match pixels {
        1024 => &["xx-large"],
        512 => &["x-large", "xx-large"],
        _ => &["large", "x-large", "xx-large"],
    }
}

pub fn grid_thumbnail(path: &Path, pixels: u32) -> Result<ThumbnailResult, String> {
    // Look up the system cache before reading even the JPEG header. A small
    // EXIF thumbnail or a previous zoom level must not hide a sharper preview.
    if let Some(file) = os_thumbnail(path, grid_sizes(pixels)) {
        return Ok(thumbnail_file_result(path, &file, "image/png", "os"));
    }
    // An embedded JPEG is a fast first pass over SMB. Once the user zooms,
    // a cache miss must read the actual photo, including on GVfs SMB mounts.
    let smb = crate::network::is_network_local_path(path);
    if (smb && pixels <= THUMB_SIZE) || (!smb && path.to_string_lossy().contains("/gvfs/")) {
        return load_thumbnail(path);
    }
    load_with_size(path, Some(pixels))
}

pub fn load_thumbnail(path: &Path) -> Result<ThumbnailResult, String> {
    load_with_size(path, None)
}

fn load_with_size(path: &Path, grid_size: Option<u32>) -> Result<ThumbnailResult, String> {
    // Let the same Chromium decoder handle thumbnails and viewer textures for
    // formats such as AVIF and SVG. The renderer downsizes inside its bounded queue.
    if let Some(mime) = crate::folders::viewer_mime(path) {
        let viewable = crate::photoshot::resolve_viewable_path(path)?;
        let mut result = thumbnail_file_result(path, &viewable, mime, "original");
        result.file_path = Some(crate::folders::local_fs_ui_path(&viewable));
        return Ok(result);
    }
    #[cfg(target_os = "linux")]
    if crate::storage::is_onedrive(path) {
        return cloud_thumbnail(path);
    }
    let viewable = match crate::photoshot::resolve_viewable_path(path) {
        Ok(viewable) => viewable,
        Err(err) => return Ok(missing_thumbnail(path, err)),
    };
    // A standalone RAW can resolve to a cached JPEG with its own thumbnails.
    if let Some(size) = grid_size {
        if viewable != path {
            if let Some(file) = os_thumbnail(&viewable, grid_sizes(size)) {
                return Ok(thumbnail_file_result(path, &file, "image/png", "os"));
            }
        }
    }
    load_jpeg_thumbnail(path, &viewable, grid_size)
}

fn load_jpeg_thumbnail(
    request_path: &Path,
    path: &Path,
    grid_size: Option<u32>,
) -> Result<ThumbnailResult, String> {
    if !is_jpeg_path(path) {
        return Ok(missing_thumbnail(request_path, "Not a JPEG"));
    }
    let metadata = fs::metadata(path).map_err(|err| io_error_message(err, path))?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0);
    let pixels = grid_size.unwrap_or(THUMB_SIZE);
    let mut cache_path = cache_path_for(path, modified_ms, metadata.len());
    if pixels != THUMB_SIZE {
        cache_path.set_extension(format!("{pixels}.jpg"));
    }
    if grid_size.is_none() {
        let headers = read_jpeg_header_bytes(path)?;
        if let Some(embedded) = embedded_jpeg_thumbnail(&headers) {
            let file_path = write_embedded_thumbnail(path, &embedded)?;
            return Ok(thumbnail_file_result(request_path, &file_path, "image/jpeg", "embedded"));
        }
        if let Some(os_path) = os_thumbnail(path, FALLBACK_SIZES) {
            return Ok(thumbnail_file_result(request_path, &os_path, "image/png", "os"));
        }
    }
    if cache_path.is_file() {
        return Ok(thumbnail_file_result(
            request_path,
            &cache_path,
            "image/jpeg",
            "generated",
        ));
    }
    let bytes = crate::photo_io::bytes(path).map_err(|err| io_error_message(err, path))?;
    if let Some(os_path) = store_linux_os_thumbnail(path, &bytes, pixels) {
        return Ok(thumbnail_file_result(request_path, &os_path, "image/png", "os"));
    }
    let result = generated_thumbnail(request_path, &bytes, &cache_path, pixels)?;
    // A damaged original can still have a usable camera preview.
    if grid_size.is_some() && result.file_path.is_none() {
        if let Some(embedded) = embedded_jpeg_thumbnail(&bytes) {
            let file = write_embedded_thumbnail(path, &embedded)?;
            return Ok(thumbnail_file_result(request_path, &file, "image/jpeg", "embedded"));
        }
    }
    Ok(result)
}

pub fn try_embedded_thumbnail(path: &Path) -> Result<Option<ThumbnailResult>, String> {
    if crate::storage::is_onedrive(path) {
        // load_thumbnail checks remote previews before opening the original.
        return Ok(None);
    }
    let display = crate::photoshot::display_image_path(path);
    if crate::photoshot::is_arw_path(&display) {
        return Ok(None);
    }
    if !is_jpeg_path(&display) {
        return Ok(None);
    }
    let bytes = read_jpeg_header_bytes(&display)?;
    if let Some(embedded) = embedded_jpeg_thumbnail(&bytes) {
        let file_path = write_embedded_thumbnail(&display, &embedded)?;
        return Ok(Some(thumbnail_file_result(
            path,
            &file_path,
            "image/jpeg",
            "embedded",
        )));
    }
    Ok(None)
}

pub fn read_image_path(path: &Path) -> Result<String, String> {
    if !crate::storage::is_onedrive(path) && !path.is_file() {
        return Err("File disappeared during open".into());
    }
    let viewable = crate::photoshot::resolve_viewable_path(path)?;
    if crate::folders::viewer_mime(&viewable).is_some() {
        return Ok(crate::folders::local_fs_ui_path(&viewable));
    }
    let header = read_jpeg_header_bytes(&viewable)?;
    if header.len() < 2 || header[0] != 0xFF || header[1] != 0xD8 {
        return Err(if crate::photoshot::is_arw_path(path) {
            "ARW cannot be rendered".into()
        } else {
            "Image cannot be decoded".into()
        });
    }
    Ok(crate::folders::local_fs_ui_path(&absolute_path(&viewable)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn viewer_decodes_non_jpeg_sources_without_jpeg_header_checks() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("test.PnG");
        fs::write(&image, include_bytes!("../../scripts/fixtures/formats/square.png")).unwrap();
        let thumb = load_thumbnail(&image).unwrap();
        assert_eq!(thumb.source, "original");
        assert_eq!(thumb.mime.as_deref(), Some("image/png"));
        assert_eq!(thumb.file_path.unwrap(), read_image_path(&image).unwrap());
        assert!(try_embedded_thumbnail(&image).unwrap().is_none());
        let other = dir.path().join("test.txt");
        fs::rename(&image, &other).unwrap();
        assert!(read_image_path(&other).is_err());
        assert!(load_thumbnail(&other).unwrap().file_path.is_none());
    }

    struct CacheHomeGuard {
        dir: PathBuf,
        _root: tempfile::TempDir,
    }

    impl CacheHomeGuard {
        fn new() -> Self {
            let (root, dir) = crate::test_dir();
            TEST_THUMBNAIL_ROOT.with(|slot| {
                *slot.borrow_mut() = Some(dir.join("thumbnails"));
            });
            Self { dir, _root: root }
        }
    }

    impl Drop for CacheHomeGuard {
        fn drop(&mut self) {
            TEST_THUMBNAIL_ROOT.with(|slot| {
                *slot.borrow_mut() = None;
            });
        }
    }

    fn write_plain_jpeg(path: &Path, color: [u8; 3]) {
        let image = image::RgbImage::from_pixel(20, 16, image::Rgb(color));
        image.save(path).unwrap();
    }

    fn jpeg_with_embedded_thumb(full: &[u8], thumb: &[u8]) -> Vec<u8> {
        let length = (thumb.len() + 2) as u16;
        let mut out = Vec::new();
        out.extend_from_slice(&full[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(thumb);
        out.extend_from_slice(&full[2..]);
        out
    }

    fn with_exif(full: &[u8], primary: u16, thumb: Option<(&[u8], Option<u16>)>) -> Vec<u8> {
        let field = |ifd_num, value| exif::Field {
            tag: Tag::Orientation,
            ifd_num,
            value: exif::Value::Short(vec![value]),
        };
        let main = field(In::PRIMARY, primary);
        let thumbnail = thumb.and_then(|(_, o)| o).map(|o| field(In::THUMBNAIL, o));
        let mut writer = exif::experimental::Writer::new();
        writer.push_field(&main);
        if let Some(ref tag) = thumbnail {
            writer.push_field(tag);
        }
        if let Some((jpeg, _)) = thumb {
            writer.set_jpeg(jpeg, In::THUMBNAIL);
        }
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, true).unwrap();
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend(tiff.into_inner());
        jpeg_with_embedded_thumb(full, &payload)
    }

    fn landscape_thumbnail() -> Vec<u8> {
        let image = image::RgbImage::from_fn(48, 32, |x, _| {
            image::Rgb(if x < 24 { [255, 0, 0] } else { [0, 0, 255] })
        });
        encode_jpeg_raw(image.into()).unwrap()
    }

    #[test]
    fn jpeg_markers_in_metadata_do_not_replace_the_photo_with_a_broken_preview() {
        let _cache = CacheHomeGuard::new();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("export.codex.jpg");
        let full = landscape_thumbnail();
        let metadata = b"Exif\0\0II*\0\x08\0\0\0\0\0\0\0\0\0\xff\xd8\xff\x08\xff\xff\x6d\xf4\xff\xd9";
        let original = jpeg_with_embedded_thumb(&full, metadata);
        assert!(scan_embedded_jpeg(&original).is_some());
        fs::write(&file, &original).unwrap();
        assert!(try_embedded_thumbnail(&file).unwrap().is_none());
        let result = load_thumbnail(&file).unwrap();
        assert!(matches!(result.source.as_str(), "os" | "generated"));
        let preview = image::open(result.file_path.unwrap()).unwrap().to_rgb8();
        assert!(preview.get_pixel(0, 0)[0] > 220);
        assert_eq!(fs::read(&file).unwrap(), original);
    }

    #[test]
    fn both_thumbnail_commands_rotate_camera_preview_once_without_changing_original() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("portrait.JPG");
        let thumb = landscape_thumbnail();
        let original = with_exif(&thumb, 8, Some((&thumb, Some(8))));
        fs::write(&file, &original).unwrap();
        for result in [load_thumbnail(&file).unwrap(), try_embedded_thumbnail(&file).unwrap().unwrap()] {
            assert_eq!(result.source, "embedded");
            let bytes = fs::read(result.file_path.unwrap()).unwrap();
            assert_eq!(jpeg_orientation(&bytes), None);
            let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
            assert_eq!(image.dimensions(), (32, 48));
            // Orientation 8 puts the blue right half at the top.
            assert!(image.get_pixel(16, 8)[2] > 220);
            assert!(image.get_pixel(16, 40)[0] > 220);
        }
        assert_eq!(fs::read(file).unwrap(), original);
    }

    #[test]
    fn thumbnail_orientation_takes_priority_then_embedded_tag_then_photo() {
        let plain = landscape_thumbnail();
        let tagged = with_exif(&plain, 8, None);
        for (embedded, tag, expected) in [
            (&plain, None, 6),
            (&plain, Some(1), 1),
            (&plain, Some(0), 6),
            (&tagged, None, 8),
            (&tagged, Some(1), 1),
            (&tagged, Some(6), 6),
        ] {
            let camera = with_exif(&plain, 6, Some((embedded, tag)));
            let bytes = embedded_jpeg_thumbnail(&camera).unwrap();
            assert_eq!(jpeg_orientation(&bytes), None);
            let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
            if expected == 1 {
                assert_eq!(image.dimensions(), (48, 32));
            } else {
                assert_eq!(image.dimensions(), (32, 48));
                assert!(image.get_pixel(16, 8)[if expected == 6 { 0 } else { 2 }] > 220);
            }
        }
    }

    #[test]
    fn cache_key_changes_when_mtime_or_size_changes() {
        let path = Path::new("/tmp/amba-cache-key.jpg");
        let first = cache_key(path, 1000, 50);
        let same = cache_key(path, 1000, 50);
        let mtime_changed = cache_key(path, 1001, 50);
        let size_changed = cache_key(path, 1000, 51);
        assert_eq!(first, same);
        assert_ne!(first, mtime_changed);
        assert_ne!(first, size_changed);
    }

    #[test]
    fn generated_cache_lives_under_os_temp_dir() {
        let _cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg, [9, 8, 7]);
        let result = load_thumbnail(&jpeg).unwrap();
        #[cfg(target_os = "linux")]
        {
            assert_eq!(result.source, "os");
            let file_path = PathBuf::from(result.file_path.unwrap());
            assert!(file_path.starts_with(_cache.dir.join("thumbnails").join("large")));
            assert!(file_path.is_file());
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(result.source, "generated");
            let metadata = fs::metadata(&jpeg).unwrap();
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as i64)
                .unwrap_or(0);
            let cache_path = cache_path_for(&jpeg, modified_ms, metadata.len());
            assert!(cache_path.starts_with(crate::state::runtime_dir()));
            assert!(thumbnail_dir().starts_with(crate::state::runtime_dir()));
            assert!(cache_path.is_file());
        }
    }

    #[test]
    fn stale_generated_cache_does_not_skip_embedded_thumbnail() {
        let _cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("with-thumb.jpg");
        write_plain_jpeg(&jpeg, [1, 2, 3]);
        let generated = load_thumbnail(&jpeg).unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(generated.source, "os");
        #[cfg(not(target_os = "linux"))]
        assert_eq!(generated.source, "generated");

        let full = fs::read(&jpeg).unwrap();
        let thumb_path = dir.join("thumb.jpg");
        write_plain_jpeg(&thumb_path, [200, 10, 10]);
        let thumb = fs::read(&thumb_path).unwrap();
        fs::write(&jpeg, jpeg_with_embedded_thumb(&full, &thumb)).unwrap();

        let result = load_thumbnail(&jpeg).unwrap();
        assert_eq!(result.source, "embedded");
    }

    #[cfg(unix)]
    #[test]
    fn linux_thumbnail_uri_is_encoded_file_uri() {
        let uri = linux_file_uri(Path::new("/tmp/amba photos/a b.jpg"));
        assert!(uri.starts_with("file:///"));
        assert!(uri.contains("%20"));
        assert!(!uri.contains(' '));
        let paren = linux_file_uri(Path::new("/tmp/album (1)/shot.jpg"));
        assert!(paren.contains("%28"));
        assert!(paren.contains("%29"));
        assert!(!paren.contains('('));
    }

    #[test]
    fn fresh_generated_cache_hit_skips_undecodable_jpeg_body() {
        let _cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        let mut body = vec![0xFF, 0xD8, 0xFF, 0xD9];
        body.extend(std::iter::repeat(0x11).take(64));
        fs::write(&jpeg, &body).unwrap();

        let metadata = fs::metadata(&jpeg).unwrap();
        let modified_ms = metadata
            .modified()
            .ok()
            .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let cache_path = cache_path_for(&jpeg, modified_ms, metadata.len());
        fs::create_dir_all(thumbnail_dir()).unwrap();
        write_plain_jpeg(&cache_path, [21, 22, 23]);

        let result = load_thumbnail(&jpeg).unwrap();
        assert_eq!(result.source, "generated");
        assert!(result.file_path.is_some());
    }

    #[test]
    fn changed_mtime_invalidates_generated_cache_entry() {
        let cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg, [4, 5, 6]);
        fs::write(cache.dir.join("thumbnails"), b"not-a-dir").unwrap();
        let first_meta = fs::metadata(&jpeg).unwrap();
        let first_mtime = first_meta
            .modified()
            .ok()
            .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let first_cache = cache_path_for(&jpeg, first_mtime, first_meta.len());
        load_thumbnail(&jpeg).unwrap();
        assert!(first_cache.is_file());

        let later = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&jpeg)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let second_meta = fs::metadata(&jpeg).unwrap();
        let second_mtime = second_meta
            .modified()
            .ok()
            .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        assert_ne!(first_mtime, second_mtime);
        let second_cache = cache_path_for(&jpeg, second_mtime, second_meta.len());
        assert_ne!(first_cache, second_cache);
        load_thumbnail(&jpeg).unwrap();
        assert!(second_cache.is_file());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn os_cache_hit_returns_valid_freedesktop_thumbnail() {
        let cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg, [11, 22, 33]);
        let first = load_thumbnail(&jpeg).unwrap();
        assert_eq!(first.source, "os");
        let second = load_thumbnail(&jpeg).unwrap();
        assert_eq!(second.source, "os");
        assert_eq!(first.file_path, second.file_path);
        let png = fs::read(first.file_path.unwrap()).unwrap();
        let texts = png_text_map(&png).unwrap();
        assert_eq!(
            texts.get("Thumb::URI").map(String::as_str),
            Some(linux_file_uri(&jpeg).as_str())
        );
        assert!(texts.contains_key("Thumb::MTime"));
        assert!(cache.dir.join("thumbnails").join("large").is_dir());
        let _ = cache;
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn grid_uses_the_smallest_sufficient_system_preview_before_exif() {
        let cache = CacheHomeGuard::new();
        let jpeg = cache.dir.join("camera.jpg");
        let full = image::RgbImage::new(1200, 800);
        let full = encode_jpeg_raw(full.into()).unwrap();
        let embedded = landscape_thumbnail();
        fs::write(&jpeg, with_exif(&full, 6, Some((&embedded, None)))).unwrap();
        assert_eq!(load_thumbnail(&jpeg).unwrap().source, "embedded");

        let preview = |pixels| {
            let thumb = grid_thumbnail(&jpeg, pixels).unwrap();
            assert_eq!(thumb.source, "os");
            PathBuf::from(thumb.file_path.unwrap())
        };
        let large = preview(256);
        let xl = preview(512);
        let xxl = preview(1024);
        for (file, size, dir) in [
            (&large, 256, "large"), (&xl, 512, "x-large"), (&xxl, 1024, "xx-large"),
        ] {
            assert_eq!(file.parent().unwrap().file_name().unwrap(), dir);
            assert_eq!(image::image_dimensions(file).unwrap().1, size);
            assert_eq!(&preview(size), file);
        }
        fs::remove_file(&xl).unwrap();
        assert_eq!(preview(512), xxl);
        assert_eq!(preview(256), large);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stale_os_thumbnail_is_treated_as_a_miss() {
        let _cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg, [40, 41, 42]);
        let first = load_thumbnail(&jpeg).unwrap();
        assert_eq!(first.source, "os");
        let later = SystemTime::now() + Duration::from_secs(8);
        fs::File::options()
            .write(true)
            .open(&jpeg)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let second = load_thumbnail(&jpeg).unwrap();
        assert_eq!(second.source, "os");
        assert_ne!(first.file_path, None);
        let png = fs::read(second.file_path.unwrap()).unwrap();
        let texts = png_text_map(&png).unwrap();
        assert_eq!(
            texts.get("Thumb::MTime").and_then(|value| value.parse::<u64>().ok()),
            file_mtime_secs(&jpeg)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unwritable_os_cache_falls_back_to_tmp_generation() {
        let cache = CacheHomeGuard::new();
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg, [70, 71, 72]);
        fs::create_dir_all(&cache.dir).unwrap();
        fs::write(cache.dir.join("thumbnails"), b"not-a-dir").unwrap();
        let _ = cache;
        let result = load_thumbnail(&jpeg).unwrap();
        assert_eq!(result.source, "generated");
        assert!(result.file_path.is_some());
    }
}
