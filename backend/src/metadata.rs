use std::{
    io::{BufReader, Cursor},
    path::Path,
};

use crate::geo_cache::Coordinates;
use crate::metadata_codec::*;
use exif::{In, Reader, Tag, Value};
use serde::Serialize;

use crate::folders::{io_error_message, is_jpeg_path};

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


fn read_jpeg_header(path: &Path) -> Result<Vec<u8>, String> {
    crate::thumbnails::jpeg_metadata_header(path).map_err(|_| jpeg_open_error(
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
    // The full listing includes hidden files even when the grid hides them.
    let Ok(directory) = crate::folder_cache::snapshot(path, true) else {
        return 0;
    };
    directory
        .entries
        .iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.size)
        .sum()
}

pub fn read_metadata(path: &Path) -> Result<FileMetadata, String> {
    let jpeg_named = is_jpeg_path(path);
    let item = crate::folders::entry_from_path(path).map_err(|err| {
        if jpeg_named && err == "Path not found" {
            "File disappeared during open".into()
        } else {
            err
        }
    })?;
    let name = item.name;
    let is_dir = item.is_dir;
    let is_jpeg = !is_dir && jpeg_named;
    let mut result = FileMetadata {
        name,
        path: crate::folders::ui_path(&crate::folders::simplify_path(path.to_path_buf())),
        is_dir,
        is_jpeg,
        size: if is_dir {
            directory_file_size(path)
        } else {
            item.size
        },
        created_ms: item.created_ms,
        modified_ms: item.modified_ms,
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

    let directory = path.parent().and_then(|dir| crate::folder_cache::snapshot(dir, true).ok());
    let shot = directory.as_ref().and_then(|dir| {
        dir.shot_for_member(&dir.canonical.join(path.file_name()?))
    });
    let sidecars = directory.as_ref().filter(|_| is_jpeg).map_or([None; 2], |dir| {
        dir.names.jpeg_metadata_sidecars(path, shot)
            .map(|index| index.map(|i| dir.entries[i].native.as_path()))
    });

    if let (Some(dir), Some(primary)) = (
        directory.as_deref(),
        shot.filter(|s| s.path.file_name() == path.file_name()),
    ) {
        let mut stamp = crate::folder_cache::shot_stamp(primary);
        if let Some(root) = sidecars[1] {
            stamp.push_str(&crate::folder_cache::path_stamp(root));
        }
        if primary.arw.is_some() {
            for jpeg in &primary.jpegs {
                if let Some(xmp) = companion_xmp(dir, primary, &jpeg.path) {
                    stamp.push_str(&crate::folder_cache::path_stamp(xmp));
                }
            }
        }
        if let Some(cached) = crate::folder_cache::cached_metadata(primary, &stamp) {
            return Ok(cached);
        }
        let size: u64 = primary.members()
            .filter_map(|m| crate::folders::entry_from_path(&m.path).ok())
            .map(|entry| entry.size)
            .sum();
        if size > 0 {
            result.size = size;
        }
        if is_jpeg {
            fill_image_metadata(&mut result, path, sidecars)?;
        } else {
            result = shot_metadata(result, primary);
            set_position(&mut result, shot_gps(dir, primary, crate::geo_cache::inspect));
        }
        crate::folder_cache::store_metadata(primary, stamp, &result);
    } else if is_jpeg {
        fill_image_metadata(&mut result, path, sidecars)?;
    }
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
    let Some(exif) = read_full_exif(path) else {
        return;
    };
    apply_exif_fields(result, &exif, fill_missing);
}

fn apply_exif_fields(result: &mut FileMetadata, exif: &exif::Exif, fill_missing: bool) {
    if result.description.is_none()
        && let Some(field) = exif.get_field(Tag::ImageDescription, In::PRIMARY)
        && let Value::Ascii(values) = &field.value
        && let Some(value) = values.first()
    {
        result.description = std::str::from_utf8(value).ok().map(str::trim)
            .filter(|text| !text.is_empty()).map(str::to_owned);
    }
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
    if result.latitude.is_none() || result.longitude.is_none() {
        set_position(result, gps_from_exif(exif));
    }
    // Windows stores a JPEG star rating in TIFF tag 0x4746. Never use a
    // companion's rating for the RAW shot when reading its preview EXIF.
    if result.rating.is_none() && !fill_missing && is_jpeg_path(Path::new(&result.name)) {
        result.rating = exif
            .get_field(Tag(exif::Context::Tiff, 0x4746), In::PRIMARY)
            .and_then(|field| field.value.get_uint(0))
            .filter(|rating| *rating <= 5)
            .map(|rating| rating.to_string());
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

fn apply_xmp(result: &mut FileMetadata, xmp: XmpSummary, inherited: bool) {
    fill_if_empty(&mut result.camera_make, xmp.field(&["Make"]).map(str::to_owned));
    fill_if_empty(&mut result.camera_model, xmp.field(&["Model"]).map(str::to_owned));
    fill_if_empty(&mut result.lens_model, xmp.field(&["LensModel", "Lens"]).map(str::to_owned));
    fill_if_empty(&mut result.date_time_original,
        xmp.field(&["DateTimeOriginal", "CreateDate"]).map(|date| date.replacen('T', " ", 1)));
    fill_if_empty(&mut result.iso,
        xmp.field(&["PhotographicSensitivity", "ISOSpeedRatings", "ISO"]).map(str::to_owned));
    let number = |name| xmp.field(&[name]).and_then(xmp_number).filter(|v| *v > 0.);
    fill_if_empty(&mut result.f_number, number("FNumber").map(|v| format!("f/{v}")));
    fill_if_empty(&mut result.focal_length, number("FocalLength").map(|v| format!("{v} mm")));
    fill_if_empty(&mut result.exposure_time, number("ExposureTime").map(|v| {
        let reciprocal = v.recip();
        if v < 1. && (reciprocal - reciprocal.round()).abs() < 1e-8 {
            format!("1/{} s", reciprocal.round())
        } else {
            format!("{v} s")
        }
    }));
    if result.latitude.is_none() || result.longitude.is_none() {
        set_position(result, xmp.position());
    }
    if result.altitude.is_none() {
        result.altitude = xmp.field(&["GPSAltitude"]).and_then(xmp_number).map(|alt| {
            if xmp.field(&["GPSAltitudeRef"]) == Some("1") { -alt.abs() } else { alt }
        });
    }
    fill_if_empty(&mut result.rating, xmp.rating);
    if !inherited {
        result.title = xmp.title.or(result.title.take());
        result.description = xmp.description.or(result.description.take());
        result.label = xmp.label.or(result.label.take());
        // A nonempty sidecar list replaces the embedded list as a whole.
        if !xmp.keywords.is_empty() {
            result.keywords = xmp.keywords;
        }
    }
}

fn apply_sidecar(result: &mut FileMetadata, path: &Path, inherited: bool) {
    if !inherited {
        result.sidecar_path = Some(crate::folders::simplify_path(path.to_owned()).to_string_lossy().into_owned());
    }
    match crate::photo_io::text(path)
        .map_err(|err| format!("XMP could not be read: {err}"))
        .and_then(|xml| parse_xmp(&xml))
    {
        Ok(xmp) => apply_xmp(result, xmp, inherited),
        Err(error) => result.xmp_error = Some(error),
    }
}

fn apply_embedded_xmp(result: &mut FileMetadata, bytes: &[u8]) {
    if let Some(xml) = extract_xmp_packet(bytes) {
        match parse_xmp(&xml) {
            Ok(xmp) => apply_xmp(result, xmp, false),
            Err(error) => result.xmp_error = Some(error),
        }
    }
}

fn fill_image_metadata(result: &mut FileMetadata, path: &Path, [direct, root]: [Option<&Path>; 2]) -> Result<(), String> {
    let header = apply_jpeg_header(result, path, false)?;
    apply_embedded_xmp(result, &header);
    if let Some(sidecar) = direct {
        apply_sidecar(result, sidecar, false);
    }
    if let Some(sidecar) = root {
        apply_sidecar(result, sidecar, true);
    }
    Ok(())
}

fn shot_metadata(mut result: FileMetadata, shot: &crate::photoshot::Photoshot) -> FileMetadata {
    result.is_jpeg = true;
    result.name = shot.name.clone();
    result.path = crate::folders::ui_path(&shot.path);

    if let Some(jpeg) = shot.jpegs.first() {
        let _ = apply_jpeg_header(&mut result, &jpeg.path, false);
    }
    if let Some(arw) = shot.arw.as_ref() {
        if shot.jpegs.is_empty() || raw_fields_missing(&result) {
            apply_exif_path(&mut result, &arw.path, !shot.jpegs.is_empty());
        }
    }
    if let Some(sidecar) = shot.sidecars.first() {
        apply_sidecar(&mut result, &sidecar.path, false);
    } else if let Some(arw) = shot.arw.as_ref() {
        if let Some(bytes) = read_prefix(&arw.path, 1024 * 1024) {
            apply_embedded_xmp(&mut result, &bytes);
        }
    }
    if result.width.is_none() || result.height.is_none() {
        if let Ok(viewable) = crate::photoshot::resolve_viewable_path(&shot.path) {
            if let Ok(header) = crate::thumbnails::jpeg_metadata_header(&viewable) {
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

const GPS_HEADER_LIMIT: usize = 1024 * 1024;

pub(crate) fn gps_from_exif(exif: &exif::Exif) -> Option<(f64, f64)> {
    let latitude = gps_coord(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef)?;
    let longitude = gps_coord(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef)?;
    (latitude.abs() <= 90. && longitude.abs() <= 180.).then_some((latitude, longitude))
}

fn read_prefix(path: &Path, limit: usize) -> Option<Vec<u8>> {
    crate::photo_io::prefix(path, limit).ok()
}

fn read_full_exif(path: &Path) -> Option<exif::Exif> {
    parse_full_exif(path, crate::photo_io::bytes(path).ok()?)
}

fn parse_full_exif(path: &Path, bytes: Vec<u8>) -> Option<exif::Exif> {
    if crate::photoshot::is_arw_path(path) {
        Reader::new().read_raw(bytes).ok()
    } else {
        Reader::new()
            .read_from_container(&mut Cursor::new(bytes))
            .ok()
    }
}

fn xmp_position(xml: &str) -> Option<Coordinates> {
    if !xml.contains("GPSLatitude") {
        return None;
    }
    parse_xmp(xml).ok()?.position()
}

fn embedded_position(bytes: &[u8]) -> Option<Coordinates> {
    xmp_position(&extract_xmp_packet(bytes)?)
}

#[cfg(test)]
thread_local! { static GPS_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

pub(crate) fn read_file_gps(path: &Path) -> std::io::Result<Option<Coordinates>> {
    #[cfg(test)]
    GPS_READS.with(|count| count.set(count.get() + 1));
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xmp"))
    {
        return Ok(xmp_position(&crate::photo_io::text(path)?));
    }
    if crate::folders::is_jpeg_path(path) {
        let header =
            crate::thumbnails::jpeg_metadata_header(path).map_err(std::io::Error::other)?;
        let coords = Reader::new()
            .read_from_container(&mut Cursor::new(&header))
            .ok()
            .and_then(|exif| gps_from_exif(&exif));
        return Ok(coords.or_else(|| embedded_position(&header)));
    }
    let prefix = crate::photo_io::prefix(path, GPS_HEADER_LIMIT)?;
    if let Some(coords) = embedded_position(&prefix) {
        return Ok(Some(coords));
    }
    let at_limit = prefix.len() == GPS_HEADER_LIMIT;
    let exif = match parse_full_exif(path, prefix) {
        None if at_limit => parse_full_exif(path, crate::photo_io::bytes(path)?),
        other => other,
    };
    Ok(exif.as_ref().and_then(gps_from_exif))
}

#[cfg(test)]
pub(crate) fn read_sidecar_gps(path: &Path) -> Option<Coordinates> {
    read_file_gps(path).ok().flatten()
}

fn set_position(metadata: &mut FileMetadata, coords: Option<(f64, f64)>) {
    metadata.latitude = coords.map(|pair| pair.0);
    metadata.longitude = coords.map(|pair| pair.1);
}

// Priority follows the selected physical scope. Keep I/O lazy on remote folders.
fn preferred_position(
    raw: bool,
    sidecar: impl FnOnce() -> Option<Coordinates>,
    jpeg: impl FnOnce() -> Option<Coordinates>,
    original: impl FnOnce() -> Option<Coordinates>,
) -> Option<Coordinates> {
    if raw {
        sidecar().or_else(jpeg).or_else(original)
    } else {
        jpeg().or_else(sidecar)
    }
}

fn companion_xmp<'a>(
    dir: &'a crate::folder_cache::Directory,
    shot: &crate::photoshot::Photoshot,
    path: &Path,
) -> Option<&'a Path> {
    let i = dir.names.jpeg_metadata_sidecars(path, Some(shot))[0]?;
    let entry = &dir.entries[i];
    (!entry.is_dir).then_some(entry.native.as_path())
}

fn shot_gps(
    dir: &crate::folder_cache::Directory,
    shot: &crate::photoshot::Photoshot,
    get: impl Fn(&Path) -> Option<Coordinates>,
) -> Option<Coordinates> {
    preferred_position(
        shot.arw.is_some(),
        || shot.sidecars.first().and_then(|sidecar| get(&sidecar.path)),
        || shot.jpegs.iter().find_map(|jpeg| {
            get(&jpeg.path).or_else(|| companion_xmp(dir, shot, &jpeg.path).and_then(&get))
        }),
        || shot.arw.as_ref().and_then(|raw| get(&raw.path)),
    )
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FolderGeo {
    pub points: Vec<GeoPoint>,
    pub needs_scan: bool,
}

fn card_position(
    directory: &crate::folder_cache::Directory,
    entry: &crate::folders::FolderEntry,
    get: impl Fn(&Path) -> Option<Coordinates>,
) -> Option<Coordinates> {
    if !entry.is_jpeg {
        return None;
    }
    let path = &entry.native;
    let shot = directory.shot_for_member(path);
    if let Some(raw) = shot.filter(|s| s.arw.is_some() && !entry.is_rendering) {
        return shot_gps(directory, raw, get);
    }
    get(path).or_else(|| {
        directory.names.jpeg_metadata_sidecars(path, shot).into_iter().flatten()
            .map(|i| &directory.entries[i])
            .filter(|entry| !entry.is_dir)
            .find_map(|entry| get(&entry.native))
    })
}

pub fn photo_geo_point(path: &Path, show_hidden: bool) -> Result<Option<GeoPoint>, String> {
    let parent = path.parent().ok_or("Missing photo folder")?;
    let directory = crate::folder_cache::snapshot(parent, show_hidden)?;
    let Some(entry) = directory
        .cards
        .iter()
        .find(|e| e.native.file_name() == path.file_name())
    else {
        return Ok(None);
    };
    Ok(
        card_position(&directory, entry, |p| directory.gps.read(p)).map(|(latitude, longitude)| {
            GeoPoint {
                path: entry.path.clone(),
                name: entry.name.clone(),
                latitude,
                longitude,
            }
        }),
    )
}

// Use the same lazy source order for a cache-only preview and the background
// scan. A missing high-priority source must not expose a lower-priority guess.
pub fn folder_locations(
    directory: &crate::folder_cache::Directory,
    scan: bool,
) -> Result<FolderGeo, String> {
    let mut result = FolderGeo::default();
    for entry in &directory.cards {
        crate::workers::checkpoint()?;
        let missing = std::cell::Cell::new(false);
        let get = |path: &Path| {
            if scan {
                directory.gps.read(path)
            } else {
                directory.gps.peek(path).unwrap_or_else(|| {
                    missing.set(true);
                    None
                })
            }
        };
        let coords = card_position(directory, entry, get);
        if missing.get() {
            result.needs_scan = true;
        } else if let Some((latitude, longitude)) = coords {
            result.points.push(GeoPoint {
                path: entry.path.clone(),
                name: entry.name.clone(),
                latitude,
                longitude,
            });
        }
    }
    Ok(result)
}

pub fn folder_geo_points(folder: &Path, show_hidden: bool) -> Result<Vec<GeoPoint>, String> {
    let directory = crate::folder_cache::snapshot(folder, show_hidden)?;
    Ok(folder_locations(&directory, true)?.points)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use super::*;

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
        jpeg_with_app1(jpeg, &app1)
    }

    fn jpeg_with_app1(jpeg: &[u8], app1: &[u8]) -> Vec<u8> {
        let length = (app1.len() + 2) as u16;
        let mut out = Vec::new();
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(app1);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    fn write_gps_jpeg(path: &Path, altitude_m: u32, below_sea_level: bool) {
        write_plain_jpeg(path);
        let jpeg = fs::read(path).unwrap();
        let with_exif = jpeg_with_exif(&jpeg, &gps_exif_tiff(altitude_m, below_sea_level));
        fs::write(path, with_exif).unwrap();
    }

    fn embed_xmp(path: &Path, xml: &str) {
        let app1 = format!("http://ns.adobe.com/xap/1.0/\0{xml}");
        let bytes = jpeg_with_app1(&fs::read(path).unwrap(), app1.as_bytes());
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn map_and_summary_find_exif_and_xmp_after_large_app_segments() {
        let dir = tempfile::tempdir().unwrap();
        let exif = dir.path().join("exif.jpg");
        let xmp = dir.path().join("xmp.jpg");
        write_gps_jpeg(&exif, 12, false);
        write_plain_jpeg(&xmp);
        embed_xmp(&xmp, r#"<rdf:Description exif:GPSLatitude="3S" exif:GPSLongitude="2E"/>"#);
        for (path, longitude) in [(&exif, 65.), (&xmp, 2.)] {
            let jpeg = fs::read(path).unwrap();
            let mut large = jpeg[..2].to_vec();
            for _ in 0..17 {
                large.extend_from_slice(&[0xff, 0xe2]);
                large.extend_from_slice(&65002u16.to_be_bytes());
                large.resize(large.len() + 65000, 0);
            }
            large.extend_from_slice(&jpeg[2..]);
            fs::write(path, large).unwrap();
            let data = read_metadata(path).unwrap();
            assert_eq!(data.longitude, Some(longitude));
            assert_eq!((data.width, data.height), (Some(12), Some(8)));
            assert!(read_jpeg_header(path).unwrap().len() < 1024);
        }
        let points = folder_geo_points(dir.path(), false).unwrap();
        assert_eq!(points.len(), 2);
        assert!(points.iter().any(|p| p.longitude == 65.));
        assert!(points.iter().any(|p| p.longitude == 2. && p.latitude == -3.));
    }

    #[test]
    fn incomplete_jpeg_scan_does_not_cache_missing_coordinates() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("test.jpg");
        fs::write(&image, [0xff, 0xd8, 0xff, 0xe2, 0, 10, 0]).unwrap();
        let listing = crate::folder_cache::open_directory(dir.path(), false).unwrap();
        assert!(folder_locations(&listing, true).unwrap().points.is_empty());
        assert!(folder_locations(&listing, false).unwrap().needs_scan);
    }

    #[test]
    fn direct_sidecar_only_replaces_present_descriptive_fields() {
        let dir = tempfile::tempdir().unwrap();
        let jpeg = dir.path().join("photo.jpg");
        let sidecar = dir.path().join("photo.jpg.xmp");
        write_plain_jpeg(&jpeg);
        embed_xmp(&jpeg, r#"<rdf:Description dc:title="Lake" dc:description="Morning" xmp:Label="Green">
            <dc:subject><rdf:Bag><rdf:li>water</rdf:li></rdf:Bag></dc:subject>
        </rdf:Description>"#);
        fs::write(&sidecar, r#"<rdf:Description xmp:Rating="2"/>"#).unwrap();
        let data = read_metadata(&jpeg).unwrap();
        assert_eq!(data.rating.as_deref(), Some("2"));
        assert_eq!(data.title.as_deref(), Some("Lake"));
        assert_eq!(data.description.as_deref(), Some("Morning"));
        assert_eq!(data.label.as_deref(), Some("Green"));
        assert_eq!(data.keywords, ["water"]);

        fs::write(&sidecar, r#"<rdf:Description dc:title="Sea" dc:description="Evening" xmp:Label="Blue">
            <dc:subject><rdf:Bag><rdf:li>sky</rdf:li><rdf:li>boat</rdf:li></rdf:Bag></dc:subject>
        </rdf:Description>"#).unwrap();
        let data = read_metadata(&jpeg).unwrap();
        assert_eq!(data.title.as_deref(), Some("Sea"));
        assert_eq!(data.description.as_deref(), Some("Evening"));
        assert_eq!(data.label.as_deref(), Some("Blue"));
        assert_eq!(data.keywords, ["sky", "boat"]);
    }

    #[test]
    fn default_jpegs_fill_missing_fields_from_the_root_only() {
        let (_dir_root, dir) = crate::test_dir();
        let camera = dir.join("DSC01527.JPG");
        let processed = dir.join("DSC01527.ARW.jpg");
        let edit = dir.join("DSC01527.small.jpg");
        fs::write(dir.join("DSC01527.ARW"), b"raw").unwrap();
        for path in [&camera, &processed, &edit] {
            write_plain_jpeg(path);
        }
        let root = r#"<rdf:Description xmp:Rating="4" tiff:Make="SONY" tiff:Model="ILCE-6700"
            exif:GPSLatitude="59,30N" exif:GPSLongitude="24,15W" exif:FNumber="56/10"
            exif:ExposureTime="1/125" exif:FocalLength="750/10" aux:Lens="Zoom"
            exif:DateTimeOriginal="2025-01-25T18:10:08">
            <dc:title>Root title</dc:title>
            <exif:ISOSpeedRatings><rdf:Seq><rdf:li>200</rdf:li></rdf:Seq></exif:ISOSpeedRatings>
        </rdf:Description>"#;
        fs::write(dir.join("DSC01527.xmp"), root).unwrap();
        embed_xmp(&processed, r#"<x:xmpmeta><rdf:Description xmp:Rating='2'
            exif:GPSLatitude='10S' exif:FNumber='4/1' tiff:Model='Local'/></x:xmpmeta>"#);
        let bytes = fs::read(&processed).unwrap();
        let data = read_metadata(&processed).unwrap();
        assert_eq!(data.rating.as_deref(), Some("2"));
        assert_eq!(data.camera_model.as_deref(), Some("Local"));
        assert_eq!(data.f_number.as_deref(), Some("f/4"));
        assert_eq!(data.camera_make.as_deref(), Some("SONY"));
        assert_eq!(data.lens_model.as_deref(), Some("Zoom"));
        assert_eq!(data.iso.as_deref(), Some("200"));
        assert_eq!(data.exposure_time.as_deref(), Some("1/125 s"));
        assert_eq!(data.focal_length.as_deref(), Some("75 mm"));
        assert_eq!(data.date_time_original.as_deref(), Some("2025-01-25 18:10:08"));
        assert_eq!(data.latitude.zip(data.longitude), Some((59.5, -24.25)));
        assert!(data.title.is_none());
        assert_eq!(fs::read(&processed).unwrap(), bytes);
        let data = read_metadata(&camera).unwrap();
        assert_eq!(data.rating.as_deref(), Some("4"));
        assert_eq!(data.f_number.as_deref(), Some("f/5.6"));
        assert_eq!(data.latitude.zip(data.longitude), Some((59.5, -24.25)));
        let point = photo_geo_point(&camera, false).unwrap().unwrap();
        assert_eq!((point.latitude, point.longitude), (59.5, -24.25));
        let data = read_metadata(&edit).unwrap();
        assert!(data.rating.is_none() && data.iso.is_none() && data.latitude.is_none());
        assert!(photo_geo_point(&edit, false).unwrap().is_none());
    }

    #[test]
    fn raw_group_falls_back_to_jpeg_sidecar_but_prefers_shot_coordinates() {
        let (_dir_root, dir) = crate::test_dir();
        let raw = dir.join("a.ARW");
        fs::write(&raw, "raw").unwrap();
        write_plain_jpeg(&dir.join("a.jpg"));
        let xmp = dir.join("a.jpg.xmp");
        fs::write(&xmp, r#"<x exif:GPSLatitude="30N" exif:GPSLongitude="40E"/>"#).unwrap();
        let coords = |p: GeoPoint| (p.latitude, p.longitude);
        assert_eq!(coords(photo_geo_point(&raw, false).unwrap().unwrap()), (30., 40.));
        assert_eq!(read_metadata(&raw).unwrap().latitude, Some(30.));
        let points = folder_geo_points(&dir, false).unwrap();
        // Map markers must identify the same card through directory aliases.
        let listing = crate::folders::folder_result(&dir, false).unwrap();
        assert_eq!(listing.shots[0].name, "a");
        assert_eq!(points[0].path, listing.shots[0].path);
        assert_eq!(points[0].latitude, 30.);
        fs::write(&xmp, r#"<x exif:GPSLatitude="31.5N" exif:GPSLongitude="40E"/>"#).unwrap();
        assert_eq!(read_metadata(&raw).unwrap().latitude, Some(31.5));
        fs::write(dir.join("a.xmp"), r#"<x exif:GPSLatitude="1S" exif:GPSLongitude="2W"/>"#).unwrap();
        crate::folder_cache::open_directory(&dir, false).unwrap();
        assert_eq!(coords(photo_geo_point(&raw, false).unwrap().unwrap()), (-1., -2.));
        assert_eq!(read_metadata(&dir.join("a.jpg")).unwrap().latitude, Some(31.5));
    }

    #[test]
    fn rating_writes_only_the_selected_jpeg_and_zero_overrides_the_sidecar() {
        let (_root, dir) = crate::test_dir();
        let raw = dir.join("a.ARW");
        let preview = dir.join("a.ARW.jpg");
        let camera = dir.join("a.JPG");
        let xmp = dir.join("a.xmp");
        let xml = r#"<rdf:Description xmp:Rating="4"/>"#;
        fs::write(&raw, b"raw").unwrap();
        fs::write(&xmp, xml).unwrap();
        write_plain_jpeg(&camera);
        write_gps_jpeg(&preview, 42, false);
        let original = fs::read(&preview).unwrap();
        let other = fs::read(&camera).unwrap();
        assert_eq!(read_metadata(&preview).unwrap().rating.as_deref(), Some("4"));
        for rating in [5, 1, 0] {
            crate::photo_write::update_jpeg(&preview, |bytes| {
                crate::metadata_edit::rated_jpeg(bytes, rating)
            }).unwrap();
            crate::folder_cache::invalidate(&preview);
            let meta = read_metadata(&preview).unwrap();
            assert_eq!(meta.rating, Some(rating.to_string()));
            assert_eq!(meta.altitude, Some(42.));
            // Removing the new XMP segment must recover every original byte.
            let mut jpeg = fs::read(&preview).unwrap();
            let start = memchr::memmem::find(&jpeg, b"http://ns.adobe.com/xap/1.0/\0").unwrap() - 4;
            let length = u16::from_be_bytes([jpeg[start + 2], jpeg[start + 3]]) as usize;
            jpeg.drain(start..start + 2 + length);
            assert_eq!(jpeg, original);
        }
        assert_eq!(fs::read(&camera).unwrap(), other);
        assert_eq!(fs::read(&raw).unwrap(), b"raw");
        assert_eq!(fs::read_to_string(&xmp).unwrap(), xml);
    }

    #[test]
    fn rating_replaces_windows_exif_and_embedded_xmp_without_losing_keywords() {
        let (_root, dir) = crate::test_dir();
        let file = dir.join("a.crop.JPEG");
        write_plain_jpeg(&file);
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        push_u16(&mut tiff, 2);
        ifd_entry(&mut tiff, 0x4746, 3, 1, 1);
        ifd_entry(&mut tiff, 0x4749, 3, 1, 1);
        push_u32(&mut tiff, 0);
        fs::write(&file, jpeg_with_exif(&fs::read(&file).unwrap(), &tiff)).unwrap();
        embed_xmp(&file, r#"<rdf:Description xmp:Label="Green">
            <xmp:Rating>2</xmp:Rating>
            <custom:region><rdf:Description xmp:Rating="4"/></custom:region>
            <dc:subject><rdf:Bag><rdf:li>Sea &amp; sky</rdf:li></rdf:Bag></dc:subject>
        </rdf:Description>"#);
        let bytes = crate::metadata_edit::rated_jpeg(&fs::read(&file).unwrap(), 3).unwrap();
        let xml = extract_xmp_packet(&bytes).unwrap();
        assert_eq!(xml.matches("xmp:Rating").count(), 2);
        assert!(xml.contains(r#"<custom:region><rdf:Description xmp:Rating="4"/></custom:region>"#));
        assert_eq!(parse_xmp(&xml).unwrap().rating.as_deref(), Some("3"));
        fs::write(&file, bytes).unwrap();
        let meta = read_metadata(&file).unwrap();
        assert_eq!(meta.rating.as_deref(), Some("3"));
        assert_eq!(meta.label.as_deref(), Some("Green"));
        assert_eq!(meta.keywords, ["Sea & sky"]);
    }

    #[test]
    fn invalid_rating_or_damaged_xmp_leaves_original_intact() {
        let (_root, dir) = crate::test_dir();
        let file = dir.join("a.jpg");
        write_plain_jpeg(&file);
        let save = |rating| crate::photo_write::update_jpeg(&file, |bytes| {
            crate::metadata_edit::rated_jpeg(bytes, rating)
        });
        let before = fs::read(&file).unwrap();
        assert!(save(6).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
        embed_xmp(&file, "<rdf:Description><broken>");
        let before = fs::read(&file).unwrap();
        assert!(save(4).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
    }

    #[test]
    fn jpeg_ratings_and_coordinates_stay_independent() {
        let (_dir_root, dir) = crate::test_dir();
        let camera = dir.join("a.jpg");
        let processed = dir.join("a.ARW.jpeg");
        fs::write(dir.join("a.ARW"), b"raw").unwrap();
        write_gps_jpeg(&camera, 12, false);
        write_plain_jpeg(&processed);
        embed_xmp(&camera, "<rdf:Description><xmp:Rating>0</xmp:Rating></rdf:Description>");
        embed_xmp(&processed, r#"<rdf:Description xmp:Rating="5" exif:GPSLatitude="3S" exif:GPSLongitude="2E"/>"#);
        fs::write(dir.join("a.xmp"), r#"<rdf:Description xmp:Rating="3" exif:GPSLatitude="30N" exif:GPSLongitude="40E"/>"#).unwrap();
        let a = read_metadata(&camera).unwrap();
        let b = read_metadata(&processed).unwrap();
        assert_eq!(a.rating.as_deref(), Some("0"));
        assert_eq!(b.rating.as_deref(), Some("5"));
        assert_eq!(a.longitude, Some(65.0));
        assert_eq!(b.latitude.zip(b.longitude), Some((-3., 2.)));
        assert_eq!(read_metadata(&dir.join("a.ARW")).unwrap().rating.as_deref(), Some("3"));
    }

    #[test]
    fn jpeg_without_raw_uses_its_own_sidecar_then_root() {
        let (_dir_root, dir) = crate::test_dir();
        let path = dir.join("a.ARW.jpg");
        write_plain_jpeg(&path);
        fs::write(dir.join("a.ARW.jpg.xmp"), r#"<rdf:Description xmp:Rating="2"/>"#).unwrap();
        let root = dir.join("a.xmp");
        fs::write(&root, r#"<rdf:Description xmp:Rating="4" exif:GPSLatitude="1N" exif:GPSLongitude="2E"/>"#).unwrap();
        let data = read_metadata(&path).unwrap();
        assert_eq!(data.rating.as_deref(), Some("2"));
        assert_eq!(data.latitude.zip(data.longitude), Some((1., 2.)));
        assert_eq!(photo_geo_point(&path, false).unwrap().unwrap().latitude, 1.);
        fs::write(root, r#"<rdf:Description exif:ISO="640"/>"#).unwrap();
        assert_eq!(read_metadata(&path).unwrap().iso.as_deref(), Some("640"));
    }

    #[test]
    fn revisiting_a_folder_only_reads_new_or_changed_gps_sources() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let open = || crate::folders::folder_result(a.path(), false).unwrap().geo;
        let scan = || folder_geo_points(a.path(), false).unwrap();
        let reads = || GPS_READS.with(|count| count.replace(0));
        let tagged = a.path().join("tagged.jpg");
        let plain = a.path().join("plain.jpg");
        let xmp = a.path().join("raw.xmp");
        write_gps_jpeg(&tagged, 3, false);
        write_plain_jpeg(&plain);
        fs::write(a.path().join("raw.ARW"), b"raw").unwrap();
        fs::write(
            &xmp,
            r#"<x exif:GPSLatitude="30N" exif:GPSLongitude="40E"/>"#,
        )
        .unwrap();
        reads();
        assert!(open().needs_scan);
        assert_eq!(reads(), 0);
        assert!(photo_geo_point(&tagged, false).unwrap().is_some());
        assert_eq!(reads(), 1);
        assert_eq!(scan().len(), 2);
        assert_eq!(reads(), 2);
        write_plain_jpeg(&b.path().join("plain.jpg"));
        crate::folders::folder_result(b.path(), false).unwrap();
        assert!(folder_geo_points(b.path(), false).unwrap().is_empty());
        assert_eq!(reads(), 1);
        crate::folders::LISTINGS.with(|listings| listings.set(0));
        let warm = open();
        assert!(!warm.needs_scan);
        assert_eq!(warm.points.len(), 2);
        assert_eq!(scan().len(), 2);
        read_metadata(a.path()).unwrap();
        assert_eq!(crate::folders::LISTINGS.with(|listings| listings.get()), 1);
        assert_eq!(reads(), 0);

        fs::write(
            &xmp,
            r#"<x exif:GPSLatitude="31.5N" exif:GPSLongitude="40E"/>"#,
        )
        .unwrap();
        crate::folder_cache::invalidate(a.path());
        let partial = open();
        assert!(partial.needs_scan);
        assert_eq!(partial.points.len(), 1);
        assert_eq!(partial.points[0].name, "tagged.jpg");
        assert!(scan().iter().any(|point| point.latitude == 31.5));
        assert_eq!(reads(), 1);

        fs::remove_file(&tagged).unwrap();
        write_plain_jpeg(&a.path().join("new.jpg"));
        assert!(open().needs_scan);
        assert_eq!(scan().len(), 1);
        assert_eq!(reads(), 1);
        write_gps_jpeg(&plain, 1, false);
        assert!(open().needs_scan);
        assert_eq!(scan().len(), 2);
        assert_eq!(reads(), 1);
        crate::folder_cache::invalidate(&plain);
        assert!(open().needs_scan);
        assert_eq!(scan().len(), 2);
        assert_eq!(reads(), 1);
    }

    #[test]
    fn hidden_photos_share_visible_gps_reads_but_never_leak_into_the_visible_map() {
        let dir = tempfile::tempdir().unwrap();
        write_gps_jpeg(&dir.path().join("a.jpg"), 5, false);
        write_gps_jpeg(&dir.path().join(".b.jpg"), 5, false);
        let open = |hidden| {
            crate::folders::folder_result(dir.path(), hidden)
                .unwrap()
                .geo
        };
        let scan = |hidden| folder_geo_points(dir.path(), hidden).unwrap();
        GPS_READS.with(|count| count.set(0));
        assert!(open(false).needs_scan);
        assert_eq!(scan(false).len(), 1);
        assert_eq!(open(true).points.len(), 1);
        assert_eq!(scan(true).len(), 2);
        assert_eq!(open(false).points.len(), 1);
        assert_eq!(GPS_READS.with(|count| count.get()), 2);
    }

    #[test]
    fn empty_gps_results_are_cached_but_failed_reads_are_retried() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("test.jpg");
        write_plain_jpeg(&image);
        let listing = crate::folder_cache::open_directory(dir.path(), false).unwrap();
        let bytes = fs::read(&image).unwrap();
        fs::remove_file(&image).unwrap();
        assert!(folder_locations(&listing, true).unwrap().points.is_empty());
        assert!(folder_locations(&listing, false).unwrap().needs_scan);
        fs::write(&image, bytes).unwrap();
        assert!(folder_locations(&listing, true).unwrap().points.is_empty());
        assert!(!folder_locations(&listing, false).unwrap().needs_scan);
    }

    #[test]
    fn directory_metadata_reports_current_folder_file_size() {
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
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
    fn raw_sidecar_position_wins_in_both_inspector_and_map() {
        let (_dir_root, dir) = crate::test_dir();
        let file = dir.join("a.ARW");
        fs::write(&file, b"raw").unwrap();
        write_gps_jpeg(&dir.join("a.jpg"), 10, false);
        fs::write(dir.join("a.xmp"), r#"<rdf:Description exif:GPSLatitude="30N" exif:GPSLongitude="40E"/>"#).unwrap();
        let data = read_metadata(&file).unwrap();
        let points = folder_geo_points(&dir, false).unwrap();
        assert_eq!(data.latitude.zip(data.longitude), Some((30.0, 40.0)));
        assert_eq!((points[0].latitude, points[0].longitude), (30.0, 40.0));
    }

    #[test]
    fn editing_jpeg_exif_preserves_altitude_and_takes_priority_over_stale_sidecars() {
        let (_dir_root, dir) = crate::test_dir();
        let path = dir.join("a.jpg");
        write_gps_jpeg(&path, 42, true);
        fs::write(dir.join("a.xmp"), r#"<rdf:Description exif:GPSLatitude="30N" exif:GPSLongitude="40E"/>"#).unwrap();
        crate::gps_write::write_jpeg_gps(&path, 1.5, -2.25).unwrap();
        let data = read_metadata(&path).unwrap();
        assert_eq!(data.latitude.zip(data.longitude), Some((1.5, -2.25)));
        assert_eq!(data.altitude, Some(-42.0));
        let point = photo_geo_point(&path, false).unwrap().unwrap();
        assert_eq!((point.latitude, point.longitude), (1.5, -2.25));
    }

    #[test]
    fn gps_altitude_below_sea_level_is_negative() {
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("below.jpg");
        write_gps_jpeg(&jpeg, 12, true);
        let metadata = read_metadata(&jpeg).unwrap();
        assert!(metadata.latitude.unwrap() > 12.0);
        assert!(metadata.longitude.unwrap() > 64.0);
        assert_eq!(metadata.altitude, Some(-12.0));
    }

    #[test]
    fn gps_altitude_above_sea_level_stays_positive() {
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("above.jpg");
        write_gps_jpeg(&jpeg, 40, false);
        let metadata = read_metadata(&jpeg).unwrap();
        assert_eq!(metadata.altitude, Some(40.0));
    }

    #[test]
    fn folder_geo_points_skips_unreadable_jpeg() {
        let (_dir_root, dir) = crate::test_dir();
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
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("gone.jpg");
        let err = read_metadata(&jpeg).unwrap_err();
        assert_eq!(err, "File disappeared during open");
    }

    #[test]
    fn jpeg_bit_depth_is_filled_from_decoder() {
        let (_dir_root, dir) = crate::test_dir();
        let jpeg = dir.join("plain.jpg");
        write_plain_jpeg(&jpeg);
        let metadata = read_metadata(&jpeg).unwrap();
        assert_eq!(metadata.bit_depth, Some(8));
    }

    #[test]
    fn xmp_reads_alt_text_attributes_and_distinct_keywords() {
        let xml = r#"<x:xmpmeta><rdf:RDF>
            <rdf:Description xmp:Rating="4" xmp:Label="Red">
                <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Tom &amp; Jerry</rdf:li></rdf:Alt></dc:title>
                <dc:description><rdf:Alt><rdf:li xml:lang="x-default">Evening light</rdf:li></rdf:Alt></dc:description>
                <dc:subject><rdf:Bag>
                    <rdf:li>Caf&#233;</rdf:li>
                    <rdf:li>crane</rdf:li>
                    <rdf:li>golden light</rdf:li>
                </rdf:Bag></dc:subject>
            </rdf:Description>
        </rdf:RDF></x:xmpmeta>"#;
        let xmp = parse_xmp(xml).unwrap();
        assert_eq!(xmp.title.as_deref(), Some("Tom & Jerry"));
        assert_eq!(xmp.description.as_deref(), Some("Evening light"));
        assert_eq!(xmp.rating.as_deref(), Some("4"));
        assert_eq!(xmp.label.as_deref(), Some("Red"));
        assert_eq!(xmp.keywords, ["Café", "crane", "golden light"]);
    }

    #[test]
    fn arw_gps_is_read_from_the_file_header() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("GPS.ARW"), gps_exif_tiff(12, false)).unwrap();
        let points = folder_geo_points(dir.path(), false).unwrap();
        assert_eq!(points.len(), 1);
        assert!((points[0].latitude - (12. + 34. / 60. + 56. / 3600.)).abs() < 1e-6);
        assert_eq!(points[0].longitude, 65.);
    }

    #[test]
    fn arw_metadata_falls_back_when_ifd_is_beyond_prefix() {
        let (_dir_root, dir) = crate::test_dir();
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
    fn arw_camera_fields_survive_adding_a_keyword_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("photo.ARW");
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        push_u16(&mut tiff, 3);
        ifd_entry(&mut tiff, 0x100, 4, 1, 6000); // ImageWidth
        ifd_entry(&mut tiff, 0x10f, 2, 4, u32::from_le_bytes(*b"ABC\0")); // Make
        ifd_entry(&mut tiff, 0x110, 2, 3, u32::from_le_bytes(*b"M1\0\0")); // Model
        push_u32(&mut tiff, 0);
        fs::write(&raw, tiff).unwrap();
        let before = read_metadata(&raw).unwrap();
        assert!(before.is_jpeg);
        assert_eq!(before.camera_make.as_deref(), Some("ABC"));
        assert_eq!(before.camera_model.as_deref(), Some("M1"));
        assert_eq!(before.width, Some(6000));

        let xml = "<rdf:Description><dc:subject><rdf:Bag><rdf:li>sea</rdf:li></rdf:Bag></dc:subject></rdf:Description>";
        fs::write(dir.path().join("photo.xmp"), xml).unwrap();
        crate::folder_cache::open_directory(dir.path(), false).unwrap();
        let after = read_metadata(&raw).unwrap();
        assert!(after.sidecar_path.unwrap().ends_with("photo.xmp"));
        assert_eq!(after.keywords, ["sea"]);
        assert_eq!(after.camera_make, before.camera_make);
    }
}
