mod export;
pub(crate) use export::inherit_metadata;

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

fn dms_rationals(value: f64, le: bool) -> Vec<u8> {
    let abs = value.abs();
    let ticks = (abs * 36_000_000.0).round() as u64;
    let degrees = (ticks / 36_000_000) as u32;
    let minutes = (ticks / 600_000 % 60) as u32;
    let seconds = (ticks % 600_000) as u32;
    let mut out = Vec::new();
    for (num, den) in [(degrees, 1), (minutes, 1), (seconds, 10_000)] {
        push_u32(&mut out, num, le);
        push_u32(&mut out, den, le);
    }
    out
}

// Keep original TIFF offsets intact. Camera maker notes, EXIF subdirectories and
// thumbnails can point into the original packet even from inside private tags.
type Entry = [u8; 12];

fn ifd(tiff: &[u8], start: usize, le: bool) -> Result<(Vec<Entry>, [u8; 4]), String> {
    let invalid = "Invalid JPEG EXIF directory";
    let count = u16_from(tiff.get(start..start + 2).ok_or(invalid)?, le) as usize;
    let end = start + 2 + count * 12;
    let entries = tiff
        .get(start + 2..end)
        .ok_or(invalid)?
        .chunks_exact(12)
        .map(|entry| entry.try_into().unwrap())
        .collect();
    let next = tiff.get(end..end + 4).ok_or(invalid)?.try_into().unwrap();
    Ok((entries, next))
}

fn entry(tag: u16, typ: u16, count: u32, value: [u8; 4], le: bool) -> Entry {
    let mut bytes = Vec::with_capacity(12);
    push_u16(&mut bytes, tag, le);
    push_u16(&mut bytes, typ, le);
    push_u32(&mut bytes, count, le);
    bytes.extend_from_slice(&value);
    bytes.try_into().unwrap()
}

fn append_ifd(tiff: &mut Vec<u8>, mut entries: Vec<Entry>, next: [u8; 4], le: bool) -> [u8; 4] {
    let offset = offset_bytes(tiff.len(), le);
    entries.sort_by_key(|e| u16_from(e, le));
    push_u16(tiff, entries.len() as u16, le);
    for entry in entries {
        tiff.extend_from_slice(&entry);
    }
    tiff.extend_from_slice(&next);
    offset
}

fn offset_bytes(offset: usize, le: bool) -> [u8; 4] {
    if le {
        (offset as u32).to_le_bytes()
    } else {
        (offset as u32).to_be_bytes()
    }
}

fn tiff_root(tiff: &[u8]) -> Result<(bool, usize), String> {
    let le = match tiff.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err("Invalid JPEG EXIF header".into()),
    };
    let root = u32_from(tiff.get(4..8).ok_or("Truncated JPEG EXIF header")?, le) as usize;
    if root < 8 {
        return Err("Invalid JPEG EXIF root".into());
    }
    Ok((le, root))
}

fn build_tiff(mut tiff: Vec<u8>, latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    let (le, root) = tiff_root(&tiff)?;
    let (mut entries, next) = ifd(&tiff, root, le)?;
    let pointer = entries.iter().position(|e| u16_from(e, le) == 0x8825);
    let (mut gps, gps_next) = match pointer {
        Some(i) => ifd(&tiff, u32_from(&entries[i][8..], le) as usize, le)?,
        None => (Vec::new(), [0; 4]),
    };

    let coordinates = [(1, latitude, b'N', b'S'), (3, longitude, b'E', b'W')];
    let mut additions = Vec::new();
    if !gps.iter().any(|e| u16_from(e, le) == 0) {
        additions.push(entry(0, 1, 4, [2, 3, 0, 0], le)); // GPSVersionID
    }
    for (tag, value, positive, negative) in coordinates {
        let reference = if value < 0.0 { negative } else { positive };
        let rational = dms_rationals(value, le);
        // Repeated edits overwrite existing values without growing the APP1 segment.
        let existing = gps.iter().find(|e| {
            u16_from(*e, le) == tag + 1 && u16_from(&e[2..], le) == 5 && u32_from(&e[4..], le) == 3
        });
        let offset = if let Some(e) = existing {
            let at = u32_from(&e[8..], le) as usize;
            tiff.get_mut(at..at + 24)
                .ok_or("Invalid JPEG GPS offset")?
                .copy_from_slice(&rational);
            at
        } else {
            if tiff.len() % 2 != 0 {
                tiff.push(0);
            }
            let at = tiff.len();
            tiff.extend_from_slice(&rational);
            at
        };
        additions.push(entry(tag, 2, 2, [reference, 0, 0, 0], le));
        additions.push(entry(tag + 1, 5, 3, offset_bytes(offset, le), le));
    }
    if let Some(i) = pointer {
        let start = u32_from(&entries[i][8..], le) as usize;
        if additions
            .iter()
            .all(|e| gps.iter().any(|old| old[..2] == e[..2]))
        {
            for e in additions {
                let index = gps.iter().position(|old| old[..2] == e[..2]).unwrap();
                let at = start + 2 + index * 12;
                tiff[at..at + 12].copy_from_slice(&e);
            }
            return Ok(tiff);
        }
    }
    gps.retain(|e| !(1..=4).contains(&u16_from(e, le)));
    gps.extend(additions);
    let gps_offset = append_ifd(&mut tiff, gps, gps_next, le);
    if let Some(i) = pointer {
        let at = root + 2 + i * 12 + 8;
        tiff[at..at + 4].copy_from_slice(&gps_offset);
    } else {
        if entries.is_empty() {
            // YCbCrPositioning for new EXIF.
            let centered = if le { [1, 0, 0, 0] } else { [0, 1, 0, 0] };
            entries.push(entry(0x0213, 3, 1, centered, le));
        }
        entries.push(entry(0x8825, 4, 1, gps_offset, le));
        let offset = append_ifd(&mut tiff, entries, next, le);
        tiff[4..8].copy_from_slice(&offset);
    }
    Ok(tiff)
}

const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

#[derive(Default)]
struct Packets {
    exif: Option<std::ops::Range<usize>>,
    xmp: Option<std::ops::Range<usize>>,
    insert: usize,
}

// Locate whole APP1 segments, never matching marker-like bytes in a thumbnail or scan.
fn packets(jpeg: &[u8]) -> Result<Packets, String> {
    let invalid = "Invalid JPEG header";
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return Err("Invalid JPEG signature".into());
    }
    let mut result = Packets {
        insert: 2,
        ..Default::default()
    };
    let mut index = 2;
    loop {
        if jpeg.get(index) != Some(&0xff) {
            return Err(invalid.into());
        }
        while jpeg.get(index + 1) == Some(&0xff) {
            index += 1;
        }
        let marker = *jpeg.get(index + 1).ok_or(invalid)?;
        match marker {
            0xda | 0xd9 => return Ok(result),
            0x01 | 0xd0..=0xd7 => {
                index += 2;
                continue;
            }
            0 | 0xd8 => return Err(invalid.into()),
            _ => {}
        }
        let length = u16_from(jpeg.get(index + 2..index + 4).ok_or(invalid)?, false) as usize;
        let end = index + 2 + length;
        let payload = jpeg.get(index + 4..end).ok_or(invalid)?;
        if marker == 0xe0 {
            result.insert = end;
        } else if marker == 0xe1 {
            if payload.starts_with(EXIF) {
                result.exif.get_or_insert(index..end);
                result.insert = end;
            } else if payload.starts_with(XMP) {
                result.xmp.get_or_insert(index..end);
            }
        }
        index = end;
    }
}

fn replace_app1(
    jpeg: &[u8],
    range: std::ops::Range<usize>,
    prefix: &[u8],
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let length = u16::try_from(2 + prefix.len() + data.len())
        .map_err(|_| "JPEG metadata is too large to update")?;
    let mut out = Vec::with_capacity(jpeg.len() - range.len() + 2 + length as usize);
    out.extend_from_slice(&jpeg[..range.start]);
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(prefix);
    out.extend_from_slice(data);
    out.extend_from_slice(&jpeg[range.end..]);
    Ok(out)
}

pub fn updated_jpeg(jpeg: &[u8], latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    let range = packets(jpeg)?.exif.unwrap_or(2..2);
    let tiff = if range.is_empty() {
        b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()
    } else {
        jpeg[range.start + 4 + EXIF.len()..range.end].to_vec()
    };
    let tiff = build_tiff(tiff, latitude, longitude)?;
    replace_app1(jpeg, range, EXIF, &tiff)
}

// The summary prefers Windows EXIF over XMP. Keep existing inline rating
// fields in sync without relocating the IFD, maker notes or thumbnails.
fn sync_exif_rating(tiff: &mut [u8], rating: u8) -> Result<(), String> {
    let (le, root) = tiff_root(tiff)?;
    let (entries, _) = ifd(tiff, root, le)?;
    for (i, field) in entries.iter().enumerate() {
        let value = match u16_from(field, le) {
            0x4746 => rating,
            0x4749 => [0, 1, 25, 50, 75, 99][rating as usize],
            _ => continue,
        };
        let width = match (u16_from(&field[2..], le), u32_from(&field[4..], le)) {
            (1, 1) => 1,
            (3, 1) => 2,
            (4, 1) => 4,
            _ => return Err("Unsupported JPEG EXIF rating format".into()),
        };
        let at = root + 2 + i * 12 + 8;
        tiff[at..at + width].fill(0);
        tiff[if le { at } else { at + width - 1 }] = value;
    }
    Ok(())
}

pub fn rated_jpeg(jpeg: &[u8], rating: u8) -> Result<Vec<u8>, String> {
    if rating > 5 {
        return Err("Rating must be between 0 and 5".into());
    }
    let header = packets(jpeg)?;
    if crate::metadata_codec::jpeg_sof_dimensions(jpeg).is_none() {
        return Err("Missing JPEG frame".into());
    }
    let range = header.xmp.unwrap_or(header.insert..header.insert);
    let xml = if range.is_empty() {
        EMPTY_XMP
    } else {
        std::str::from_utf8(&jpeg[range.start + 4 + XMP.len()..range.end])
            .map_err(|_| "Cannot update non-UTF-8 XMP")?
    };
    let updated = edit_xmp(xml, XmpEdit::Rating(rating))?;
    let mut out = replace_app1(jpeg, range, XMP, &updated)?;
    // The EXIF packet can follow an XMP packet that changed size.
    if let Some(exif) = packets(&out)?.exif {
        sync_exif_rating(&mut out[exif.start + 4 + EXIF.len()..exif.end], rating)?;
    }
    Ok(out)
}

fn xmp_coord(value: f64, positive: char, negative: char) -> String {
    let reference = if value < 0.0 { negative } else { positive };
    let degrees = value.abs().floor();
    let minutes = value.abs().fract() * 60.0;
    format!("{degrees},{minutes:.8}{reference}")
}

pub const EMPTY_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""/>
 </rdf:RDF>
</x:xmpmeta>"#;

enum XmpEdit {
    Position(f64, f64),
    Rating(u8),
}

impl XmpEdit {
    fn replaces(&self, name: &str) -> bool {
        match self {
            Self::Position(..) => matches!(
                name.rsplit(':').next().unwrap(),
                "GPSLatitude" | "GPSLongitude" | "GPSLatitudeRef" | "GPSLongitudeRef"
            ),
            Self::Rating(_) => matches!(name, "xmp:Rating" | "xap:Rating" | "Rating"),
        }
    }
}

pub fn updated_xmp(xml: &str, latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    edit_xmp(xml, XmpEdit::Position(latitude, longitude))
}

// XMP properties may be RDF attributes or child elements. Replace either form
// without dropping Lightroom edits, keywords, or unrelated namespaces.
fn edit_xmp(xml: &str, edit: XmpEdit) -> Result<Vec<u8>, String> {
    let namespace = match edit {
        XmpEdit::Position(..) => ("xmlns:exif", "http://ns.adobe.com/exif/1.0/"),
        XmpEdit::Rating(_) => ("xmlns:xmp", "http://ns.adobe.com/xap/1.0/"),
    };
    use quick_xml::{Reader, Writer, events::Event};
    let mut reader = Reader::from_str(if xml.trim().is_empty() {
        EMPTY_XMP
    } else {
        xml
    });
    let mut writer = Writer::new(Vec::new());
    let mut inserted = false;
    let mut depth = 0usize;
    let mut description_depth = None;
    let invalid = |err: quick_xml::Error| format!("Cannot update XMP: {err}");
    loop {
        let mut event = reader.read_event().map_err(invalid)?;
        let start = matches!(event, Event::Start(_));
        match &mut event {
            Event::Start(tag) | Event::Empty(tag)
                if edit.replaces(tag.name().as_ref())
                    && (matches!(edit, XmpEdit::Position(..))
                        || description_depth == Some(depth)) =>
            {
                if start {
                    reader.read_to_end(tag.name()).map_err(invalid)?;
                }
                continue;
            }
            Event::Start(tag) | Event::Empty(tag) => {
                let level = depth + 1;
                if start {
                    depth = level;
                }
                // A nested RDF description can rate another resource, such as a
                // region of the image. Keep those ratings untouched.
                if tag.local_name().as_ref() == "Description"
                    && (matches!(edit, XmpEdit::Position(..))
                        || *description_depth.get_or_insert(level) == level)
                {
                    let original = tag.clone();
                    tag.clear_attributes();
                    let mut has_namespace = false;
                    for attr in original.attributes() {
                        let mut attr = attr.map_err(|err| format!("Cannot update XMP: {err}"))?;
                        if edit.replaces(attr.key.as_ref()) {
                            continue;
                        }
                        has_namespace |= attr.key.as_ref() == namespace.0;
                        if attr.value.contains('"') {
                            attr.value = attr.value.replace('"', "&quot;").into();
                        }
                        tag.push_attribute(attr);
                    }
                    if !inserted {
                        if !has_namespace {
                            tag.push_attribute(namespace);
                        }
                        match edit {
                            XmpEdit::Rating(value) => {
                                tag.push_attribute(("xmp:Rating", value.to_string().as_str()))
                            }
                            XmpEdit::Position(latitude, longitude) => {
                                tag.push_attribute((
                                    "exif:GPSLatitude",
                                    xmp_coord(latitude, 'N', 'S').as_str(),
                                ));
                                tag.push_attribute((
                                    "exif:GPSLongitude",
                                    xmp_coord(longitude, 'E', 'W').as_str(),
                                ));
                            }
                        }
                        inserted = true;
                    }
                }
            }
            Event::End(_) => depth -= 1,
            Event::Eof => break,
            _ => {}
        }
        writer.write_event(event).map_err(|err| err.to_string())?;
    }
    if !inserted || depth != 0 {
        return Err("Cannot update XMP: missing or incomplete RDF description".into());
    }
    Ok(writer.into_inner())
}
