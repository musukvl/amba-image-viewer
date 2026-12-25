use std::{
    fs,
    io::{BufReader, Cursor, Read},
    path::Path,
};

use exif::{In, Reader, Tag, Value};
use image::ImageDecoder;
use serde::Serialize;

use crate::folders::{find_sidecar, io_error_message, is_jpeg_path};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMetadata {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_jpeg: bool,
    pub size: u64,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub sidecar_path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub color_space: Option<String>,
    pub bit_depth: Option<u32>,
    pub date_time_original: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub exposure_time: Option<String>,
    pub f_number: Option<String>,
    pub iso: Option<String>,
    pub focal_length: Option<String>,
    pub orientation: Option<String>,
    pub software: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude: Option<f64>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub rating: Option<String>,
    pub label: Option<String>,
    pub keywords: Vec<String>,
    pub xmp_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoPoint {
    pub path: String,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

fn system_time_ms(time: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    time.ok()
        .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
}

fn field_text(exif: &exif::Exif, tag: Tag) -> Option<String> {
    exif.get_field(tag, In::PRIMARY).map(|field| {
        field
            .display_value()
            .with_unit(exif)
            .to_string()
            .trim()
            .trim_matches('"')
            .to_string()
    })
}

fn rational_to_f64(value: &exif::Rational) -> Option<f64> {
    if value.denom == 0 {
        None
    } else {
        Some(value.num as f64 / value.denom as f64)
    }
}

fn gps_coord(exif: &exif::Exif, tag: Tag, reftag: Tag) -> Option<f64> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Rational(values) = &field.value else {
        return None;
    };
    if values.len() < 3 {
        return None;
    }
    let mut coord = rational_to_f64(&values[0])?
        + rational_to_f64(&values[1])? / 60.0
        + rational_to_f64(&values[2])? / 3600.0;
    if let Some(reference) = field_text(exif, reftag) {
        let upper = reference.to_ascii_uppercase();
        if upper.starts_with('S') || upper.starts_with('W') {
            coord = -coord;
        }
    }
    Some(coord)
}

fn gps_altitude(exif: &exif::Exif) -> Option<f64> {
    let field = exif.get_field(Tag::GPSAltitude, In::PRIMARY)?;
    let Value::Rational(values) = &field.value else {
        return None;
    };
    let mut altitude = rational_to_f64(values.first()?)?;
    let below_sea_level = exif
        .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        == Some(1)
        || field_text(exif, Tag::GPSAltitudeRef)
            .map(|text| {
                let lower = text.to_ascii_lowercase();
                lower.contains("below") || lower.trim() == "1"
            })
            .unwrap_or(false);
    if below_sea_level && altitude > 0.0 {
        altitude = -altitude;
    }
    Some(altitude)
}

fn jpeg_sof_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    jpeg_sof_frame(bytes).map(|(_depth, width, height)| (width, height))
}

fn jpeg_sof_bit_depth(bytes: &[u8]) -> Option<u32> {
    jpeg_sof_frame(bytes).map(|(depth, _width, _height)| depth)
}

fn jpeg_sof_frame(bytes: &[u8]) -> Option<(u32, u32, u32)> {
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
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            index += 2;
            continue;
        }
        let length = u16::from_be_bytes([bytes[index + 2], bytes[index + 3]]) as usize;
        if length < 2 || index + 2 + length > bytes.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
        );
        if is_sof && length >= 7 && index + 8 < bytes.len() {
            let depth = bytes[index + 4] as u32;
            let height = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]) as u32;
            let width = u16::from_be_bytes([bytes[index + 7], bytes[index + 8]]) as u32;
            return Some((depth, width, height));
        }
        index += 2 + length;
    }
    None
}

fn decoder_bit_depth(bytes: &[u8]) -> Option<u32> {
    let decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(bytes)).ok()?;
    let color = decoder.original_color_type();
    let channels = u32::from(color.channel_count());
    if channels == 0 {
        return None;
    }
    Some(u32::from(color.bits_per_pixel()) / channels)
}

fn attr_local_name(key: quick_xml::name::QName<'_>) -> String {
    key.local_name().as_ref().to_string()
}

fn read_xmp_attributes(
    event: &quick_xml::events::BytesStart<'_>,
    rating: &mut Option<String>,
    label: &mut Option<String>,
) {
    for attr in event.attributes().flatten() {
        let name = attr_local_name(attr.key);
        let Ok(value) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
            continue;
        };
        let value = value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        match name.as_str() {
            "Rating" if rating.is_none() => *rating = Some(value),
            "Label" if label.is_none() => *label = Some(value),
            _ => {}
        }
    }
}

fn decode_xml_ref(reference: &str) -> String {
    match reference {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "apos" => "'".into(),
        "quot" => "\"".into(),
        other if other.starts_with("#x") || other.starts_with("#X") => {
            u32::from_str_radix(&other[2..], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|value| value.to_string())
                .unwrap_or_default()
        }
        other if other.starts_with('#') => other[1..]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|value| value.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn append_xmp_text(
    value: &str,
    current: &str,
    in_title: bool,
    in_description: bool,
    in_subject_li: bool,
    title: &mut Option<String>,
    description: &mut Option<String>,
    rating: &mut Option<String>,
    label: &mut Option<String>,
    keywords: &mut Vec<String>,
) {
    if value.is_empty() {
        return;
    }
    if in_title {
        title.get_or_insert_with(String::new).push_str(value);
        return;
    }
    if in_description {
        description
            .get_or_insert_with(String::new)
            .push_str(value);
        return;
    }
    if in_subject_li {
        if let Some(last) = keywords.last_mut() {
            last.push_str(value);
        } else {
            keywords.push(value.to_string());
        }
        return;
    }
    match current {
        "Rating" if rating.is_none() => *rating = Some(value.trim().to_string()),
        "Label" if label.is_none() => *label = Some(value.trim().to_string()),
        _ => {}
    }
}

fn parse_xmp(
    xml: &str,
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Vec<String>,
    ),
    String,
> {
    let mut title = None;
    let mut description = None;
    let mut rating = None;
    let mut label = None;
    let mut keywords = Vec::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut current = String::new();
    let mut in_subject = false;
    let mut in_subject_li = false;
    let mut in_title = false;
    let mut in_description = false;
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(event)) => {
                current = event.local_name().as_ref().to_string();
                read_xmp_attributes(&event, &mut rating, &mut label);
                match current.as_str() {
                    "subject" => in_subject = true,
                    "li" if in_subject => {
                        in_subject_li = true;
                        keywords.push(String::new());
                    }
                    "title" => in_title = true,
                    "description" => in_description = true,
                    _ => {}
                }
            }
            Ok(quick_xml::events::Event::Empty(event)) => {
                current = event.local_name().as_ref().to_string();
                read_xmp_attributes(&event, &mut rating, &mut label);
            }
            Ok(quick_xml::events::Event::Text(text)) => {
                let value = text
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .to_string();
                append_xmp_text(
                    &value,
                    &current,
                    in_title,
                    in_description,
                    in_subject_li,
                    &mut title,
                    &mut description,
                    &mut rating,
                    &mut label,
                    &mut keywords,
                );
            }
            Ok(quick_xml::events::Event::GeneralRef(reference)) => {
                let value = decode_xml_ref(reference.as_ref());
                append_xmp_text(
                    &value,
                    &current,
                    in_title,
                    in_description,
                    in_subject_li,
                    &mut title,
                    &mut description,
                    &mut rating,
                    &mut label,
                    &mut keywords,
                );
            }
            Ok(quick_xml::events::Event::End(event)) => {
                let name = event.local_name().as_ref().to_string();
                match name.as_str() {
                    "li" => in_subject_li = false,
                    "subject" => {
                        in_subject = false;
                        in_subject_li = false;
                    }
                    "title" => in_title = false,
                    "description" => in_description = false,
                    _ => {}
                }
                current.clear();
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(err) => return Err(format!("XMP could not be read: {err}")),
            _ => {}
        }
    }
    let keywords = keywords
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    Ok((title, description, rating, label, keywords))
}

fn extract_xmp_packet(bytes: &[u8]) -> Option<String> {
    let start = memchr::memmem::find(bytes, b"<x:xmpmeta")?;
    let close = b"</x:xmpmeta>";
    let end = start + memchr::memmem::find(&bytes[start..], close)? + close.len();
    Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
}

fn read_xmp_for_jpeg(path: &Path) -> (Option<std::path::PathBuf>, Option<String>, Option<String>) {
    if let Some(sidecar) = find_sidecar(path) {
        match fs::read_to_string(&sidecar) {
            Ok(contents) => {
                if !contents.contains('<') {
                    return (
                        Some(sidecar),
                        None,
                        Some("XMP could not be read: sidecar is not valid XML".into()),
                    );
                }
                return (Some(sidecar), Some(contents), None);
            }
            Err(err) => {
                return (
                    Some(sidecar),
                    None,
                    Some(format!("XMP could not be read: {err}")),
                )
            }
        }
    }
    match crate::thumbnails::read_jpeg_header_bytes(path) {
        Ok(bytes) => (None, extract_xmp_packet(&bytes), None),
        Err(_) => (None, None, None),
    }
}

fn read_jpeg_header(path: &Path) -> Result<Vec<u8>, String> {
    crate::thumbnails::read_jpeg_header_bytes(path).map_err(|_| jpeg_open_error(
        std::io::Error::new(std::io::ErrorKind::Other, "JPEG header could not be read"),
        path,
    ))
}

fn apply_jpeg_header(result: &mut FileMetadata, path: &Path, fill_missing: bool) -> Result<Vec<u8>, String> {
    let header = read_jpeg_header(path)?;
    if let Some((width, height)) = jpeg_sof_dimensions(&header) {
        if !fill_missing || result.width.is_none() {
            result.width = Some(width);
        }
        if !fill_missing || result.height.is_none() {
            result.height = Some(height);
        }
    }
    apply_exif(result, &header, fill_missing);
    if result.camera_make.is_none() {
        apply_exif_path(result, path, true);
    }
    if result.bit_depth.is_none() {
        result.bit_depth = jpeg_sof_bit_depth(&header).or_else(|| decoder_bit_depth(&header));
    }
    Ok(header)
}

fn jpeg_open_error(err: std::io::Error, path: &Path) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        "File disappeared during open".to_string()
    } else {
        io_error_message(err, path)
    }
}

fn directory_file_size(path: &Path) -> u64 {
    let Ok(reader) = fs::read_dir(path) else {
        return 0;
    };
    reader
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum()
}

pub fn read_metadata(path: &Path) -> Result<FileMetadata, String> {
    let jpeg_named = is_jpeg_path(path);
    let metadata = fs::metadata(path).map_err(|err| {
        if jpeg_named {
            jpeg_open_error(err, path)
        } else {
            io_error_message(err, path)
        }
    })?;
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let is_dir = metadata.is_dir();
    let is_jpeg = !is_dir && jpeg_named;
    let mut result = FileMetadata {
        name,
        path: crate::folders::ui_path(&crate::folders::simplify_path(path.to_path_buf())),
        is_dir,
        is_jpeg,
        size: if is_dir {
            directory_file_size(path)
        } else {
            metadata.len()
        },
        created_ms: system_time_ms(metadata.created()),
        modified_ms: system_time_ms(metadata.modified()),
        sidecar_path: None,
        width: None,
        height: None,
        color_space: None,
        bit_depth: None,
        date_time_original: None,
        camera_make: None,
        camera_model: None,
        lens_model: None,
        exposure_time: None,
        f_number: None,
        iso: None,
        focal_length: None,
        orientation: None,
        software: None,
        latitude: None,
        longitude: None,
        altitude: None,
        title: None,
        description: None,
        rating: None,
        label: None,
        keywords: Vec::new(),
        xmp_error: None,
    };

    if is_dir {
        return Ok(result);
    }

    if let Some(shot) = crate::photoshot::shot_for_path(path) {
        // The snapshot already matched the canonical parent directory. The caller
        // may use a different spelling of it (macOS /var or Windows short paths).
        let matches = |member: &Path| member.file_name() == path.file_name();
        let shot_member = matches(&shot.path)
            || shot
                .arw
                .as_ref()
                .map(|member| matches(&member.path))
                .unwrap_or(false)
            || shot
                .preview_jpeg
                .as_ref()
                .map(|member| matches(&member.path))
                .unwrap_or(false);
        let stamp = crate::folder_cache::shot_stamp(&shot);
        if shot_member {
            if let Some(cached) = crate::folder_cache::cached_metadata(&shot, &stamp) {
                return Ok(cached);
            }
        }
        let rendering = shot
            .renderings
            .iter()
            .any(|member| matches(&member.path));
        if rendering {
            fill_image_metadata(&mut result, path)?;
            set_position(&mut result, standalone_gps(path));
            return Ok(result);
        }
        if shot_member {
            let mut metadata = shot_metadata(result, &shot);
            set_position(&mut metadata, shot_gps(&shot));
            crate::folder_cache::store_metadata(&shot, stamp, &metadata);
            return Ok(metadata);
        }
    }

    if !is_jpeg {
        return Ok(result);
    }

    fill_image_metadata(&mut result, path)?;
    set_position(&mut result, standalone_gps(path));
    Ok(result)
}

fn fill_if_empty(target: &mut Option<String>, value: Option<String>) {
    if target.as_ref().map(|text| text.is_empty()).unwrap_or(true) {
        *target = value;
    }
}

fn apply_exif(result: &mut FileMetadata, bytes: &[u8], fill_missing: bool) {
    let Ok(exif) = Reader::new().read_from_container(&mut BufReader::new(Cursor::new(bytes))) else {
        return;
    };
    apply_exif_fields(result, &exif, fill_missing);
}

fn apply_exif_path(result: &mut FileMetadata, path: &Path, fill_missing: bool) {
    if crate::folders::is_jpeg_path(path) {
        if let Ok(header) = crate::thumbnails::read_jpeg_header_bytes(path) {
            if let Ok(exif) =
                Reader::new().read_from_container(&mut BufReader::new(Cursor::new(header.as_slice())))
            {
                apply_exif_fields(result, &exif, fill_missing);
                return;
            }
        }
    }
    // Sony ARW uses a TIFF container. The generic reader otherwise buffers the entire RAW.
    // read_raw validates TIFF offsets. Retry against the full file on a truncated IFD.
    if crate::photoshot::is_arw_path(path) {
        if let Some(prefix) = read_prefix(path, GPS_HEADER_LIMIT) {
            if let Ok(exif) = Reader::new().read_raw(prefix) {
                apply_exif_fields(result, &exif, fill_missing);
                return;
            }
        }
    }
    let Ok(file) = fs::File::open(path) else {
        return;
    };
    let Ok(exif) = Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return;
    };
    apply_exif_fields(result, &exif, fill_missing);
}

fn apply_exif_fields(result: &mut FileMetadata, exif: &exif::Exif, fill_missing: bool) {
    let assign = |slot: &mut Option<String>, value: Option<String>| {
        if fill_missing {
            fill_if_empty(slot, value);
        } else if slot.is_none() {
            *slot = value;
        } else {
            *slot = value;
        }
    };
    if !fill_missing || result.date_time_original.is_none() {
        assign(&mut result.date_time_original, field_text(&exif, Tag::DateTimeOriginal));
    }
    if !fill_missing || result.camera_make.is_none() {
        assign(&mut result.camera_make, field_text(&exif, Tag::Make));
    }
    if !fill_missing || result.camera_model.is_none() {
        assign(&mut result.camera_model, field_text(&exif, Tag::Model));
    }
    if !fill_missing || result.lens_model.is_none() {
        assign(&mut result.lens_model, field_text(&exif, Tag::LensModel));
    }
    if !fill_missing || result.exposure_time.is_none() {
        assign(&mut result.exposure_time, field_text(&exif, Tag::ExposureTime));
    }
    if !fill_missing || result.f_number.is_none() {
        assign(&mut result.f_number, field_text(&exif, Tag::FNumber));
    }
    if !fill_missing || result.iso.is_none() {
        assign(
            &mut result.iso,
            field_text(&exif, Tag::PhotographicSensitivity),
        );
    }
    if !fill_missing || result.focal_length.is_none() {
        assign(&mut result.focal_length, field_text(&exif, Tag::FocalLength));
    }
    if !fill_missing || result.orientation.is_none() {
        assign(&mut result.orientation, field_text(&exif, Tag::Orientation));
    }
    if !fill_missing || result.software.is_none() {
        assign(&mut result.software, field_text(&exif, Tag::Software));
    }
    if !fill_missing || result.color_space.is_none() {
        assign(&mut result.color_space, field_text(&exif, Tag::ColorSpace));
    }
    if result.bit_depth.is_none() {
        result.bit_depth = exif
            .get_field(Tag::BitsPerSample, In::PRIMARY)
            .and_then(|field| field.value.get_uint(0));
    }
    if result.latitude.is_none() {
        result.latitude = gps_coord(&exif, Tag::GPSLatitude, Tag::GPSLatitudeRef);
    }
    if result.longitude.is_none() {
        result.longitude = gps_coord(&exif, Tag::GPSLongitude, Tag::GPSLongitudeRef);
    }
    if result.altitude.is_none() {
        result.altitude = gps_altitude(&exif);
    }
    if result.width.is_none() {
        result.width = exif
            .get_field(Tag::PixelXDimension, In::PRIMARY)
            .or_else(|| exif.get_field(Tag::ImageWidth, In::PRIMARY))
            .and_then(|field| field.value.get_uint(0));
    }
    if result.height.is_none() {
        result.height = exif
            .get_field(Tag::PixelYDimension, In::PRIMARY)
            .or_else(|| exif.get_field(Tag::ImageLength, In::PRIMARY))
            .and_then(|field| field.value.get_uint(0));
    }
}

fn apply_xmp(
    result: &mut FileMetadata,
    sidecar: Option<std::path::PathBuf>,
    xml: Option<String>,
    error: Option<String>,
) {
    result.sidecar_path = sidecar.map(|value| {
        crate::folders::simplify_path(value)
            .to_string_lossy()
            .into_owned()
    });
    result.xmp_error = error;
    if let Some(xml) = xml {
        match parse_xmp(&xml) {
            Ok((title, description, rating, label, keywords)) => {
                result.title = title.map(|value| value.trim().to_string());
                result.description = description.map(|value| value.trim().to_string());
                result.rating = rating;
                result.label = label;
                result.keywords = keywords
                    .into_iter()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .collect();
            }
            Err(err) => result.xmp_error = Some(err),
        }
        apply_xmp_capture_fields(result, &xml);
    }
}

fn apply_xmp_capture_fields(result: &mut FileMetadata, xml: &str) {
    if result.lens_model.is_none() {
        result.lens_model = xml_attr_or_text(xml, "Lens");
    }
    if result.latitude.is_none() {
        result.latitude = xmp_gps_coord(xml, "GPSLatitude", "GPSLatitudeRef");
    }
    if result.longitude.is_none() {
        result.longitude = xmp_gps_coord(xml, "GPSLongitude", "GPSLongitudeRef");
    }
    if result.altitude.is_none() {
        result.altitude = xml_attr_or_text(xml, "GPSAltitude").and_then(|value| value.parse().ok());
    }
}

fn xml_attr_or_text(xml: &str, name: &str) -> Option<String> {
    let attr = format!("{name}=\"");
    if let Some(start) = xml.find(&attr) {
        let rest = &xml[start + attr.len()..];
        if let Some(end) = rest.find('"') {
            let value = rest[..end].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    let open = format!(":{name}>");
    if let Some(start) = xml.find(&open) {
        let rest = &xml[start + open.len()..];
        if let Some(end) = rest.find('<') {
            let value = rest[..end].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn xmp_gps_coord(xml: &str, tag: &str, reftag: &str) -> Option<f64> {
    let raw = xml_attr_or_text(xml, tag)?;
    let mut coord = parse_xmp_coord(&raw)?;
    if let Some(reference) = xml_attr_or_text(xml, reftag).or_else(|| {
        raw.chars()
            .last()
            .map(|value| value.to_string())
    }) {
        let upper = reference.to_ascii_uppercase();
        if upper.starts_with('S') || upper.starts_with('W') {
            coord = -coord.abs();
        }
    }
    Some(coord)
}

fn parse_xmp_coord(raw: &str) -> Option<f64> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|value: char| value.is_ascii_alphabetic())
        .trim();
    if let Ok(value) = cleaned.parse::<f64>() {
        return Some(value);
    }
    let parts: Vec<&str> = cleaned
        .split(|value| value == ',' || value == ' ')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let degrees = parts[0].parse::<f64>().ok()?;
    let minutes = parts[1].parse::<f64>().ok()?;
    let seconds = parts.get(2).and_then(|part| part.parse::<f64>().ok()).unwrap_or(0.0);
    Some(degrees + minutes / 60.0 + seconds / 3600.0)
}

fn fill_image_metadata(result: &mut FileMetadata, path: &Path) -> Result<(), String> {
    let (sidecar, xml, error) = read_xmp_for_jpeg(path);
    apply_xmp(result, sidecar, xml, error);
    apply_jpeg_header(result, path, false)?;
    Ok(())
}

fn read_sidecar_file(path: &Path) -> (Option<std::path::PathBuf>, Option<String>, Option<String>) {
    match fs::read_to_string(path) {
        Ok(contents) => {
            if !contents.contains('<') {
                return (
                    Some(path.to_path_buf()),
                    None,
                    Some("XMP could not be read: sidecar is not valid XML".into()),
                );
            }
            (Some(path.to_path_buf()), Some(contents), None)
        }
        Err(err) => (
            Some(path.to_path_buf()),
            None,
            Some(format!("XMP could not be read: {err}")),
        ),
    }
}

fn shot_metadata(mut result: FileMetadata, shot: &crate::photoshot::Photoshot) -> FileMetadata {
    result.is_jpeg = true;
    result.name = shot.name.clone();
    result.path = crate::folders::ui_path(&shot.path);
    let mut size = 0u64;
    if let Some(arw) = shot.arw.as_ref() {
        size += fs::metadata(&arw.path).map(|meta| meta.len()).unwrap_or(0);
    }
    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        size += fs::metadata(&jpeg.path).map(|meta| meta.len()).unwrap_or(0);
    }
    for sidecar in &shot.sidecars {
        size += fs::metadata(&sidecar.path).map(|meta| meta.len()).unwrap_or(0);
    }
    if size > 0 {
        result.size = size;
    }

    if let Some(sidecar) = shot.sidecars.first() {
        let (path, xml, error) = read_sidecar_file(&sidecar.path);
        apply_xmp(&mut result, path, xml, error);
    } else if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        let (sidecar, xml, error) = read_xmp_for_jpeg(&jpeg.path);
        apply_xmp(&mut result, sidecar, xml, error);
    } else if let Some(arw) = shot.arw.as_ref() {
        if let Ok(mut file) = fs::File::open(&arw.path) {
            let mut bytes = Vec::new();
            let _ = file.by_ref().take(1024 * 1024).read_to_end(&mut bytes);
            apply_xmp(&mut result, None, extract_xmp_packet(&bytes), None);
        }
    }

    if let Some(jpeg) = shot.preview_jpeg.as_ref() {
        let _ = apply_jpeg_header(&mut result, &jpeg.path, false);
    }
    if let Some(arw) = shot.arw.as_ref() {
        if shot.preview_jpeg.is_none() || raw_fields_missing(&result) {
            apply_exif_path(&mut result, &arw.path, shot.preview_jpeg.is_some());
        }
    }
    if result.width.is_none() || result.height.is_none() {
        if let Ok(viewable) = crate::photoshot::resolve_viewable_path(&shot.path) {
            if let Ok(header) = crate::thumbnails::read_jpeg_header_bytes(&viewable) {
                if let Some((width, height)) = jpeg_sof_dimensions(&header) {
                    result.width = result.width.or(Some(width));
                    result.height = result.height.or(Some(height));
                }
            }
        }
    }
    result
}

fn raw_fields_missing(result: &FileMetadata) -> bool {
    result.camera_make.is_none()
        || result.camera_model.is_none()
        || result.date_time_original.is_none()
        || result.lens_model.is_none()
        || result.exposure_time.is_none()
        || result.f_number.is_none()
        || result.iso.is_none()
        || result.focal_length.is_none()
        || result.orientation.is_none()
        || result.latitude.is_none()
        || result.longitude.is_none()
        || result.width.is_none()
        || result.height.is_none()
}

fn image_gps(path: &Path) -> Option<(f64, f64)> {
    let stamp = crate::folder_cache::path_stamp(path);
    if let Some(cached) = crate::folder_cache::cached_gps(path, &stamp) {
        return cached;
    }
    let coords = read_image_gps(path);
    crate::folder_cache::store_gps(path, &stamp, coords);
    coords
}

const GPS_HEADER_LIMIT: usize = 1024 * 1024;

fn gps_from_exif(exif: &exif::Exif) -> Option<(f64, f64)> {
    let latitude = gps_coord(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef)?;
    let longitude = gps_coord(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef)?;
    Some((latitude, longitude))
}

fn read_prefix(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut file = fs::File::open(path).ok()?;
    let mut bytes = vec![0; limit];
    let read = file.read(&mut bytes).ok()?;
    bytes.truncate(read);
    Some(bytes)
}

fn embedded_position(bytes: &[u8]) -> Option<(f64, f64)> {
    let xml = extract_xmp_packet(bytes)?;
    Some((
        xmp_gps_coord(&xml, "GPSLatitude", "GPSLatitudeRef")?,
        xmp_gps_coord(&xml, "GPSLongitude", "GPSLongitudeRef")?,
    ))
}

fn read_image_gps(path: &Path) -> Option<(f64, f64)> {
    if crate::folders::is_jpeg_path(path) {
        if let Ok(header) = crate::thumbnails::read_jpeg_header_bytes(path) {
            if let Some(coords) = embedded_position(&header) {
                return Some(coords);
            }
            if let Ok(exif) =
                Reader::new().read_from_container(&mut BufReader::new(Cursor::new(header)))
            {
                return gps_from_exif(&exif);
            }
        }
    }
    if let Some(prefix) = read_prefix(path, GPS_HEADER_LIMIT) {
        if let Some(coords) = embedded_position(&prefix) {
            return Some(coords);
        }
        let at_limit = prefix.len() == GPS_HEADER_LIMIT;
        let result = if crate::photoshot::is_arw_path(path) {
            Reader::new().read_raw(prefix)
        } else {
            Reader::new().read_from_container(&mut BufReader::new(Cursor::new(prefix)))
        };
        match result {
            Ok(exif) => return gps_from_exif(&exif),
            Err(_) if at_limit => {}
            Err(_) => return None,
        }
    }
    let file = fs::File::open(path).ok()?;
    let exif = Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok()?;
    gps_from_exif(&exif)
}

pub(crate) fn read_sidecar_gps(path: &Path) -> Option<(f64, f64)> {
    let xml = fs::read_to_string(path).ok()?;
    let latitude = xmp_gps_coord(&xml, "GPSLatitude", "GPSLatitudeRef")?;
    let longitude = xmp_gps_coord(&xml, "GPSLongitude", "GPSLongitudeRef")?;
    Some((latitude, longitude))
}

fn shot_sidecar_gps(shot: &crate::photoshot::Photoshot) -> Option<(f64, f64)> {
    for sidecar in &shot.sidecars {
        if let Some(coords) = read_sidecar_gps(&sidecar.path) {
            return Some(coords);
        }
    }
    None
}

fn set_position(metadata: &mut FileMetadata, coords: Option<(f64, f64)>) {
    metadata.latitude = coords.map(|pair| pair.0);
    metadata.longitude = coords.map(|pair| pair.1);
}

// Choose a complete pair. An explicit sidecar edit wins over embedded camera data.
fn shot_gps(shot: &crate::photoshot::Photoshot) -> Option<(f64, f64)> {
    shot_sidecar_gps(shot)
        .or_else(|| {
            shot.preview_jpeg
                .as_ref()
                .and_then(|jpeg| image_gps(&jpeg.path))
        })
        .or_else(|| shot.arw.as_ref().and_then(|raw| image_gps(&raw.path)))
}

fn standalone_gps(path: &Path) -> Option<(f64, f64)> {
    crate::folders::find_sidecar(path)
        .and_then(|sidecar| read_sidecar_gps(&sidecar))
        .or_else(|| image_gps(path))
}

pub fn folder_geo_points(folder: &Path, show_hidden: bool) -> Result<Vec<GeoPoint>, String> {
    let directory = crate::folder_cache::snapshot(folder, show_hidden)?;
    let canonical = &directory.canonical;
    let stamp = crate::folder_cache::folder_stamp(&directory);
    if let Some(points) = crate::folder_cache::cached_geo_points(canonical, show_hidden, &stamp) {
        return Ok(points);
    }
    let items = &directory.cards;
    let mut points = Vec::new();
    for entry in items {
        let shot_path = crate::folders::decode_ui_path(&entry.path);
        let coords = if entry.is_rendering {
            standalone_gps(&shot_path)
        } else {
            directory.shot_for_member(&shot_path).and_then(shot_gps)
        };
        let Some((latitude, longitude)) = coords else {
            continue;
        };
        points.push(GeoPoint {
            path: entry.path.clone(),
            name: entry.name.clone(),
            latitude,
            longitude,
        });
    }
    crate::folder_cache::store_geo_points(canonical, show_hidden, stamp, &points);
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amba-metadata-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_plain_jpeg(path: &Path) {
        let image = image::RgbImage::from_pixel(12, 8, image::Rgb([32, 64, 96]));
        image.save(path).unwrap();
    }

    fn push_u16(buf: &mut Vec<u8>, value: u16) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(buf: &mut Vec<u8>, value: u32) {
        buf.extend_from_slice(&value.to_le_bytes());
    }

    fn ifd_entry(buf: &mut Vec<u8>, tag: u16, typ: u16, count: u32, value: u32) {
        push_u16(buf, tag);
        push_u16(buf, typ);
        push_u32(buf, count);
        push_u32(buf, value);
    }

    fn gps_exif_tiff(altitude_m: u32, below_sea_level: bool) -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        push_u16(&mut tiff, 42);
        push_u32(&mut tiff, 8);

        // IFD0: GPSInfo pointer
        push_u16(&mut tiff, 1);
        ifd_entry(&mut tiff, 0x8825, 4, 1, 26);
        push_u32(&mut tiff, 0);

        let gps_ifd_offset = tiff.len() as u32;
        assert_eq!(gps_ifd_offset, 26);
        let gps_entry_count = 6u16;
        let gps_ifd_size = 2 + u32::from(gps_entry_count) * 12 + 4;
        let lat_offset = gps_ifd_offset + gps_ifd_size;
        let lon_offset = lat_offset + 24;
        let alt_offset = lon_offset + 24;

        push_u16(&mut tiff, gps_entry_count);
        ifd_entry(&mut tiff, 1, 2, 2, u32::from_le_bytes(*b"N\0\0\0"));
        ifd_entry(&mut tiff, 2, 5, 3, lat_offset);
        ifd_entry(&mut tiff, 3, 2, 2, u32::from_le_bytes(*b"E\0\0\0"));
        ifd_entry(&mut tiff, 4, 5, 3, lon_offset);
        ifd_entry(
            &mut tiff,
            5,
            1,
            1,
            if below_sea_level { 1 } else { 0 },
        );
        ifd_entry(&mut tiff, 6, 5, 1, alt_offset);
        push_u32(&mut tiff, 0);

        for value in [12u32, 34, 56] {
            push_u32(&mut tiff, value);
            push_u32(&mut tiff, 1);
        }
        for value in [65u32, 0, 0] {
            push_u32(&mut tiff, value);
            push_u32(&mut tiff, 1);
        }
        push_u32(&mut tiff, altitude_m);
        push_u32(&mut tiff, 1);
        tiff
    }

    fn jpeg_with_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
        let mut app1 = Vec::from(*b"Exif\0\0");
        app1.extend_from_slice(tiff);
        let length = (app1.len() + 2) as u16;
        let mut out = Vec::new();
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    fn write_gps_jpeg(path: &Path, altitude_m: u32, below_sea_level: bool) {
        write_plain_jpeg(path);
        let jpeg = fs::read(path).unwrap();
        let with_exif = jpeg_with_exif(&jpeg, &gps_exif_tiff(altitude_m, below_sea_level));
        fs::write(path, with_exif).unwrap();
    }

    #[test]
    fn directory_metadata_reports_current_folder_file_size() {
        let dir = temp_dir("folder-size");
        fs::write(dir.join("one.jpg"), vec![1, 2, 3, 4]).unwrap();
        fs::write(dir.join("two.txt"), vec![5, 6]).unwrap();
        fs::create_dir(dir.join("nested")).unwrap();
        fs::write(dir.join("nested").join("skip.bin"), vec![7, 8, 9]).unwrap();
        let metadata = read_metadata(&dir).unwrap();
        assert!(metadata.is_dir);
        assert_eq!(metadata.size, 6);
    }

    #[test]
    fn sidecar_unreadable_still_returns_filesystem_and_sets_xmp_error() {
        let dir = temp_dir("sidecar-unreadable");
        let jpeg = dir.join("photo.jpg");
        write_plain_jpeg(&jpeg);
        fs::create_dir(dir.join("photo.jpg.xmp")).unwrap();
        let metadata = read_metadata(&jpeg).unwrap();
        assert_eq!(metadata.name, "photo.jpg");
        assert!(metadata.size > 0);
        assert_eq!(metadata.width, Some(12));
        assert_eq!(metadata.height, Some(8));
        assert!(metadata.xmp_error.is_some());
        assert!(metadata
            .xmp_error
            .as_deref()
            .unwrap()
            .contains("XMP could not be read"));
        assert!(metadata.title.is_none());
        assert!(metadata.sidecar_path.is_some());
    }

    #[test]
    fn sidecar_position_wins_in_both_inspector_and_map() {
        let dir = temp_dir("gps-conflict");
        let file = dir.join("a.jpg");
        write_gps_jpeg(&file, 10, false);
        crate::gps_write::write_sidecar_gps(&dir.join("a.xmp"), 30.0, 40.0).unwrap();
        let data = read_metadata(&file).unwrap();
        let points = folder_geo_points(&dir, false).unwrap();
        assert_eq!(data.latitude.zip(data.longitude), Some((30.0, 40.0)));
        assert_eq!((points[0].latitude, points[0].longitude), (30.0, 40.0));
    }

    #[test]
    fn gps_altitude_below_sea_level_is_negative() {
        let dir = temp_dir("gps-below");
        let jpeg = dir.join("below.jpg");
        write_gps_jpeg(&jpeg, 12, true);
        let metadata = read_metadata(&jpeg).unwrap();
        assert!(metadata.latitude.unwrap() > 12.0);
        assert!(metadata.longitude.unwrap() > 64.0);
        assert_eq!(metadata.altitude, Some(-12.0));
    }

    #[test]
    fn gps_altitude_above_sea_level_stays_positive() {
        let dir = temp_dir("gps-above");
        let jpeg = dir.join("above.jpg");
        write_gps_jpeg(&jpeg, 40, false);
        let metadata = read_metadata(&jpeg).unwrap();
        assert_eq!(metadata.altitude, Some(40.0));
    }

    #[test]
    fn folder_geo_points_skips_unreadable_jpeg() {
        let dir = temp_dir("geo-skip");
        let good = dir.join("good.jpg");
        write_gps_jpeg(&good, 10, false);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("missing-target.jpg"), dir.join("gone.jpg")).unwrap();
        }
        #[cfg(not(unix))]
        {
            fs::write(dir.join("gone.jpg"), b"temp").unwrap();
            fs::remove_file(dir.join("gone.jpg")).unwrap();
        }
        let points = folder_geo_points(&dir, false).unwrap();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].name, "good.jpg");
    }

    #[test]
    fn missing_jpeg_reports_disappeared_during_open() {
        let dir = temp_dir("jpeg-gone");
        let jpeg = dir.join("gone.jpg");
        let err = read_metadata(&jpeg).unwrap_err();
        assert_eq!(err, "File disappeared during open");
    }

    #[test]
    fn jpeg_bit_depth_is_filled_from_decoder() {
        let dir = temp_dir("bit-depth");
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg);
        let metadata = read_metadata(&jpeg).unwrap();
        assert_eq!(metadata.bit_depth, Some(8));
    }

    #[test]
    fn xmp_reads_alt_text_and_attribute_rating_label() {
        let xml = r#"
            <x:xmpmeta>
              <rdf:RDF>
                <rdf:Description xmp:Rating="4" xmp:Label="Red">
                  <dc:title>
                    <rdf:Alt>
                      <rdf:li xml:lang="x-default">Harbor</rdf:li>
                    </rdf:Alt>
                  </dc:title>
                  <dc:description>
                    <rdf:Alt>
                      <rdf:li xml:lang="x-default">Evening light</rdf:li>
                    </rdf:Alt>
                  </dc:description>
                  <dc:subject>
                    <rdf:Bag>
                      <rdf:li>sea</rdf:li>
                    </rdf:Bag>
                  </dc:subject>
                </rdf:Description>
              </rdf:RDF>
            </x:xmpmeta>
        "#;
        let (title, description, rating, label, keywords) = parse_xmp(xml).unwrap();
        assert_eq!(title.as_deref().map(str::trim), Some("Harbor"));
        assert_eq!(description.as_deref().map(str::trim), Some("Evening light"));
        assert_eq!(rating.as_deref(), Some("4"));
        assert_eq!(label.as_deref(), Some("Red"));
        assert_eq!(
            keywords.iter().map(|value| value.trim().to_string()).collect::<Vec<_>>(),
            vec!["sea".to_string()]
        );
    }

    #[test]
    fn xmp_decodes_entities_in_title_and_keywords() {
        let xml = r#"
            <x:xmpmeta>
              <rdf:RDF>
                <rdf:Description>
                  <dc:title>
                    <rdf:Alt>
                      <rdf:li xml:lang="x-default">Tom &amp; Jerry</rdf:li>
                    </rdf:Alt>
                  </dc:title>
                  <dc:subject>
                    <rdf:Bag>
                      <rdf:li>Caf&#233;</rdf:li>
                    </rdf:Bag>
                  </dc:subject>
                </rdf:Description>
              </rdf:RDF>
            </x:xmpmeta>
        "#;
        let (title, _, _, _, keywords) = parse_xmp(xml).unwrap();
        assert_eq!(title.as_deref().map(str::trim), Some("Tom & Jerry"));
        assert_eq!(
            keywords.iter().map(|value| value.trim().to_string()).collect::<Vec<_>>(),
            vec!["Café".to_string()]
        );
    }

    #[test]
    fn xmp_keeps_adjacent_keywords_separate() {
        let xml = r#"
            <x:xmpmeta>
              <rdf:RDF>
                <rdf:Description>
                  <dc:subject>
                    <rdf:Bag>
                      <rdf:li>harbor</rdf:li>
                      <rdf:li>crane</rdf:li>
                      <rdf:li>golden light</rdf:li>
                    </rdf:Bag>
                  </dc:subject>
                </rdf:Description>
              </rdf:RDF>
            </x:xmpmeta>
        "#;
        let (_, _, _, _, keywords) = parse_xmp(xml).unwrap();
        assert_eq!(
            keywords,
            vec![
                "harbor".to_string(),
                "crane".to_string(),
                "golden light".to_string()
            ]
        );
    }

    #[test]
    fn arw_gps_is_read_from_the_file_header() {
        let sample = Path::new("/home/musuk/Pictures/10460923/DSC00046.ARW");
        if !sample.is_file() {
            return;
        }
        let dir = temp_dir("arw-gps-header");
        let dest = dir.join("GPS.ARW");
        fs::copy(sample, &dest).unwrap();
        let points = folder_geo_points(&dir, false).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].latitude - 59.242512).abs() < 0.0002);
        assert!((points[0].longitude - 27.553412).abs() < 0.0002);
    }

    #[test]
    fn arw_metadata_falls_back_when_ifd_is_beyond_prefix() {
        let dir = temp_dir("late-ifd");
        let file = dir.join("late.arw");
        let mut bytes = b"II*\0".to_vec();
        let offset = GPS_HEADER_LIMIT as u32 + 64;
        bytes.extend(offset.to_le_bytes());
        bytes.resize(offset as usize, 0);
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(0x10fu16.to_le_bytes()); // Make
        bytes.extend(2u16.to_le_bytes()); // ASCII
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"ABC\0");
        bytes.extend(0u32.to_le_bytes());
        fs::write(&file, bytes).unwrap();
        assert_eq!(
            read_metadata(&file).unwrap().camera_make.as_deref(),
            Some("ABC")
        );
    }

    #[test]
    fn arw_only_metadata_reads_camera_fields() {
        let dir = temp_dir("arw-only-meta");
        let sample = Path::new("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW");
        if !sample.is_file() {
            return;
        }
        let dest = dir.join("ONLY.ARW");
        fs::copy(sample, &dest).unwrap();
        let metadata = read_metadata(&dest).unwrap();
        assert!(metadata.is_jpeg);
        assert_eq!(metadata.camera_make.as_deref(), Some("SONY"));
        assert!(metadata.camera_model.is_some());
        assert!(metadata.width.unwrap_or(0) > 0);
    }

    #[test]
    fn lennusadam_shot_reads_sidecar_keywords() {
        let path = Path::new("/home/musuk/Pictures/2026-12-13-lennusadam/DSC01260.ARW");
        if !path.is_file() {
            return;
        }
        let metadata = read_metadata(path).unwrap();
        assert!(metadata.is_jpeg);
        assert_eq!(metadata.camera_make.as_deref(), Some("SONY"));
        assert!(metadata.sidecar_path.as_deref().unwrap_or("").ends_with("DSC01260.xmp"));
        assert!(!metadata.keywords.is_empty());
        let cached = read_metadata(path).unwrap();
        assert_eq!(cached.keywords, metadata.keywords);
        assert_eq!(cached.camera_make, metadata.camera_make);
    }
}
