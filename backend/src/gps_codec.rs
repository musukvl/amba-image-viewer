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

fn build_tiff(mut tiff: Vec<u8>, latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    let le = match tiff.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err("Invalid JPEG EXIF header".into()),
    };
    let root = u32_from(tiff.get(4..8).ok_or("Truncated JPEG EXIF header")?, le) as usize;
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

pub fn updated_jpeg(jpeg: &[u8], latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err("Invalid JPEG signature".into());
    }
    let (tiff, replace) = match find_exif_app1(jpeg) {
        Some((start, length, tiff)) => (tiff, Some((start, length))),
        None => (b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec(), None),
    };
    let tiff = build_tiff(tiff, latitude, longitude)?;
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

fn gps_field(name: &str) -> bool {
    matches!(
        name,
        "GPSLatitude" | "GPSLongitude" | "GPSLatitudeRef" | "GPSLongitudeRef"
    )
}

// XMP properties may be RDF attributes or child elements. Replace either form
// without dropping Lightroom edits, keywords, ratings, or unrelated namespaces.
pub fn updated_xmp(xml: &str, latitude: f64, longitude: f64) -> Result<Vec<u8>, String> {
    use quick_xml::{Reader, Writer, events::Event};
    let mut reader = Reader::from_str(if xml.trim().is_empty() {
        EMPTY_XMP
    } else {
        xml
    });
    let mut writer = Writer::new(Vec::new());
    let mut inserted = false;
    let mut depth = 0usize;
    let invalid = |err: quick_xml::Error| format!("Cannot update XMP: {err}");
    loop {
        let mut event = reader.read_event().map_err(invalid)?;
        let start = matches!(event, Event::Start(_));
        match &mut event {
            Event::Start(tag) | Event::Empty(tag) if gps_field(tag.local_name().as_ref()) => {
                if start {
                    reader.read_to_end(tag.name()).map_err(invalid)?;
                }
                continue;
            }
            Event::Start(tag) | Event::Empty(tag) => {
                if start {
                    depth += 1;
                }
                if tag.local_name().as_ref() == "Description" {
                    let original = tag.clone();
                    tag.clear_attributes();
                    let mut has_exif = false;
                    for attr in original.attributes() {
                        let mut attr = attr.map_err(|err| format!("Cannot update XMP: {err}"))?;
                        if gps_field(attr.key.local_name().as_ref()) {
                            continue;
                        }
                        has_exif |= attr.key.as_ref() == "xmlns:exif";
                        if attr.value.contains('"') {
                            attr.value = attr.value.replace('"', "&quot;").into();
                        }
                        tag.push_attribute(attr);
                    }
                    if !inserted {
                        if !has_exif {
                            tag.push_attribute(("xmlns:exif", "http://ns.adobe.com/exif/1.0/"));
                        }
                        tag.push_attribute((
                            "exif:GPSLatitude",
                            xmp_coord(latitude, 'N', 'S').as_str(),
                        ));
                        tag.push_attribute((
                            "exif:GPSLongitude",
                            xmp_coord(longitude, 'E', 'W').as_str(),
                        ));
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
