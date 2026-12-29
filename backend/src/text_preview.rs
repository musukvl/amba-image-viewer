//! Bounded, read-only source preview. Never parse sidecars as settings here.
use crate::photo_io;
use serde_json::{Value, json};
use std::{path::Path, sync::LazyLock};

pub const LIMIT: usize = 1024 * 1024;

pub fn supported(path: &Path) -> bool {
    static FORMATS: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../electron/text-formats.json")).unwrap()
    });
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| FORMATS.get(ext.to_ascii_lowercase()).is_some())
}

pub fn read(path: &Path) -> Result<Value, String> {
    if !supported(path) || (!crate::storage::is_onedrive(path) && !path.is_file()) {
        return Err("Text preview is unavailable for this file.".into());
    }
    decode(photo_io::prefix(path, LIMIT + 1).map_err(|e| e.to_string())?)
}

pub fn decode(mut bytes: Vec<u8>) -> Result<Value, String> {
    let truncated = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let text = match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] | [0xfe, 0xff, rest @ ..] => {
            let decode = if bytes[0] == 0xff {
                u16::from_le_bytes
            } else {
                u16::from_be_bytes
            };
            let units = rest.chunks_exact(2).map(|p| decode([p[0], p[1]]));
            char::decode_utf16(units)
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        data => {
            let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data);
            match std::str::from_utf8(data) {
                Ok(s) => s.to_owned(),
                Err(e) if truncated && e.error_len().is_none() => {
                    String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned()
                }
                Err(_) => {
                    return Err(
                        "Unsupported text encoding. Use Open with… to view this file.".into(),
                    );
                }
            }
        }
    };
    if text.contains('\0') {
        return Err("This file contains binary data.".into());
    }
    Ok(json!({ "text": text, "truncated": truncated }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn previews_source_verbatim_even_when_the_recipe_is_invalid() {
        let (_temp, dir) = crate::test_dir();
        let file = dir.join("A.square.AMBA");
        let source = "# Пример\nsteps: [<script>\n";
        fs::write(&file, format!("\u{feff}{source}")).unwrap();
        assert_eq!(
            read(&file).unwrap(),
            json!({"text":source, "truncated":false})
        );
        let xmp = dir.join("A.xmp");
        let xml = "<xmp>Õhtu</xmp>";
        let bytes: Vec<_> = format!("\u{feff}{xml}")
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        fs::write(&xmp, &bytes).unwrap();
        assert_eq!(read(&xmp).unwrap()["text"], xml);
        assert_eq!(fs::read(&xmp).unwrap(), bytes);
    }

    #[test]
    fn rejects_non_text_and_truncates_at_a_character_boundary() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.jpg");
        fs::write(&photo, "photo").unwrap();
        assert!(read(&photo).is_err());
        let file = dir.join("readme.txt");
        fs::write(&file, "bad\0text").unwrap();
        assert!(read(&file).is_err());
        let prefix = "A".repeat(LIMIT - 1);
        fs::write(&file, format!("{prefix}Я")).unwrap();
        let preview = read(&file).unwrap();
        assert_eq!(preview["text"], prefix);
        assert_eq!(preview["truncated"], true);
    }
}
