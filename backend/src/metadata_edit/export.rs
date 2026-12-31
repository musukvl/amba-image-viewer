//! Carry the selected input's capture metadata into the rendered pixels.
//! Rebuild the primary IFD so no uncropped thumbnail or RAW image offsets survive.
use super::{EXIF, XMP, build_tiff, packets, replace_app1};
use crate::{
    folder_cache, folders, metadata::gps_from_exif, metadata_codec::*, photo_io, photoshot,
    thumbnails,
};
use exif::{Context, Exif, Field, In, Reader, Tag, Value, experimental::Writer};
use quick_xml::escape::escape;
use std::{collections::BTreeMap, io::Cursor, path::Path};

fn read_source(path: &Path) -> Result<(Option<Exif>, XmpSummary), String> {
    let raw = photoshot::is_arw_path(path);
    let bytes = if folders::is_jpeg_path(path) {
        thumbnails::jpeg_metadata_header(path)?
    } else {
        photo_io::prefix(path, 1024 * 1024).map_err(|e| e.to_string())?
    };
    let xmp = extract_xmp_packet(&bytes)
        .and_then(|xml| parse_xmp(&xml).ok())
        .unwrap_or_default();
    let mut reader = Reader::new();
    reader.continue_on_error(true);
    let parsed = if raw {
        let at_limit = bytes.len() == 1024 * 1024;
        let parsed = reader.read_raw(bytes);
        if at_limit && parsed.is_err() {
            reader.read_raw(photo_io::bytes(path).map_err(|e| e.to_string())?)
        } else {
            parsed
        }
    } else {
        reader.read_from_container(&mut Cursor::new(bytes))
    };
    Ok((
        parsed
            .or_else(|err| err.distill_partial_result(|_| {}))
            .ok(),
        xmp,
    ))
}

fn sidecar(path: Option<&Path>) -> Result<XmpSummary, String> {
    let Some(path) = path else {
        return Ok(XmpSummary::default());
    };
    let text = photo_io::text(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    Ok(parse_xmp(&text).unwrap_or_default())
}

fn capture_field(tag: Tag) -> bool {
    match tag.context() {
        // Only descriptive TIFF tags, resolution, Windows ratings and XP text.
        Context::Tiff => {
            matches!(
                tag,
                Tag::ImageDescription
                    | Tag::Make
                    | Tag::Model
                    | Tag::XResolution
                    | Tag::YResolution
                    | Tag::ResolutionUnit
                    | Tag::Software
                    | Tag::DateTime
                    | Tag::Artist
                    | Tag::Copyright
            ) || matches!(tag.number(), 0x4746 | 0x4749 | 0x9c9b..=0x9c9f)
        }
        // Maker notes can contain private offsets and full-size previews.
        Context::Exif => !matches!(
            tag,
            Tag::MakerNote
                | Tag::ComponentsConfiguration
                | Tag::PixelXDimension
                | Tag::PixelYDimension
                | Tag::ColorSpace
                | Tag::SubjectArea
                | Tag::SubjectLocation
        ),
        _ => false,
    }
}

fn primary(tag: Tag, value: Value) -> Field {
    Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    }
}

fn export_tiff(
    source: Option<&Exif>,
    raw: Option<&Exif>,
    xmp: &[&XmpSummary],
    (width, height): (u32, u32),
) -> Result<Option<Vec<u8>>, String> {
    let mut fields = BTreeMap::new();
    for data in source.into_iter().chain(raw) {
        for field in data
            .fields()
            .filter(|f| f.ifd_num == In::PRIMARY && capture_field(f.tag))
        {
            if !matches!(field.value, Value::Unknown(..)) {
                fields.entry(field.tag).or_insert(field);
            }
        }
    }

    // Never combine half of one coordinate pair with another source. Keep
    // native GPS rationals (including timestamp, accuracy and altitude) intact.
    let native = source.filter(|data| gps_from_exif(data).is_some());
    let position = xmp.iter().find_map(|packet| packet.position());
    let gps =
        native.or_else(|| raw.filter(|data| position.is_none() && gps_from_exif(data).is_some()));
    if let Some(data) = gps {
        for field in data.fields().filter(|f| {
            f.ifd_num == In::PRIMARY
                && f.tag.context() == Context::Gps
                && !matches!(f.value, Value::Unknown(..))
        }) {
            fields.entry(field.tag).or_insert(field);
        }
    }
    if fields.is_empty() && position.is_none() && source.is_none() {
        return Ok(None);
    }
    let mut output = vec![
        primary(Tag::Orientation, Value::Short(vec![1])),
        primary(Tag::YCbCrPositioning, Value::Short(vec![1])),
        primary(
            Tag::ComponentsConfiguration,
            Value::Undefined(vec![1, 2, 3, 0], 0),
        ),
        primary(Tag::PixelXDimension, Value::Long(vec![width])),
        primary(Tag::PixelYDimension, Value::Long(vec![height])),
        primary(Tag::ColorSpace, Value::Short(vec![1])), // Canvas exports sRGB.
    ];
    if !fields.contains_key(&Tag::ExifVersion) {
        output.push(primary(
            Tag::ExifVersion,
            Value::Undefined(b"0232".to_vec(), 0),
        ));
    }
    if !fields.contains_key(&Tag::FlashpixVersion) {
        output.push(primary(
            Tag::FlashpixVersion,
            Value::Undefined(b"0100".to_vec(), 0),
        ));
    }
    if gps.is_none()
        && let Some(packet) = xmp.iter().find(|p| p.position().is_some())
        && let Some(alt) = packet
            .field(&["GPSAltitude"])
            .and_then(xmp_number)
            .filter(|alt| alt.is_finite() && alt.abs() < 4_000_000.)
    {
        let below = alt < 0. || packet.field(&["GPSAltitudeRef"]) == Some("1");
        output.push(primary(
            Tag::GPSAltitudeRef,
            Value::Byte(vec![u8::from(below)]),
        ));
        output.push(primary(
            Tag::GPSAltitude,
            Value::Rational(vec![exif::Rational {
                num: (alt.abs() * 1000.).round() as u32,
                denom: 1000,
            }]),
        ));
    }
    let mut writer = Writer::new();
    for field in fields.into_values().chain(&output) {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer
        .write(&mut tiff, source.or(raw).is_none_or(Exif::little_endian))
        .map_err(|e| format!("Cannot copy EXIF: {e}"))?;
    let tiff = tiff.into_inner();
    if gps.is_none()
        && let Some((lat, lon)) = position
    {
        return build_tiff(tiff, lat, lon).map(Some);
    }
    Ok(Some(tiff))
}

// Copy descriptive properties, never a developer's crop, orientation,
// thumbnails, or editing history. Sidecar captions override embedded ones.
fn export_xmp(
    embedded: &XmpSummary,
    direct: &XmpSummary,
    root: &XmpSummary,
    raw: &XmpSummary,
) -> Option<String> {
    let packets = [direct, embedded, root, raw];
    let capture = [embedded, direct, root, raw];
    let mut properties = String::new();
    for (name, value) in [
        ("title", packets.iter().find_map(|p| p.title.as_deref())),
        (
            "description",
            packets.iter().find_map(|p| p.description.as_deref()),
        ),
        ("rights", packets.iter().find_map(|p| p.field(&["rights"]))),
    ] {
        if let Some(value) = value {
            properties.push_str(&format!(r#"<dc:{name}><rdf:Alt><rdf:li xml:lang="x-default">{}</rdf:li></rdf:Alt></dc:{name}>"#, escape(value)));
        }
    }
    if let Some(creator) = packets.iter().find_map(|p| p.field(&["creator"])) {
        properties.push_str(&format!(
            "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>",
            escape(creator)
        ));
    }
    if let Some(p) = packets.iter().find(|p| !p.keywords.is_empty()) {
        properties.push_str("<dc:subject><rdf:Bag>");
        for keyword in &p.keywords {
            properties.push_str(&format!("<rdf:li>{}</rdf:li>", escape(keyword)));
        }
        properties.push_str("</rdf:Bag></dc:subject>");
    }
    for (name, value) in [
        ("Rating", capture.iter().find_map(|p| p.rating.as_deref())),
        ("Label", packets.iter().find_map(|p| p.label.as_deref())),
    ] {
        if let Some(value) = value {
            properties.push_str(&format!("<xmp:{name}>{}</xmp:{name}>", escape(value)));
        }
    }
    // Some converters keep the shooting settings only in XMP.
    for (name, keys) in [
        ("tiff:Make", &["Make"][..]),
        ("tiff:Model", &["Model"]),
        ("aux:Lens", &["LensModel", "Lens"]),
        ("exif:DateTimeOriginal", &["DateTimeOriginal", "CreateDate"]),
        ("exif:ExposureTime", &["ExposureTime"]),
        ("exif:FNumber", &["FNumber"]),
        ("exif:FocalLength", &["FocalLength"]),
    ] {
        if let Some(value) = capture.iter().find_map(|p| p.field(keys)) {
            properties.push_str(&format!("<{name}>{}</{name}>", escape(value)));
        }
    }
    if let Some(iso) = capture
        .iter()
        .find_map(|p| p.field(&["PhotographicSensitivity", "ISOSpeedRatings", "ISO"]))
    {
        properties.push_str(&format!(
            "<exif:ISOSpeedRatings><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></exif:ISOSpeedRatings>",
            escape(iso)
        ));
    }
    if properties.is_empty() {
        return None;
    }
    Some(format!(
        r#"<?xpacket begin="{}" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/"
 xmlns:tiff="http://ns.adobe.com/tiff/1.0/" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:aux="http://ns.adobe.com/exif/1.0/aux/">{properties}</rdf:Description>
</rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#,
        '\u{feff}'
    ))
}

pub(crate) fn inherit_metadata(input: &Path, mut jpeg: Vec<u8>) -> Result<Vec<u8>, String> {
    let (source, embedded) = read_source(input)?;
    let dir = folder_cache::snapshot(input.parent().ok_or("Missing source folder")?, true)?;
    let shot = dir.shot_for_member(&dir.canonical.join(input.file_name().unwrap()));
    let [direct, root] = dir
        .names
        .jpeg_metadata_sidecars(input, shot)
        .map(|idx| idx.map(|i| dir.entries[i].native.as_path()));
    let direct = sidecar(direct)?;
    let root = sidecar(root)?;
    // A denoised RAW companion may have been stripped of all camera tags.
    // Named input JPEGs remain independent of other photos in the directory.
    let (raw, raw_xmp) = match shot
        .filter(|s| s.is_companion(input))
        .and_then(|s| s.arw.as_ref())
    {
        Some(arw) => read_source(&arw.path)?,
        None => Default::default(),
    };

    let size = jpeg_sof_dimensions(&jpeg).ok_or("Missing JPEG frame")?;
    let tiff = export_tiff(
        source.as_ref(),
        raw.as_ref(),
        &[&embedded, &direct, &root, &raw_xmp],
        size,
    )?;
    let xml = export_xmp(&embedded, &direct, &root, &raw_xmp);
    if let Some(bytes) = tiff {
        let header = packets(&jpeg)?;
        jpeg = replace_app1(
            &jpeg,
            header.exif.unwrap_or(header.insert..header.insert),
            EXIF,
            &bytes,
        )?;
    }
    if let Some(xml) = xml {
        let header = packets(&jpeg)?;
        jpeg = replace_app1(
            &jpeg,
            header.xmp.unwrap_or(header.insert..header.insert),
            XMP,
            xml.as_bytes(),
        )?;
    }
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::read_metadata;
    use std::fs;

    const PHOTO: &[u8] = include_bytes!("../../../scripts/fixtures/alpha.jpg");

    fn camera_tiff(le: bool) -> Vec<u8> {
        let fields = [
            primary(Tag::Orientation, Value::Short(vec![6])),
            primary(Tag::PixelXDimension, Value::Long(vec![6000])),
            primary(Tag::PixelYDimension, Value::Long(vec![4000])),
            primary(Tag::PhotographicSensitivity, Value::Short(vec![640])),
            primary(Tag::LensModel, Value::Ascii(vec![b"FE 24mm".to_vec()])),
            primary(
                Tag::ImageDescription,
                Value::Ascii(vec![b"Evening".to_vec()]),
            ),
            primary(
                Tag::DateTimeOriginal,
                Value::Ascii(vec![b"2020:03:04 15:20:53".to_vec()]),
            ),
        ];
        let mut writer = Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        writer.set_jpeg(PHOTO, In::THUMBNAIL);
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, le).unwrap();
        build_tiff(tiff.into_inner(), 59.437, -24.75).unwrap()
    }

    #[test]
    fn capture_survives_without_old_orientation_or_thumbnail() {
        let (_temp, dir) = crate::test_dir();
        for le in [false, true] {
            let input = dir.join(format!("source{le}.jpg"));
            let tiff = camera_tiff(le);
            let jpeg =
                replace_app1(PHOTO, packets(PHOTO).unwrap().exif.unwrap(), EXIF, &tiff).unwrap();
            fs::write(&input, &jpeg).unwrap();
            let output = inherit_metadata(&input, PHOTO.to_vec()).unwrap();
            let exif = Reader::new()
                .read_from_container(&mut Cursor::new(&output))
                .unwrap();
            let number = |tag| exif.get_field(tag, In::PRIMARY).unwrap().value.get_uint(0);
            assert_eq!(number(Tag::Orientation), Some(1));
            assert_eq!(number(Tag::PixelXDimension), Some(640));
            assert_eq!(number(Tag::PixelYDimension), Some(360));
            assert_eq!(number(Tag::PhotographicSensitivity), Some(640));
            assert_eq!(gps_from_exif(&exif), Some((59.437, -24.75)));
            assert!(!exif.fields().any(|field| field.ifd_num == In::THUMBNAIL));
            assert!(memchr::memmem::find(&output, PHOTO).is_none());
            let standalone = dir.join(format!("export{le}.jpg"));
            fs::write(&standalone, output).unwrap();
            let info = read_metadata(&standalone).unwrap();
            assert_eq!(info.description.as_deref(), Some("Evening"));
            assert_eq!(info.lens_model.as_deref(), Some("FE 24mm"));
            assert!(info.date_time_original.unwrap().contains("15:20:53"));
            assert_eq!(fs::read(input).unwrap(), jpeg);
        }
    }

    #[test]
    fn companion_uses_raw_tags_and_sidecar_position_without_develop_settings() {
        let (_temp, dir) = crate::test_dir();
        let input = dir.join("A.ARW.jpg");
        fs::write(&input, PHOTO).unwrap();
        fs::write(dir.join("A.ARW"), camera_tiff(true)).unwrap();
        let xml = r#"<rdf:Description exif:GPSLatitude="33,30S" exif:GPSLongitude="18,15E"
            exif:GPSAltitude="17/2" exif:GPSAltitudeRef="1" xmp:Rating="4"
            crs:CropLeft="0.5" dc:title="Вечер" dc:description="Берег &amp; море">
            <dc:subject><rdf:Bag><rdf:li>one</rdf:li><rdf:li>два</rdf:li></rdf:Bag></dc:subject>
            </rdf:Description>"#;
        fs::write(dir.join("A.xmp"), xml).unwrap();
        let jpeg = inherit_metadata(&input, PHOTO.to_vec()).unwrap();
        assert!(memchr::memmem::find(&jpeg, b"CropLeft").is_none());
        let standalone = dir.join("export.jpg");
        fs::write(&standalone, jpeg).unwrap();
        let info = read_metadata(&standalone).unwrap();
        assert_eq!(info.camera_make.as_deref(), Some("TestCamera"));
        assert_eq!(info.lens_model.as_deref(), Some("FE 24mm"));
        assert_eq!(
            (info.latitude, info.longitude, info.altitude),
            (Some(-33.5), Some(18.25), Some(-8.5))
        );
        assert_eq!(info.description.as_deref(), Some("Берег & море"));
        assert_eq!(info.title.as_deref(), Some("Вечер"));
        assert_eq!(info.rating.as_deref(), Some("4"));
        assert_eq!(info.keywords, ["one", "два"]);
        assert_eq!(fs::read_to_string(dir.join("A.xmp")).unwrap(), xml);
        assert!(info.sidecar_path.is_none());
    }
}
