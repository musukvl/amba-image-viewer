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

pub fn save(photo: &Path, args: &Value) -> Result<Value, String> {
    let mut file = Sidecar::load(photo)?;
    if args["revision"].as_str() != Some(&file.revision) {
        return Err("Image or .amba file changed. Cancel and reopen Crop & Rotate.".into());
    }
    match args.get("recipe").ok_or("Missing recipe")? {
        Value::Null => {
            if file.doc.recipes.remove(&file.key).is_none() {
                return Ok(file.view());
            }
        }
        value => {
            let recipe = Recipe::parse(value.clone(), &file.source)?;
            let value = json!(recipe);
            if file.doc.recipes.get(&file.key) == Some(&value) {
                return Ok(file.view());
            }
            file.doc.recipes.insert(file.key, value);
        }
    }
    let yaml = serde_saphyr::to_string(&file.doc).map_err(|e| e.to_string())?;
    if yaml.len() > MAX_BYTES
        || serde_saphyr::from_str::<Document>(&yaml).as_ref().ok() != Some(&file.doc)
    {
        return Err("Cannot safely rewrite this .amba file".into());
    }
    photo_write::replace_file(&file.path, yaml.as_bytes(), file.original.as_deref())?;
    read(photo)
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
