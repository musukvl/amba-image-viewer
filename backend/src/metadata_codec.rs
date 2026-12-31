use image::ImageDecoder;
use quick_xml::{XmlVersion, events::Event};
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

// Keep qualified names, nested property paths, array positions and qualifiers.
// In particular, two languages or two history entries must not overwrite one another.
pub fn visit_packet(xml: &str, mut emit: impl FnMut(String, String)) -> Result<(), String> {
    #[derive(Default)]
    struct Node {
        path: String,
        text: String,
        children: usize,
        attributes: bool,
    }
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut stack = vec![Node::default()];
    let version = XmlVersion::Implicit1_0;
    loop {
        let depth = stack.len();
        let parent = stack.last_mut().unwrap();
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) => {
                parent.children += 1;
                let mut path = parent.path.clone();
                match tag.name().as_ref() {
                    "x:xmpmeta" | "rdf:RDF" | "rdf:Description" | "rdf:Seq" | "rdf:Alt"
                    | "rdf:Bag" => {}
                    "rdf:li" => path.push_str(&format!("[{}]", parent.children)),
                    name => {
                        if !path.is_empty() {
                            path.push('/');
                        }
                        path.push_str(name);
                    }
                }
                let mut node = Node {
                    path,
                    ..Node::default()
                };
                for attr in tag.attributes() {
                    let attr = attr.map_err(|e| e.to_string())?;
                    let key = attr.key.as_ref();
                    if key == "xmlns" || key.starts_with("xmlns:") {
                        continue;
                    }
                    let value = attr.normalized_value(version).map_err(|e| e.to_string())?;
                    let name = if node.path.is_empty() {
                        key.to_owned()
                    } else {
                        format!("{}/{}", node.path, key)
                    };
                    emit(name, value.into_owned());
                    node.attributes = true;
                }
                stack.push(node);
            }
            Event::Text(text) => parent.text.push_str(&text.xml_content(version)),
            Event::CData(text) => parent.text.push_str(&text.xml_content(version)),
            Event::GeneralRef(reference) => {
                parent.text.push_str(&decode_xml_ref(reference.as_ref()));
            }
            Event::End(_) => {
                if stack.len() == 1 {
                    return Err("Unexpected closing tag in XMP".into());
                }
                let node = stack.pop().unwrap();
                let text = node.text.trim();
                if !node.path.is_empty()
                    && (!text.is_empty() || (node.children == 0 && !node.attributes))
                {
                    emit(node.path, text.to_owned());
                }
            }
            Event::Eof if depth == 1 && parent.children > 0 => return Ok(()),
            Event::Eof => return Err("Incomplete XMP document".into()),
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

#[derive(Default)]
pub struct XmpSummary {
    pub title: Option<String>,
    pub description: Option<String>,
    pub rating: Option<String>,
    pub label: Option<String>,
    pub keywords: Vec<String>,
    capture: std::collections::HashMap<String, String>,
}

impl XmpSummary {
    pub fn field(&self, names: &[&str]) -> Option<&str> {
        names
            .iter()
            .find_map(|name| self.capture.get(*name).map(String::as_str))
    }

    pub fn position(&self) -> Option<(f64, f64)> {
        let coord = |tag, reference| {
            let raw = self.field(&[tag])?;
            let value = parse_xmp_coord(raw)?;
            let direction = self.field(&[reference]).unwrap_or(raw).chars().last()?;
            Some(if matches!(direction, 'S' | 's' | 'W' | 'w') {
                -value.abs()
            } else {
                value
            })
        };
        let lat = coord("GPSLatitude", "GPSLatitudeRef")?;
        let lon = coord("GPSLongitude", "GPSLongitudeRef")?;
        (lat.abs() <= 90. && lon.abs() <= 180.).then_some((lat, lon))
    }
}

pub fn parse_xmp(xml: &str) -> Result<XmpSummary, String> {
    let mut result = XmpSummary::default();
    visit_packet(xml, |path, value| {
        let value = value.trim();
        if value.is_empty() || path.contains("]/") {
            return;
        }
        // Use the first list item for scalar fields such as exif:ISOSpeedRatings.
        let key = path.rsplit(['/', ':']).next().unwrap_or_default();
        let name = key.split('[').next().unwrap_or_default();
        let slot = match name {
            "title" => &mut result.title,
            "description" => &mut result.description,
            "Rating" => &mut result.rating,
            "Label" => &mut result.label,
            "subject" => {
                result.keywords.push(value.into());
                return;
            }
            "creator"
            | "rights"
            | "Make"
            | "Model"
            | "Lens"
            | "LensModel"
            | "DateTimeOriginal"
            | "CreateDate"
            | "ExposureTime"
            | "FNumber"
            | "FocalLength"
            | "ISOSpeedRatings"
            | "PhotographicSensitivity"
            | "ISO"
            | "GPSLatitude"
            | "GPSLongitude"
            | "GPSLatitudeRef"
            | "GPSLongitudeRef"
            | "GPSAltitude"
            | "GPSAltitudeRef" => {
                result
                    .capture
                    .entry(name.into())
                    .or_insert_with(|| value.into());
                return;
            }
            _ => return,
        };
        slot.get_or_insert_with(|| value.into());
    })
    .map_err(|error| format!("XMP could not be read: {error}"))?;
    Ok(result)
}

pub fn xmp_number(raw: &str) -> Option<f64> {
    let value = match raw.split_once('/') {
        Some((num, den)) => num.trim().parse::<f64>().ok()? / den.trim().parse::<f64>().ok()?,
        None => raw.parse().ok()?,
    };
    value.is_finite().then_some(value)
}

pub fn extract_xmp_packet(bytes: &[u8]) -> Option<String> {
    // A standard JPEG APP1 packet can omit the x:xmpmeta wrapper.
    let prefix = b"http://ns.adobe.com/xap/1.0/\0";
    if let Some(pos) = memchr::memmem::find(bytes, prefix)
        .filter(|&i| i >= 4 && bytes[i - 4..i - 2] == [0xff, 0xe1])
    {
        let len = u16::from_be_bytes([bytes[pos - 2], bytes[pos - 1]]) as usize;
        if let Some(packet) = bytes.get(pos + prefix.len()..pos - 2 + len) {
            return Some(String::from_utf8_lossy(packet).into_owned());
        }
    }
    let start = memchr::memmem::find(bytes, b"<x:xmpmeta")?;
    let close = b"</x:xmpmeta>";
    let end = start + memchr::memmem::find(&bytes[start..], close)? + close.len();
    Some(String::from_utf8_lossy(&bytes[start..end]).into_owned())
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
