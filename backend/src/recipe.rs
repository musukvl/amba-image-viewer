//! Per-source viewer recipes in the capture's shared YAML sidecar.
use crate::{folders, outcome, photo_io, photo_write, photoshot};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    // Preserve named recipes even if their steps are unrelated to the viewer.
    recipes: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    source: String,
    size: [u32; 2],
    steps: (Rotate, Crop),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rotate {
    op: String,
    degrees: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Crop {
    op: String,
    aspect_ratio: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Recipe {
    fn parse(value: Value, source: &str) -> Result<Self, String> {
        let recipe: Self = serde_json::from_value(value)
            .map_err(|e| format!("Unsupported .amba viewer recipe: {e}"))?;
        let (rotate, crop) = &recipe.steps;
        let [w, h] = recipe.size.map(f64::from);
        if recipe.source != source
            || rotate.op != "rotate"
            || crop.op != "crop"
            || !(0.0..360.0).contains(&rotate.degrees)
            || w == 0.
            || h == 0.
            || crop.width < 1e-4
            || crop.height < 1e-4
            || !matches!(
                crop.aspect_ratio.as_str(),
                "free" | "original" | "1:1" | "3:2" | "2:3" | "4:3" | "3:4" | "16:9" | "9:16"
            )
        {
            return Err("Invalid .amba crop settings".into());
        }
        // Crop coordinates are in the rotated bounding box. Map the four
        // corners back to the upright image to exclude transparent wedges.
        let (sin, cos) = rotate.degrees.to_radians().sin_cos();
        let cx = (w * cos.abs() + h * sin.abs()) / 2.;
        let cy = (w * sin.abs() + h * cos.abs()) / 2.;
        for x in [crop.x - cx, crop.x + crop.width - cx] {
            for y in [crop.y - cy, crop.y + crop.height - cy] {
                if (x * cos + y * sin).abs() > w / 2. + 1e-5
                    || (y * cos - x * sin).abs() > h / 2. + 1e-5
                {
                    return Err("The .amba crop extends outside the image".into());
                }
            }
        }
        Ok(recipe)
    }
}

struct Sidecar {
    path: PathBuf,
    source: String,
    key: String,
    revision: String,
    original: Option<Vec<u8>>,
    doc: Document,
}

impl Sidecar {
    fn load(photo: &Path) -> Result<Self, String> {
        if !(folders::is_image_path(photo) || photoshot::is_arw_path(photo)) || !photo.is_file() {
            return Err("The source image is unavailable".into());
        }
        let base = photoshot::capture(photo);
        let mut name = base.to_owned();
        name.push(".amba");
        let path = photo.with_file_name(name);
        let source = photo.file_name().unwrap().as_encoded_bytes();
        let source = std::str::from_utf8(
            source
                .get(base.as_encoded_bytes().len() + 1..)
                .ok_or("Missing image suffix")?,
        )
        .map_err(|_| "Invalid image suffix")?
        .to_owned();
        let key = format!("viewer.{source}");
        let original = match fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() => return Err("The .amba path is a link or directory".into()),
            Ok(_) => Some(photo_io::prefix(&path, MAX_BYTES + 1).map_err(|e| e.to_string())?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let doc = if let Some(bytes) = &original {
            if bytes.len() > MAX_BYTES {
                return Err("The .amba file exceeds 1 MiB".into());
            }
            let doc: Document =
                serde_saphyr::from_slice(bytes).map_err(|e| format!("Cannot read .amba: {e}"))?;
            if doc.version != 1 {
                return Err(format!("Unsupported .amba version {}", doc.version));
            }
            if let Some(value) = doc.recipes.get(&key) {
                Recipe::parse(value.clone(), &source)?;
            }
            doc
        } else {
            Document {
                version: 1,
                recipes: BTreeMap::new(),
            }
        };
        let revision = format!(
            "{}:{:02x?}",
            outcome::revision(photo),
            Sha256::digest(original.as_deref().unwrap_or_default())
        );
        Ok(Self {
            path,
            source,
            key,
            revision,
            original,
            doc,
        })
    }

    fn view(&self) -> Value {
        json!({"source":self.source, "revision":self.revision, "recipe":self.doc.recipes.get(&self.key)})
    }
}

pub fn read(photo: &Path) -> Result<Value, String> {
    Ok(Sidecar::load(photo)?.view())
}

// The renderer supplies pixels. Only the backend chooses a destination,
// including for processed JPEGs such as DSC01260.ARW.jpg.
fn crop_path(photo: &Path) -> PathBuf {
    let mut name = photoshot::capture(photo).to_owned();
    name.push(".crop.jpg");
    photo.with_file_name(name)
}

fn decode_export(encoded: &Value, recipe: &Recipe) -> Result<Vec<u8>, String> {
    use base64::prelude::*;
    let text = encoded.as_str().ok_or("Missing JPEG data")?;
    let bytes = BASE64_STANDARD
        .decode(text)
        .map_err(|_| "Invalid JPEG data")?;
    let crop = &recipe.steps.1;
    let dimensions =
        image::ImageReader::with_format(io::Cursor::new(&bytes), image::ImageFormat::Jpeg)
            .into_dimensions()
            .map_err(|_| "Cannot read rendered JPEG")?;
    if dimensions != (crop.width.round() as u32, crop.height.round() as u32)
        || !bytes.ends_with(&[0xff, 0xd9])
    {
        return Err("Rendered JPEG does not match the crop".into());
    }
    Ok(bytes)
}

pub fn save(photo: &Path, args: &Value) -> Result<Value, String> {
    let mut file = Sidecar::load(photo)?;
    if args["revision"].as_str() != Some(&file.revision) {
        return Err("Image or .amba file changed. Cancel and reopen Crop & Rotate.".into());
    }
    let recipe = match args.get("recipe").ok_or("Missing recipe")? {
        Value::Null => None,
        value => Some(Recipe::parse(value.clone(), &file.source)?),
    };

    let output = crop_path(photo);
    let name = output.file_name().unwrap().to_string_lossy();
    let mut previous = None;
    let jpeg = if let Some(data) = args.get("jpeg") {
        let recipe = recipe.as_ref().ok_or("Make an edit before saving a JPEG")?;
        match fs::symlink_metadata(&output) {
            Ok(meta) => {
                if !meta.is_file()
                    || meta.permissions().readonly()
                    || !crate::storage::can_replace(&output)
                {
                    return Err(format!(
                        "Cannot replace {name}. Check file permissions or links."
                    ));
                }
                // A source symlink can resolve to its own proposed output.
                if photo.is_symlink()
                    && fs::canonicalize(photo).map_err(|e| e.to_string())?
                        == fs::canonicalize(&output).map_err(|e| e.to_string())?
                {
                    return Err("The JPEG destination is the source image".into());
                }
                let revision = outcome::revision(&output);
                if args.get("replace").is_none() {
                    return Ok(json!({"conflict": {"name": name, "revision": revision}}));
                }
                if args["replace"] != revision {
                    return Err(format!("{name} changed. Review it and try again."));
                }
                previous = Some(photo_io::bytes(&output).map_err(|e| e.to_string())?);
                if outcome::revision(&output) != revision {
                    return Err(format!("{name} changed during save."));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound && args.get("replace").is_none() => {}
            Err(e) => return Err(format!("Cannot check {name}: {e}")),
        }
        Some(decode_export(data, recipe)?)
    } else {
        None
    };

    let value = recipe.map(|r| json!(r));
    let changed = file.doc.recipes.get(&file.key) != value.as_ref();
    if changed {
        if let Some(value) = value {
            file.doc.recipes.insert(file.key.clone(), value);
        } else {
            file.doc.recipes.remove(&file.key);
        }
        let yaml = serde_saphyr::to_string(&file.doc).map_err(|e| e.to_string())?;
        if yaml.len() > MAX_BYTES
            || serde_saphyr::from_str::<Document>(&yaml).as_ref().ok() != Some(&file.doc)
        {
            return Err("Cannot safely rewrite this .amba file".into());
        }
        photo_write::replace_file(&file.path, yaml.as_bytes(), file.original.as_deref())?;
    }

    // Keep the new sidecar revision available for a retry if only the JPEG
    // publication fails (e.g. another file appeared after the initial check).
    let mut view = if changed { read(photo)? } else { file.view() };
    if let Some(bytes) = jpeg {
        match photo_write::replace_file(&output, &bytes, previous.as_deref()) {
            Ok(()) => view["exported"] = json!(name),
            Err(err) => {
                view["exportError"] = json!(format!("Recipe saved. Could not save {name}: {err}"))
            }
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(photo: &Path) -> Value {
        let view = read(photo).unwrap();
        json!({"revision":view["revision"],"recipe":{"source":view["source"],"size":[640,360],"steps":[
            {"op":"rotate","degrees":90.0},
            {"op":"crop","aspectRatio":"1:1","x":0.0,"y":12.5,"width":360.0,"height":360.0}
        ]}})
    }

    #[test]
    fn siblings_do_not_inherit_or_overwrite_each_others_crops() {
        let (_temp, dir) = crate::test_dir();
        let file = dir.join("A.amba");
        let images = ["A.ARW", "A.JPG", "A.ARW.jpg"].map(|name| dir.join(name));
        for image in &images {
            fs::write(image, "photo").unwrap();
        }
        fs::write(dir.join("A.xmp"), "external").unwrap();
        assert!(read(&images[0]).unwrap()["recipe"].is_null());
        assert!(!file.exists());
        fs::write(
            &file,
            "version: 1\nrecipes:\n  web: {source: JPG, steps: [{op: resize, longEdge: 800}]}\n",
        )
        .unwrap();
        for image in &images {
            let args = apply(image);
            assert!(read(image).unwrap()["recipe"].is_null());
            assert_eq!(save(image, &args).unwrap()["recipe"], args["recipe"]);
            assert!(save(image, &args).is_err());
        }
        let mut reset = apply(&images[1]);
        reset["recipe"] = Value::Null;
        save(&images[1], &reset).unwrap();
        let doc = Sidecar::load(&images[0]).unwrap().doc;
        assert_eq!(doc.recipes.len(), 3);
        assert!(doc.recipes.contains_key("viewer.ARW.jpg"));
        assert_eq!(doc.recipes["web"]["steps"][0]["longEdge"], 800);
        assert!(read(&images[1]).unwrap()["recipe"].is_null());
        for image in &images {
            assert_eq!(fs::read(image).unwrap(), b"photo");
        }
        assert_eq!(fs::read(dir.join("A.xmp")).unwrap(), b"external");
    }

    #[test]
    fn export_uses_capture_stem_and_only_replaces_the_confirmed_revision() {
        use base64::prelude::*;
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("DSC01260.ARW.jpg");
        let target = dir.join("DSC01260.crop.jpg");
        for name in ["DSC01260.ARW", "DSC01260.JPG", "DSC01260.ARW.jpg"] {
            assert_eq!(crop_path(&dir.join(name)), target);
        }
        assert_eq!(crop_path(&target), dir.join("DSC01260.crop.crop.jpg"));
        let original = include_bytes!("../../scripts/fixtures/alpha.jpg");
        fs::write(&photo, original).unwrap();
        let mut args = apply(&photo);
        args["jpeg"] = json!(BASE64_STANDARD.encode(original));
        // A 640x360 JPEG cannot represent the requested square.
        assert!(save(&photo, &args).is_err());
        assert!(!target.exists());
        assert!(!dir.join("DSC01260.amba").exists());

        let mut jpeg = vec![];
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(360, 360))
            .unwrap();
        args["jpeg"] = json!(BASE64_STANDARD.encode(&jpeg));
        let result = save(&photo, &args).unwrap();
        assert_eq!(result["exported"], "DSC01260.crop.jpg");
        assert_eq!(fs::read(&target).unwrap(), jpeg);
        args["revision"] = result["revision"].clone();
        let conflict = save(&photo, &args).unwrap();
        assert_eq!(conflict["conflict"]["name"], "DSC01260.crop.jpg");
        args["replace"] = conflict["conflict"]["revision"].clone();
        fs::write(&target, b"changed").unwrap();
        assert!(save(&photo, &args).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"changed");
        args["replace"] = json!(outcome::revision(&target));
        save(&photo, &args).unwrap();
        assert_eq!(fs::read(&target).unwrap(), jpeg);
        assert_eq!(fs::read(&photo).unwrap(), original);
    }

    #[cfg(unix)]
    #[test]
    fn export_cannot_replace_the_source_through_a_link() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.JPG");
        let target = dir.join("A.crop.jpg");
        fs::write(&target, b"source").unwrap();
        std::os::unix::fs::symlink(&target, &photo).unwrap();
        let mut args = apply(&photo);
        args["jpeg"] = json!("invalid");
        assert!(save(&photo, &args).unwrap_err().contains("source image"));
        assert_eq!(fs::read(&target).unwrap(), b"source");
        assert!(!dir.join("A.amba").exists());
    }

    #[test]
    fn rejects_stale_invalid_and_unsupported_edits() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.edit.jpg");
        let file = dir.join("A.edit.amba");
        fs::write(&photo, "original").unwrap();
        let args = apply(&photo);
        let mut invalid = args.clone();
        invalid["recipe"]["steps"][1]["x"] = json!(10.0);
        assert!(save(&photo, &invalid).is_err());
        fs::write(&photo, "replaced").unwrap();
        assert!(save(&photo, &args).is_err());
        assert!(!file.exists());
        for data in [
            "version: 8\nrecipes: {}",
            "recipes: [",
            "version: 1\nrecipes: {}\nrecipes: {}",
            "version: 1\nrecipes: {viewer.jpg: {unknown: true}}",
        ] {
            fs::write(&file, data).unwrap();
            assert!(read(&photo).is_err());
            assert!(save(&photo, &args).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), data);
        }
    }
}
