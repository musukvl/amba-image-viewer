use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::folders::{self, io_error_message, is_jpeg_path};
use crate::photoshot;

#[derive(Clone)]
struct IfdEntry {
    tag: u16,
    typ: u16,
    count: u32,
    value: Vec<u8>,
}

fn u16_from(bytes: &[u8], le: bool) -> u16 {
    if le {
        u16::from_le_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

fn u32_from(bytes: &[u8], le: bool) -> u32 {
    if le {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    } else {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16, le: bool) {
    if le {
        out.extend_from_slice(&value.to_le_bytes());
    } else {
        out.extend_from_slice(&value.to_be_bytes());
    }
}

fn push_u32(out: &mut Vec<u8>, value: u32, le: bool) {
    if le {
        out.extend_from_slice(&value.to_le_bytes());
    } else {
        out.extend_from_slice(&value.to_be_bytes());
    }
}

fn type_size(typ: u16) -> usize {
    match typ {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

fn parse_ifd(tiff: &[u8], offset: u32, le: bool) -> Result<Vec<IfdEntry>, String> {
    let start = offset as usize;
    if start + 2 > tiff.len() {
        return Err("JPEG EXIF could not be read".into());
    }
    let count = u16_from(&tiff[start..start + 2], le) as usize;
    let mut entries = Vec::new();
    for index in 0..count {
        let entry_at = start + 2 + index * 12;
        if entry_at + 12 > tiff.len() {
            return Err("JPEG EXIF could not be read".into());
        }
        let tag = u16_from(&tiff[entry_at..entry_at + 2], le);
        let typ = u16_from(&tiff[entry_at + 2..entry_at + 4], le);
        let count = u32_from(&tiff[entry_at + 4..entry_at + 8], le);
        let bytes = type_size(typ).saturating_mul(count as usize);
        let value = if bytes <= 4 {
            tiff[entry_at + 8..entry_at + 12].to_vec()
        } else {
            let value_at = u32_from(&tiff[entry_at + 8..entry_at + 12], le) as usize;
            if value_at + bytes > tiff.len() {
                return Err("JPEG EXIF could not be read".into());
            }
            tiff[value_at..value_at + bytes].to_vec()
        };
        entries.push(IfdEntry {
            tag,
            typ,
            count,
            value,
        });
    }
    Ok(entries)
}

fn dms_rationals(value: f64, le: bool) -> Vec<u8> {
    let abs = value.abs();
    let degrees = abs.floor() as u32;
    let minutes_full = (abs - f64::from(degrees)) * 60.0;
    let minutes = minutes_full.floor() as u32;
    let seconds = ((minutes_full - f64::from(minutes)) * 60.0 * 10_000.0).round() as u32;
    let mut out = Vec::new();
    for (num, den) in [(degrees, 1), (minutes, 1), (seconds, 10_000)] {
        push_u32(&mut out, num, le);
        push_u32(&mut out, den, le);
    }
    out
}

fn gps_entries(latitude: f64, longitude: f64, le: bool) -> Vec<IfdEntry> {
    let lat_ref = if latitude < 0.0 { b"S\0" } else { b"N\0" };
    let lon_ref = if longitude < 0.0 { b"W\0" } else { b"E\0" };
    vec![
        IfdEntry {
            tag: 1,
            typ: 2,
            count: 2,
            value: lat_ref.to_vec(),
        },
        IfdEntry {
            tag: 2,
            typ: 5,
            count: 3,
            value: dms_rationals(latitude, le),
        },
        IfdEntry {
            tag: 3,
            typ: 2,
            count: 2,
            value: lon_ref.to_vec(),
        },
        IfdEntry {
            tag: 4,
            typ: 5,
            count: 3,
            value: dms_rationals(longitude, le),
        },
    ]
}

fn write_ifd(entries: &[IfdEntry], start: u32, le: bool, next_ifd: u32) -> (Vec<u8>, Vec<u8>) {
    let mut table = Vec::new();
    let mut extra = Vec::new();
    push_u16(&mut table, entries.len() as u16, le);
    let extra_base = start + 2 + (entries.len() as u32) * 12 + 4;
    for entry in entries {
        push_u16(&mut table, entry.tag, le);
        push_u16(&mut table, entry.typ, le);
        push_u32(&mut table, entry.count, le);
        if entry.value.len() <= 4 {
            let mut inline = entry.value.clone();
            inline.resize(4, 0);
            table.extend_from_slice(&inline);
        } else {
            let offset = extra_base + extra.len() as u32;
            push_u32(&mut table, offset, le);
            extra.extend_from_slice(&entry.value);
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
        }
    }
    push_u32(&mut table, next_ifd, le);
    (table, extra)
}

fn next_ifd_offset(tiff: &[u8], offset: u32, le: bool) -> u32 {
    let start = offset as usize;
    if start + 2 > tiff.len() {
        return 0;
    }
    let count = u16_from(&tiff[start..start + 2], le) as usize;
    let next_at = start + 2 + count * 12;
    if next_at + 4 > tiff.len() {
        return 0;
    }
    u32_from(&tiff[next_at..next_at + 4], le)
}

fn pointer_value(entry: &IfdEntry, le: bool) -> Option<u32> {
    if entry.value.len() < 4 {
        return None;
    }
    Some(u32_from(&entry.value[..4], le))
}

fn set_pointer(entry: &mut IfdEntry, offset: u32, le: bool) {
    entry.typ = 4;
    entry.count = 1;
    entry.value = if le {
        offset.to_le_bytes().to_vec()
    } else {
        offset.to_be_bytes().to_vec()
    };
}

fn ifd_size(entries: &[IfdEntry]) -> u32 {
    let extra: usize = entries
        .iter()
        .map(|entry| {
            if entry.value.len() <= 4 {
                0
            } else {
                entry.value.len() + entry.value.len() % 2
            }
        })
        .sum();
    2 + (entries.len() as u32) * 12 + 4 + extra as u32
}

fn build_tiff(tiff_in: Option<&[u8]>, latitude: f64, longitude: f64, le_hint: bool) -> Vec<u8> {
    let le = tiff_in
        .map(|tiff| tiff.len() >= 2 && &tiff[0..2] == b"II")
        .unwrap_or(le_hint);
    let mut ifd0 = Vec::new();
    let mut exif_ifd = None;
    let mut interop_ifd = None;
    let mut ifd1 = None;
    if let Some(tiff) = tiff_in {
        if tiff.len() >= 8 {
            let ifd0_offset = u32_from(&tiff[4..8], le);
            ifd0 = parse_ifd(tiff, ifd0_offset, le).unwrap_or_default();
            if let Some(offset) = ifd0
                .iter()
                .find(|entry| entry.tag == 0x8769)
                .and_then(|entry| pointer_value(entry, le))
            {
                let entries = parse_ifd(tiff, offset, le).unwrap_or_default();
                if let Some(interop_offset) = entries
                    .iter()
                    .find(|entry| entry.tag == 0xA005)
                    .and_then(|entry| pointer_value(entry, le))
                {
                    interop_ifd = parse_ifd(tiff, interop_offset, le).ok();
                }
                exif_ifd = Some(entries);
            }
            let next = next_ifd_offset(tiff, ifd0_offset, le);
            if next != 0 {
                ifd1 = parse_ifd(tiff, next, le).ok();
            }
        }
    }

    ifd0.retain(|entry| entry.tag != 0x8825);
    ifd0.push(IfdEntry {
        tag: 0x8825,
        typ: 4,
        count: 1,
        value: vec![0, 0, 0, 0],
    });
    ifd0.sort_by_key(|entry| entry.tag);
    if let Some(entries) = exif_ifd.as_mut() {
        entries.sort_by_key(|entry| entry.tag);
    }

    let mut cursor = 8u32;
    let ifd0_start = cursor;
    cursor += ifd_size(&ifd0);
    let exif_start = exif_ifd.as_ref().map(|entries| {
        let start = cursor;
        cursor += ifd_size(entries);
        start
    });
    let interop_start = interop_ifd.as_ref().map(|entries| {
        let start = cursor;
        cursor += ifd_size(entries);
        start
    });
    let gps_start = cursor;
    cursor += ifd_size(&gps_entries(latitude, longitude, le));
    let ifd1_start = ifd1.as_ref().map(|entries| {
        let start = cursor;
        cursor += ifd_size(entries);
        start
    });

    if let Some(entry) = ifd0.iter_mut().find(|entry| entry.tag == 0x8825) {
        set_pointer(entry, gps_start, le);
    }
    if let (Some(entry), Some(start)) = (
        ifd0.iter_mut().find(|entry| entry.tag == 0x8769),
        exif_start,
    ) {
        set_pointer(entry, start, le);
    }
    if let (Some(entries), Some(start)) = (exif_ifd.as_mut(), interop_start) {
        if let Some(entry) = entries.iter_mut().find(|entry| entry.tag == 0xA005) {
            set_pointer(entry, start, le);
        }
    }

    let mut tiff = Vec::new();
    if le {
        tiff.extend_from_slice(b"II");
        push_u16(&mut tiff, 42, true);
    } else {
        tiff.extend_from_slice(b"MM");
        push_u16(&mut tiff, 42, false);
    }
    push_u32(&mut tiff, ifd0_start, le);

    let (table, extra) = write_ifd(&ifd0, ifd0_start, le, ifd1_start.unwrap_or(0));
    tiff.extend_from_slice(&table);
    tiff.extend_from_slice(&extra);
    if let (Some(entries), Some(start)) = (exif_ifd.as_ref(), exif_start) {
        let (table, extra) = write_ifd(entries, start, le, 0);
        tiff.extend_from_slice(&table);
        tiff.extend_from_slice(&extra);
    }
    if let (Some(entries), Some(start)) = (interop_ifd.as_ref(), interop_start) {
        let (table, extra) = write_ifd(entries, start, le, 0);
        tiff.extend_from_slice(&table);
        tiff.extend_from_slice(&extra);
    }
    let (table, extra) = write_ifd(&gps_entries(latitude, longitude, le), gps_start, le, 0);
    tiff.extend_from_slice(&table);
    tiff.extend_from_slice(&extra);
    if let (Some(entries), Some(start)) = (ifd1.as_ref(), ifd1_start) {
        let (table, extra) = write_ifd(entries, start, le, 0);
        tiff.extend_from_slice(&table);
        tiff.extend_from_slice(&extra);
    }
    tiff
}

fn find_exif_app1(jpeg: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return None;
    }
    let mut index = 2;
    while index + 3 < jpeg.len() {
        if jpeg[index] != 0xFF {
            break;
        }
        let marker = jpeg[index + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let length = u16::from_be_bytes([jpeg[index + 2], jpeg[index + 3]]) as usize;
        if length < 2 || index + 2 + length > jpeg.len() {
            break;
        }
        if marker == 0xE1 {
            let payload = &jpeg[index + 4..index + 2 + length];
            if payload.starts_with(b"Exif\0\0") {
                return Some((index, 2 + length, payload[6..].to_vec()));
            }
        }
        index += 2 + length;
    }
    None
}

fn encode_app1(tiff: &[u8]) -> Result<Vec<u8>, String> {
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(tiff);
    if payload.len() + 2 > u16::MAX as usize {
        return Err("JPEG EXIF is too large to update".into());
    }
    let mut app1 = vec![0xFF, 0xE1];
    app1.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    app1.extend_from_slice(&payload);
    Ok(app1)
}

pub fn write_jpeg_gps(path: &Path, latitude: f64, longitude: f64) -> Result<(), String> {
    if !is_jpeg_path(path) {
        return Err(format!("{} is not a JPEG", path.display()));
    }
    let jpeg = fs::read(path).map_err(|err| io_error_message(err, path))?;
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err(format!("Could not write GPS to {}", path.display()));
    }
    let (tiff_in, le, replace) = if let Some((start, length, tiff)) = find_exif_app1(&jpeg) {
        if tiff.len() < 8 {
            return Err(format!("Could not write GPS to {}", path.display()));
        }
        let le = &tiff[0..2] == b"II";
        (Some(tiff), le, Some((start, length)))
    } else {
        (None, true, None)
    };
    let tiff = build_tiff(tiff_in.as_deref(), latitude, longitude, le);
    let app1 = encode_app1(&tiff)?;
    let mut out = Vec::with_capacity(jpeg.len() + app1.len());
    if let Some((start, length)) = replace {
        out.extend_from_slice(&jpeg[..start]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[start + length..]);
    } else {
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[2..]);
    }
    let tmp = path.with_extension("amba-gps-tmp");
    fs::write(&tmp, out).map_err(|err| io_error_message(err, path))?;
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        io_error_message(err, path)
    })?;
    Ok(())
}

fn xmp_coord(value: f64, positive: char, negative: char) -> String {
    let reference = if value < 0.0 { negative } else { positive };
    format!("{:.8}{reference}", value.abs())
}

fn upsert_xmp_tag(xml: &str, tag: &str, value: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let (Some(start), Some(end)) = (xml.find(&open), xml.find(&close)) {
        if end > start {
            let mut next = String::new();
            next.push_str(&xml[..start + open.len()]);
            next.push_str(value);
            next.push_str(&xml[end..]);
            return next;
        }
    }
    let insertion = format!("<{tag}>{value}</{tag}>");
    if let Some(index) = xml.rfind("</rdf:Description>") {
        let mut next = String::new();
        next.push_str(&xml[..index]);
        next.push_str(&insertion);
        next.push_str(&xml[index..]);
        return next;
    }
    format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/">
   {insertion}
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#
    )
}

pub fn write_sidecar_gps(path: &Path, latitude: f64, longitude: f64) -> Result<(), String> {
    let xml = if path.is_file() {
        fs::read_to_string(path).map_err(|err| io_error_message(err, path))?
    } else {
        String::new()
    };
    let with_lat = upsert_xmp_tag(
        &xml,
        "exif:GPSLatitude",
        &xmp_coord(latitude, 'N', 'S'),
    );
    let with_lon = upsert_xmp_tag(
        &with_lat,
        "exif:GPSLongitude",
        &xmp_coord(longitude, 'E', 'W'),
    );
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| io_error_message(err, parent))?;
    }
    fs::write(path, with_lon).map_err(|err| io_error_message(err, path))?;
    Ok(())
}

fn sidecar_for_jpeg(jpeg: &Path) -> PathBuf {
    if let Some(existing) = folders::find_sidecar(jpeg) {
        return existing;
    }
    let parent = jpeg.parent().unwrap_or_else(|| Path::new(""));
    let stem = jpeg
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("photo");
    parent.join(format!("{stem}.xmp"))
}

fn sidecar_for_shot(shot: &photoshot::Photoshot) -> PathBuf {
    if let Some(sidecar) = shot.sidecars.first() {
        return sidecar.path.clone();
    }
    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        return sidecar_for_jpeg(&jpeg.path);
    }
    let parent = shot.path.parent().unwrap_or_else(|| Path::new(""));
    parent.join(format!("{}.xmp", shot.stem))
}

pub fn gps_targets(path: &Path) -> Result<(Option<PathBuf>, PathBuf), String> {
    if photoshot::is_arw_path(path) || photoshot::shot_for_path(path).is_some() {
        if let Some(shot) = photoshot::shot_for_path(path) {
            if shot.renderings.iter().any(|member| member.path == path) {
                return Ok((Some(path.to_path_buf()), sidecar_for_jpeg(path)));
            }
            let jpeg = shot.preview_jpeg.as_ref().map(|member| member.path.clone());
            return Ok((jpeg, sidecar_for_shot(&shot)));
        }
    }
    if is_jpeg_path(path) {
        return Ok((Some(path.to_path_buf()), sidecar_for_jpeg(path)));
    }
    Err("Select a photo to set its position".into())
}

pub fn set_photo_positions(paths: &[String], latitude: f64, longitude: f64) -> Result<String, String> {
    if !latitude.is_finite()
        || !longitude.is_finite()
        || !(-90.0..=90.0).contains(&latitude)
        || !(-180.0..=180.0).contains(&longitude)
    {
        return Err("Position is invalid".into());
    }
    if paths.is_empty() {
        return Err("Select a photo to set its position".into());
    }
    let mut errors = Vec::new();
    let mut written = 0usize;
    for raw in paths {
        let path = folders::decode_ui_path(raw);
        match gps_targets(&path) {
            Ok((jpeg, sidecar)) => {
                if let Some(jpeg) = jpeg.as_ref() {
                    if let Err(err) = write_jpeg_gps(jpeg, latitude, longitude) {
                        errors.push(format!("{}: {err}", jpeg.display()));
                        continue;
                    }
                }
                if let Err(err) = write_sidecar_gps(&sidecar, latitude, longitude) {
                    errors.push(format!("{}: {err}", sidecar.display()));
                    continue;
                }
                written += 1;
                crate::folder_cache::invalidate(&path);
            }
            Err(err) => errors.push(format!("{raw}: {err}")),
        }
    }
    if errors.is_empty() {
        Ok(format!("Set position for {written} photos"))
    } else {
        Err(format!(
            "Could not write position for every photo: {}",
            errors.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-gps-write-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_gps_into_jpeg_and_sidecar() {
        let dir = temp_dir("jpeg");
        let jpeg = dir.join("photo.jpg");
        image::RgbImage::from_pixel(12, 8, image::Rgb([10, 20, 30]))
            .save(&jpeg)
            .unwrap();
        write_jpeg_gps(&jpeg, 59.437, 24.7536).unwrap();
        let meta = metadata::read_metadata(&jpeg).unwrap();
        assert!((meta.latitude.unwrap() - 59.437).abs() < 0.0002);
        assert!((meta.longitude.unwrap() - 24.7536).abs() < 0.0002);
        let sidecar = dir.join("photo.xmp");
        write_sidecar_gps(&sidecar, 59.437, 24.7536).unwrap();
        let xml = fs::read_to_string(sidecar).unwrap();
        assert!(xml.contains("exif:GPSLatitude"));
        assert!(xml.contains("59.43700000N"));
    }

    #[test]
    fn photoshot_write_updates_jpeg_and_leaves_arw_unchanged() {
        let dir = temp_dir("shot");
        let sample = Path::new("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW");
        let jpeg_sample = Path::new("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW.jpg");
        if !sample.is_file() || !jpeg_sample.is_file() {
            return;
        }
        fs::copy(sample, dir.join("AAAA.arw")).unwrap();
        fs::copy(jpeg_sample, dir.join("AAAA.jpg")).unwrap();
        let before = fs::read(dir.join("AAAA.arw")).unwrap();
        set_photo_positions(
            &[dir.join("AAAA.arw").to_string_lossy().into_owned()],
            10.5,
            20.25,
        )
        .unwrap();
        let after = fs::read(dir.join("AAAA.arw")).unwrap();
        assert_eq!(before, after);
        let meta = metadata::read_metadata(&dir.join("AAAA.jpg")).unwrap();
        assert!((meta.latitude.unwrap() - 10.5).abs() < 0.0002);
        assert!(dir.join("AAAA.xmp").is_file() || dir.join("AAAA.jpg.xmp").is_file());
    }

    #[test]
    fn write_failure_is_reported_and_remaining_photos_are_still_written() {
        let dir = temp_dir("partial");
        let good = dir.join("good.jpg");
        let bad = dir.join("bad.jpg");
        image::RgbImage::from_pixel(12, 8, image::Rgb([10, 20, 30]))
            .save(&good)
            .unwrap();
        fs::write(&bad, b"not-a-jpeg").unwrap();
        let err = set_photo_positions(
            &[
                bad.to_string_lossy().into_owned(),
                good.to_string_lossy().into_owned(),
            ],
            59.437,
            24.7536,
        )
        .unwrap_err();
        assert!(err.contains("Could not write position"));
        assert!(err.contains("bad.jpg"));
        let meta = metadata::read_metadata(&good).unwrap();
        assert!((meta.latitude.unwrap() - 59.437).abs() < 0.0002);
        assert!(dir.join("good.xmp").is_file());
    }

    #[test]
    fn arw_only_shot_creates_sidecar_with_coordinates() {
        let dir = temp_dir("arw-only");
        let sample = Path::new("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW");
        if !sample.is_file() {
            return;
        }
        let arw = dir.join("ONLY.ARW");
        fs::copy(sample, &arw).unwrap();
        let before = fs::read(&arw).unwrap();
        set_photo_positions(&[arw.to_string_lossy().into_owned()], 59.437, 24.7536).unwrap();
        let after = fs::read(&arw).unwrap();
        assert_eq!(before, after);
        let sidecar = dir.join("ONLY.xmp");
        assert!(sidecar.is_file());
        let xml = fs::read_to_string(&sidecar).unwrap();
        assert!(xml.contains("exif:GPSLatitude"));
        assert!(xml.contains("59.43700000N"));
        let meta = metadata::read_metadata(&arw).unwrap();
        assert!((meta.latitude.unwrap() - 59.437).abs() < 0.0002);
        assert!((meta.longitude.unwrap() - 24.7536).abs() < 0.0002);
        let points = metadata::folder_geo_points(&dir, false).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].latitude - 59.437).abs() < 0.0002);
    }
}
