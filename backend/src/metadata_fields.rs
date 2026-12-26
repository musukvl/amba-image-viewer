//! Full inspector data is separate from the lightweight summary used by the gallery.
use crate::{folders, metadata_codec, photo_io, photoshot, thumbnails};
use exif::{Context, Reader, Value};
use quick_xml::{XmlVersion, events::Event};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Serialize)]
struct Field {
    name: String,
    value: String,
}

#[derive(Serialize)]
pub struct Group {
    pub source: String,
    kind: &'static str,
    fields: Vec<Field>,
    warnings: Vec<String>,
}

impl Group {
    fn new(path: &Path, kind: &'static str) -> Self {
        Self {
            source: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind,
            fields: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn push(&mut self, name: String, value: String) {
        self.fields.push(Field { name, value });
    }

    fn packet(&mut self, bytes: &[u8]) {
        let xml = String::from_utf8_lossy(bytes);
        let xml = xml.trim_matches(['\0', '\u{feff}']).trim();
        if let Err(error) = parse_packet(xml, self) {
            self.warnings.push(error);
            self.push("Raw XMP".into(), xml.into());
        }
    }
}

// Keep qualified names, nested property paths, array positions and qualifiers.
// In particular, two languages or two history entries must not overwrite one another.
fn parse_packet(xml: &str, group: &mut Group) -> Result<(), String> {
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
                    group.push(name, value.into_owned());
                    node.attributes = true;
                }
                stack.push(node);
            }
            Event::Text(text) => parent.text.push_str(&text.xml_content(version)),
            Event::CData(text) => parent.text.push_str(&text.xml_content(version)),
            Event::GeneralRef(reference) => {
                parent
                    .text
                    .push_str(&metadata_codec::decode_xml_ref(reference.as_ref()));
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
                    group.push(node.path, text.to_owned());
                }
            }
            Event::Eof if depth == 1 && parent.children > 0 => return Ok(()),
            Event::Eof => return Err("Incomplete XMP document".into()),
            _ => {}
        }
    }
}

fn collect_exif(data: Vec<u8>, tags: &mut Group, xmp: &mut Group) {
    let exif = match Reader::new().continue_on_error(true).read_raw(data) {
        Ok(exif) => exif,
        Err(exif::Error::PartialResult(partial)) => {
            let (exif, warnings) = partial.into_inner();
            tags.warnings
                .extend(warnings.iter().map(ToString::to_string));
            exif
        }
        Err(error) => {
            tags.warnings.push(error.to_string());
            return;
        }
    };
    for field in exif.fields() {
        let tag = field.tag;
        if tag.context() == Context::Tiff && tag.number() == 700 {
            if let Value::Byte(bytes) | Value::Undefined(bytes, _) = &field.value {
                xmp.packet(bytes);
                tags.push(
                    "XMLPacket".into(),
                    format!("{} bytes · see XMP", bytes.len()),
                );
                continue;
            }
        }
        let mut name = if tag.description().is_some() {
            tag.to_string()
        } else {
            format!("{:?} 0x{:04X}", tag.context(), tag.number())
        };
        if field.ifd_num != exif::In::PRIMARY {
            name.push_str(&format!(" ({})", field.ifd_num));
        }
        let value = field.display_value().with_unit(&exif).to_string();
        tags.push(name, value.trim_matches('"').to_owned());
    }
}

fn jpeg(path: &Path, tags: &mut Group, xmp: &mut Group) -> Result<(), String> {
    // Extended XMP APP1 segments can arrive out of order. Assemble only bytes
    // actually present in the file, never allocate from a declared packet size.
    let mut extensions = BTreeMap::<_, Vec<_>>::new();
    for segment in thumbnails::jpeg_app1_segments(path)? {
        if let Some(tiff) = segment.strip_prefix(b"Exif\0\0") {
            collect_exif(tiff.to_vec(), tags, xmp);
        } else if let Some(packet) = segment.strip_prefix(b"http://ns.adobe.com/xap/1.0/\0") {
            xmp.packet(packet);
        } else if let Some(part) = segment.strip_prefix(b"http://ns.adobe.com/xmp/extension/\0") {
            if part.len() < 40 {
                xmp.warnings.push("Truncated extended XMP segment".into());
                continue;
            }
            let size = u32::from_be_bytes(part[32..36].try_into().unwrap()) as usize;
            let offset = u32::from_be_bytes(part[36..40].try_into().unwrap()) as usize;
            extensions
                .entry((part[..32].to_vec(), size))
                .or_default()
                .push((offset, part[40..].to_vec()));
        } else if let Some(packet) = metadata_codec::extract_xmp_packet(&segment) {
            xmp.packet(packet.as_bytes());
        }
    }
    for ((_, size), mut parts) in extensions {
        parts.sort_by_key(|(offset, _)| *offset);
        let mut packet = Vec::new();
        for (offset, bytes) in parts {
            if offset != packet.len() {
                break;
            }
            packet.extend(bytes);
        }
        if packet.len() == size {
            xmp.packet(&packet);
        } else {
            xmp.warnings.push("Incomplete extended XMP packet".into());
        }
    }
    Ok(())
}

fn raw(path: &Path, tags: &mut Group, xmp: &mut Group) -> Result<(), String> {
    const PREFIX: usize = 1024 * 1024;
    let bytes = photo_io::prefix(path, PREFIX).map_err(|e| e.to_string())?;
    let at_limit = bytes.len() == PREFIX;
    let fallback = metadata_codec::extract_xmp_packet(&bytes);
    collect_exif(bytes, tags, xmp);
    if at_limit && !tags.warnings.is_empty() {
        // A TIFF value or directory can live after the initial header.
        let full = photo_io::bytes(path).map_err(|e| e.to_string())?;
        *tags = Group::new(path, "EXIF");
        *xmp = Group::new(path, "XMP");
        collect_exif(full, tags, xmp);
    }
    if xmp.fields.is_empty()
        && let Some(xml) = fallback
    {
        xmp.packet(xml.as_bytes());
    }
    Ok(())
}

pub fn read(path: &Path) -> Vec<Group> {
    let mut images = Vec::new();
    let mut sidecars = Vec::new();
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xmp"))
    {
        sidecars.push(path.to_owned());
    } else if photoshot::is_arw_path(path) || folders::is_jpeg_path(path) {
        images.push(path.to_owned());
        if let Some(shot) = photoshot::shot_for_path(path) {
            if photoshot::is_arw_path(path) {
                images.extend(shot.jpegs.iter().map(|m| m.path.clone()));
            }
            if !shot.is_rendering(path) {
                sidecars.extend(shot.sidecars.into_iter().map(|m| m.path));
            }
        }
    }
    let mut groups = Vec::new();
    for image in images {
        let mut tags = Group::new(&image, "EXIF");
        let mut xmp = Group::new(&image, "XMP");
        let result = if photoshot::is_arw_path(&image) {
            raw(&image, &mut tags, &mut xmp)
        } else {
            if let Some(file) = folders::find_sidecar(&image)
                && !sidecars.contains(&file)
            {
                sidecars.push(file);
            }
            jpeg(&image, &mut tags, &mut xmp)
        };
        if let Err(error) = result {
            tags.warnings.push(error);
        }
        groups.extend([tags, xmp]);
    }
    for sidecar in sidecars {
        let mut group = Group::new(&sidecar, "XMP");
        match photo_io::bytes(&sidecar) {
            Ok(bytes) => group.packet(&bytes),
            Err(error) => group.warnings.push(error.to_string()),
        }
        groups.push(group);
    }
    groups.retain(|group| !group.fields.is_empty() || !group.warnings.is_empty());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn app1(jpeg: &mut Vec<u8>, data: &[u8]) {
        jpeg.extend([0xff, 0xe1]);
        jpeg.extend(((data.len() + 2) as u16).to_be_bytes());
        jpeg.extend(data);
    }

    fn has(group: &Group, name: &str, value: &str) -> bool {
        group
            .fields
            .iter()
            .any(|f| f.name == name && f.value == value)
    }

    #[test]
    fn preserves_qualifiers_repeated_values_and_nested_xmp() {
        let mut group = Group::new(Path::new("x.xmp"), "XMP");
        group.packet(
            br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF>
          <rdf:Description custom:Flag="A &amp; B" xmp:Rating="0">
            <dc:title><rdf:Alt><rdf:li xml:lang="en">A &amp; B</rdf:li>
              <rdf:li xml:lang="fr"><![CDATA[C < D]]></rdf:li></rdf:Alt></dc:title>
            <xmpMM:History><rdf:Seq><rdf:li stEvt:action="saved"/></rdf:Seq></xmpMM:History>
            <custom:Empty/>
          </rdf:Description></rdf:RDF></x:xmpmeta>"#,
        );
        assert!(group.warnings.is_empty(), "{:?}", group.warnings);
        assert!(has(&group, "custom:Flag", "A & B"));
        assert!(has(&group, "xmp:Rating", "0"));
        assert!(has(&group, "dc:title[1]", "A & B"));
        assert!(has(&group, "dc:title[2]", "C < D"));
        assert!(has(&group, "dc:title[2]/xml:lang", "fr"));
        assert!(has(&group, "xmpMM:History[1]/stEvt:action", "saved"));
        assert!(has(&group, "custom:Empty", ""));
    }

    #[test]
    fn jpeg_keeps_embedded_sidecar_and_extended_packets_separate() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        let mut bytes = vec![0xff, 0xd8];
        app1(
            &mut bytes,
            b"http://ns.adobe.com/xap/1.0/\0<rdf:Description xmp:Rating='1'/>",
        );
        let xml = b"<rdf:Description custom:Extra='extended'/>";
        for (offset, chunk) in [(12u32, &xml[12..]), (0, &xml[..12])] {
            let mut segment = b"http://ns.adobe.com/xmp/extension/\0".to_vec();
            segment.extend([b'0'; 32]);
            segment.extend((xml.len() as u32).to_be_bytes());
            segment.extend(offset.to_be_bytes());
            segment.extend(chunk);
            app1(&mut bytes, &segment);
        }
        bytes.extend([0xff, 0xd9]);
        fs::write(
            &file,
            crate::gps_codec::updated_jpeg(&bytes, 12., -42.).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.path().join("photo.xmp"),
            "<rdf:Description xmp:Rating='5'/>",
        )
        .unwrap();
        let groups = read(&file);
        assert_eq!(groups.len(), 3);
        assert!(groups[0].fields.iter().any(|f| f.name == "GPSLongitudeRef"));
        assert!(has(&groups[1], "xmp:Rating", "1"));
        assert!(has(&groups[1], "custom:Extra", "extended"));
        assert_eq!(groups[2].source, "photo.xmp");
        assert!(has(&groups[2], "xmp:Rating", "5"));
    }

    #[test]
    fn raw_lists_unknown_tags_and_the_embedded_xml_packet() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("raw.ARW");
        let xml = b"<rdf:Description custom:Tool='Studio'/>";
        let mut bytes = b"II*\0\x08\0\0\0\x02\0".to_vec();
        bytes.extend([0xbc, 0x02, 1, 0]);
        bytes.extend((xml.len() as u32).to_le_bytes());
        bytes.extend(38u32.to_le_bytes());
        bytes.extend([0xde, 0xfa, 3, 0, 1, 0, 0, 0, 42, 0, 0, 0]);
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(xml);
        fs::write(&file, bytes).unwrap();
        let groups = read(&file);
        assert!(has(&groups[0], "Tiff 0xFADE", "42"));
        assert!(has(&groups[1], "custom:Tool", "Studio"));
    }

    #[test]
    fn malformed_xmp_keeps_the_original_packet_and_readable_fields() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.xmp");
        let xml = "<rdf:Description xmp:Rating='2'><bad>";
        fs::write(&file, xml).unwrap();
        let groups = read(&file);
        assert!(!groups[0].warnings.is_empty());
        assert!(has(&groups[0], "xmp:Rating", "2"));
        assert!(has(&groups[0], "Raw XMP", xml));
    }
}
