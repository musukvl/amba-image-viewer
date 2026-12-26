use image::ImageDecoder;
use std::io::Cursor;
pub fn jpeg_sof_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    jpeg_sof_frame(bytes).map(|(_depth, width, height)| (width, height))
}

pub fn jpeg_sof_bit_depth(bytes: &[u8]) -> Option<u32> {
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
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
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

pub fn decoder_bit_depth(bytes: &[u8]) -> Option<u32> {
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

pub(crate) fn decode_xml_ref(reference: &str) -> String {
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
        description.get_or_insert_with(String::new).push_str(value);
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

pub fn parse_xmp(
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

pub fn extract_xmp_packet(bytes: &[u8]) -> Option<String> {
    let start = memchr::memmem::find(bytes, b"<x:xmpmeta")?;
    let close = b"</x:xmpmeta>";
    let end = start + memchr::memmem::find(&bytes[start..], close)? + close.len();
    Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
}

pub fn xml_attr_or_text(xml: &str, name: &str) -> Option<String> {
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

pub fn xmp_gps_coord(xml: &str, tag: &str, reftag: &str) -> Option<f64> {
    let raw = xml_attr_or_text(xml, tag)?;
    let mut coord = parse_xmp_coord(&raw)?;
    if let Some(reference) =
        xml_attr_or_text(xml, reftag).or_else(|| raw.chars().last().map(|value| value.to_string()))
    {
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
    let seconds = parts
        .get(2)
        .and_then(|part| part.parse::<f64>().ok())
        .unwrap_or(0.0);
    Some(degrees + minutes / 60.0 + seconds / 3600.0)
}
