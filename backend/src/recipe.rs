//! A JPEG and its YAML recipe share a stem. Reading an image never applies a recipe.
use crate::{folders, outcome, photo_io, photo_write, photoshot};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
};

const CROP_OUTPUT: &str = "crop.jpg";
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    // Preserve named recipes even if their steps are unrelated to cropping.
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
    fn parse(value: Value) -> Result<Self, String> {
        let recipe: Self = serde_json::from_value(value)
            .map_err(|e| format!("Unsupported .amba crop recipe: {e}"))?;
        let (rotate, crop) = &recipe.steps;
        let [w, h] = recipe.size.map(f64::from);
        if recipe.source.is_empty()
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
    base: OsString,
    path: PathBuf,
    source_path: PathBuf,
    output: PathBuf,
    key: String,
    source: String,
    recipe: Option<Recipe>,
    revision: String,
    original: Option<Vec<u8>>,
    doc: Document,
}

fn read_document(path: &Path) -> Result<Option<(Vec<u8>, Document)>, String> {
    let bytes = match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() => return Err("The .amba path is a link or directory".into()),
        Ok(_) => photo_io::prefix(path, MAX_BYTES + 1).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if bytes.len() > MAX_BYTES {
        return Err("The .amba file exceeds 1 MiB".into());
    }
    let doc: Document =
        serde_saphyr::from_slice(&bytes).map_err(|e| format!("Cannot read .amba: {e}"))?;
    if !matches!(doc.version, 1 | 2) {
        return Err(format!("Unsupported .amba version {}", doc.version));
    }
    Ok(Some((bytes, doc)))
}

fn validate_profile(profile: &str) -> Result<(), String> {
    if profile.split('.').any(|part| {
        part.is_empty()
            || part.eq_ignore_ascii_case("arw")
            || !part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    }) {
        return Err(
            "Use letters, numbers, underscores, hyphens or dots for the profile. ARW is reserved."
                .into(),
        );
    }
    Ok(())
}

fn is_crop(photo: &Path) -> bool {
    folders::is_jpeg_path(photo)
        && photo
            .file_stem()
            .and_then(|stem| Path::new(stem).extension())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("crop"))
}

fn sibling(photo: &Path, base: &OsStr, suffix: &str) -> PathBuf {
    let mut name = base.to_owned();
    name.push(".");
    name.push(suffix);
    photo.with_file_name(name)
}

// The gallery pairs by exact stem and ignores extension case. Resolve the
// actual spelling before prompting for replacement or writing either file.
fn paired_path(desired: PathBuf) -> Result<PathBuf, String> {
    let ext = desired.extension().unwrap();
    let jpeg = folders::is_jpeg_path(&desired);
    let mut found = None;
    let parent = desired
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let path = Path::new(&name);
        if path.file_stem() != desired.file_stem() {
            continue;
        }
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            if found.replace(desired.with_file_name(name)).is_some() {
                return Err(format!("Ambiguous matches for {}", desired.display()));
            }
        } else if jpeg && folders::is_jpeg_path(path) {
            return Err(format!(
                "Conflicting JPEG extension. Move {} or choose another profile before exporting.",
                name.to_string_lossy()
            ));
        }
    }
    Ok(found.unwrap_or(desired))
}

// Use the same membership as the gallery, including named JPEG renderings.
fn jpeg_inputs(photo: &Path, base: &OsStr, output: &Path) -> Vec<(String, PathBuf)> {
    let Some(shot) = photoshot::shot_for_path(photo).or_else(|| {
        // A missing export isn't in the gallery yet. Find its shot by the
        // settings file so named input JPEGs can still be resolved safely.
        let dir = crate::folder_cache::snapshot(photo.parent()?, true).ok()?;
        dir.shots
            .iter()
            .find(|shot| {
                shot.group_files()
                    .any(|file| file.path.file_name() == photo.file_name())
            })
            .cloned()
    }) else {
        return Vec::new();
    };
    let mut prefix = base.to_owned();
    prefix.push(".");
    shot.jpegs
        .iter()
        .chain(&shot.renderings)
        .filter_map(|member| {
            let name = member.path.file_name()?;
            if Some(name) == output.file_name() {
                return None;
            }
            // Dotted siblings follow shot renames. A dash/underscore rendering
            // keeps its own filename when the rest of the shot is renamed.
            let id = name
                .as_encoded_bytes()
                .strip_prefix(prefix.as_encoded_bytes())
                .unwrap_or_else(|| name.as_encoded_bytes());
            Some((
                std::str::from_utf8(id).ok()?.to_owned(),
                photo.with_file_name(name),
            ))
        })
        .collect()
}

fn source_for(anchor: &Path, output: &Path, base: &OsStr, source: &str) -> Result<PathBuf, String> {
    if source
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.')
    {
        let path = sibling(output, base, source);
        if photoshot::capture(&path) == base
            && (folders::is_image_path(&path) || photoshot::is_arw_path(&path))
            && !is_crop(&path)
            && path != output
        {
            if path.is_file() {
                return Ok(path);
            }
            return Err(format!(
                "Original {} is unavailable. Restore it to edit this crop.",
                path.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    if let Some((_, path)) = jpeg_inputs(anchor, base, output)
        .into_iter()
        .find(|(id, path)| id == source && path.is_file())
    {
        return Ok(path);
    }
    // With only the settings and a named input left, the gallery may no
    // longer recognise the shot. Only resolve a literal dotted sibling.
    if !source.contains(['/', '\\', ':', '\0']) && folders::is_jpeg_path(Path::new(source)) {
        let path = sibling(output, base, source);
        if path != output && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            return Ok(path);
        }
    }
    Err("The input JPEG is unavailable or outside this photoshot.".into())
}

impl Document {
    // v1 A.crop.amba was a recipe for a second export from A.crop.jpg.
    // Keep that definition distinct from the original's crop during migration.
    fn upgrade(&mut self) -> Result<(), String> {
        if self.version == 1 {
            if let Some(value) = self.recipes.remove(CROP_OUTPUT)
                && self.recipes.insert("crop.crop.jpg".into(), value).is_some()
            {
                return Err("Conflicting legacy crop recipes".into());
            }
            self.version = 2;
        }
        Ok(())
    }

    // Match the whole output suffix in the recipe. Both the capture and
    // profile may contain dots, e.g. A.v1.detail.print.jpg.
    fn export_base<'a>(&self, photo: &'a Path) -> Result<&'a OsStr, String> {
        let mut stem = photo.file_stem().unwrap();
        let mut matched = None;
        while let Some(parent) = Path::new(stem).file_stem() {
            if stem == parent {
                break;
            }
            stem = parent;
            let suffix = image_suffix(photo, stem)?;
            let profile = suffix.rsplit_once('.').unwrap().0;
            if self.recipes.contains_key(&format!("{profile}.jpg"))
                || self.recipes.contains_key(&format!("{profile}.jpeg"))
            {
                validate_profile(profile)?;
                if matched.replace(stem).is_some() {
                    return Err("Ambiguous export profiles in .amba".into());
                }
            }
        }
        matched.ok_or_else(|| "The .amba file does not describe this JPEG.".into())
    }

    // Older versions used the input extension as part of the recipe key.
    // Only reading settings needs this fallback. All new exports use .jpg.
    fn recipe_key(&self, profile: &str) -> Result<String, String> {
        let jpg = format!("{profile}.jpg");
        let jpeg = format!("{profile}.jpeg");
        match (
            self.recipes.contains_key(&jpg),
            self.recipes.contains_key(&jpeg),
        ) {
            (true, true) => Err("Conflicting export destinations in .amba".into()),
            (_, true) => Ok(jpeg),
            _ => Ok(jpg),
        }
    }

    fn crop(&self, key: &str, source: Option<&str>) -> Result<Option<Recipe>, String> {
        let value = self.recipes.get(key).or_else(|| {
            if self.version != 1 {
                return None;
            }
            // Early drafts used viewer.<source>. Never guess between sources.
            if let Some(suffix) = source {
                return self.recipes.get(&format!("viewer.{suffix}"));
            }
            let mut drafts = self
                .recipes
                .iter()
                .filter(|(k, _)| k.starts_with("viewer."));
            let (_, draft) = drafts.next()?;
            drafts.next().is_none().then_some(draft)
        });
        Ok(value
            .cloned()
            .map(Recipe::parse)
            .transpose()?
            .filter(|r| source.is_none_or(|s| s == r.source)))
    }
}

impl Sidecar {
    fn inputs(&self) -> Vec<(String, PathBuf)> {
        let mut inputs = jpeg_inputs(&self.source_path, &self.base, &self.output);
        // Keep single images and the embedded RAW preview editable as before.
        if !inputs.iter().any(|(_, path)| path == &self.source_path) {
            inputs.insert(0, (self.source.clone(), self.source_path.clone()));
        }
        inputs
    }

    fn input_revision(&self, path: &Path) -> String {
        if path == self.source_path {
            self.revision.clone()
        } else {
            format!("{}:{}", self.revision, outcome::revision(path))
        }
    }

    fn profile(&self) -> &str {
        self.key.rsplit_once('.').unwrap().0
    }

    // Changing the name forks the current settings. Existing exports must
    // be opened explicitly so their own source and revision are checked.
    fn select_profile(&mut self, profile: &str) -> Result<(), String> {
        if profile == self.profile() {
            return Ok(());
        }
        validate_profile(profile)?;
        let destination =
            |suffix| sibling(&self.output, &self.base, &format!("{profile}.{suffix}"));
        for ext in ["amba", "jpg"] {
            if paired_path(destination(ext))?
                .try_exists()
                .map_err(|e| e.to_string())?
            {
                return Err(format!(
                    "Profile {profile} already exists. Open its JPEG to edit it or choose another name."
                ));
            }
        }
        self.path = destination("amba");
        self.output = destination("jpg");
        self.key = format!("{profile}.jpg");
        self.original = None;
        self.doc.recipes.clear();
        Ok(())
    }

    fn load(photo: &Path) -> Result<Self, String> {
        if !(folders::is_image_path(photo) || photoshot::is_arw_path(photo)) || !photo.is_file() {
            return Err("The source image is unavailable".into());
        }
        let mut settings = photo.with_extension("amba");
        let paired = if folders::is_jpeg_path(photo)
            && photo
                .file_stem()
                .is_some_and(|s| Path::new(s).extension().is_some())
            && photoshot::capture(photo) == photo.file_stem().unwrap()
        {
            settings = paired_path(settings)?;
            read_document(&settings)?
        } else {
            None
        };
        let editing_export =
            is_crop(photo) || paired.as_ref().is_some_and(|(_, doc)| doc.version == 2);
        let (base, profile, path, current) = if editing_export {
            paired_path(photo.to_owned())?;
            let base = match &paired {
                Some((_, doc)) if doc.version == 2 => doc.export_base(photo)?,
                _ => Path::new(photo.file_stem().unwrap()).file_stem().unwrap(),
            };
            let profile = image_suffix(photo, base)?.rsplit_once('.').unwrap().0;
            (base, profile, settings, paired)
        } else {
            let base = photoshot::capture(photo);
            let path = paired_path(sibling(photo, base, "crop.amba"))?;
            let current = read_document(&path)?;
            (base, "crop", path, current)
        };
        // v1 stored the first export in A.amba. Never modify it, even on Save.
        let legacy = if current.as_ref().is_none_or(|(_, doc)| doc.version == 1) {
            read_document(&paired_path(sibling(photo, base, "amba"))?)?
                .filter(|(_, doc)| doc.version == 1)
        } else {
            None
        };
        let (original, mut doc) = match current {
            Some((bytes, doc)) => (Some(bytes), doc),
            None => (
                None,
                Document {
                    version: 2,
                    recipes: BTreeMap::new(),
                },
            ),
        };
        doc.upgrade()?;
        let definitions = legacy.as_ref().map_or(&doc, |(_, old)| old);
        let key = definitions.recipe_key(profile)?;
        let (source_path, output, recipe) = if editing_export {
            let recipe = definitions
                .crop(&key, None)?
                .ok_or("No export recipe found. Open the original to create a crop.")?;
            let output = if photo.extension().unwrap().eq_ignore_ascii_case("jpg") {
                photo.to_owned()
            } else {
                photo.with_extension("jpg")
            };
            (
                source_for(photo, photo, base, &recipe.source)?,
                output,
                Some(recipe),
            )
        } else {
            let suffix = image_suffix(photo, base)?;
            (
                photo.to_owned(),
                sibling(photo, base, CROP_OUTPUT),
                definitions.crop(&key, Some(suffix))?,
            )
        };
        let source = match &recipe {
            Some(recipe) => recipe.source.clone(),
            None => image_suffix(&source_path, base)?.to_owned(),
        };
        let revision = format!(
            "{}:{key}:{:02x?}:{:02x?}",
            outcome::revision(&source_path),
            Sha256::digest(original.as_deref().unwrap_or_default()),
            Sha256::digest(
                legacy
                    .as_ref()
                    .map_or(&[][..], |(bytes, _)| bytes.as_slice())
            ),
        );
        Ok(Self {
            base: base.to_owned(),
            path,
            source_path,
            output,
            key,
            source,
            recipe,
            revision,
            original,
            doc,
        })
    }
}

fn image_suffix<'a>(photo: &'a Path, base: &OsStr) -> Result<&'a str, String> {
    let name = photo.file_name().unwrap().as_encoded_bytes();
    std::str::from_utf8(
        name.get(base.as_encoded_bytes().len() + 1..)
            .ok_or("Missing image suffix")?,
    )
    .map_err(|_| "Invalid image suffix".into())
}

pub fn read(photo: &Path) -> Result<Value, String> {
    let file = Sidecar::load(photo)?;
    let inputs: Vec<_> = file
        .inputs()
        .into_iter()
        .map(|(source, path)| {
            json!({
                "source": source, "path": folders::ui_path(&path),
                "name": path.file_name().unwrap().to_string_lossy(),
                "revision": file.input_revision(&path),
            })
        })
        .collect();
    Ok(json!({
        "source": file.source, "sourcePath": folders::ui_path(&file.source_path),
        "inputs": inputs, "profile": file.profile(),
        "settingsName": file.path.file_name().unwrap().to_string_lossy(),
        "sourceName": file.source_path.file_name().unwrap().to_string_lossy(),
        "outputName": file.output.file_name().unwrap().to_string_lossy(),
        "revision": file.revision, "recipe": file.recipe
    }))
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

struct RenderJob {
    input: PathBuf,
    output: PathBuf,
    recipe: Recipe,
    revision: String,
}

impl RenderJob {
    fn load(path: &Path) -> Result<Self, String> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("amba"))
        {
            return Err("Render JPG requires an .amba file.".into());
        }
        paired_path(path.to_owned())?;
        let (bytes, doc) = read_document(path)?.ok_or("The .amba file is missing.")?;
        if doc.version != 2 {
            return Err("Open the original in Edit and save a version 2 export first.".into());
        }
        let base = doc.export_base(path)?;
        let profile = image_suffix(path, base)?.rsplit_once('.').unwrap().0;
        let key = doc.recipe_key(profile)?;
        let output = paired_path(path.with_extension("jpg"))?;
        let recipe = doc.crop(&key, None)?.ok_or("Missing export settings.")?;
        let input = source_for(path, &output, base, &recipe.source)?;
        let revision = format!(
            "{}:{:02x?}",
            outcome::revision(&input),
            Sha256::digest(&bytes)
        );
        Ok(Self {
            input,
            output,
            recipe,
            revision,
        })
    }
}

pub fn prepare_render(path: &Path) -> Result<Value, String> {
    let job = RenderJob::load(path)?;
    Ok(json!({
        "sourcePath": folders::ui_path(&job.input), "recipe": job.recipe,
        "revision": job.revision,
    }))
}

pub fn render(path: &Path, args: &Value) -> Result<Value, String> {
    // Re-resolve the source and destination after decoding and any replacement prompt.
    let job = RenderJob::load(path)?;
    if args["revision"].as_str() != Some(&job.revision) {
        return Err("The input or .amba file changed. Render again.".into());
    }
    publish(&job.input, &job.output, job.recipe, args, None)
}

pub fn save(photo: &Path, args: &Value) -> Result<Value, String> {
    let mut file = Sidecar::load(photo)?;
    let recipe = Recipe::parse(args["recipe"].clone())?;
    let input = if recipe.source == file.source {
        file.source_path.clone()
    } else {
        file.inputs()
            .into_iter()
            .find(|(id, path)| id == &recipe.source && path.is_file())
            .map(|(_, path)| path)
            .ok_or("The selected JPEG is no longer in this photoshot.")?
    };
    if args["revision"].as_str() != Some(&file.input_revision(&input)) {
        return Err("Image or .amba file changed. Cancel and reopen Edit.".into());
    }
    if let Some(profile) = args.get("profile") {
        file.select_profile(profile.as_str().ok_or("Invalid profile name")?)?;
    }
    file.output = paired_path(file.output)?;
    let output = file.output.clone();
    publish(&input, &output, recipe, args, Some(file))
}

fn publish(
    input: &Path,
    output: &Path,
    recipe: Recipe,
    args: &Value,
    edit: Option<Sidecar>,
) -> Result<Value, String> {
    let data = args.get("jpeg").ok_or("Missing JPEG data")?;
    let name = output.file_name().unwrap().to_string_lossy();
    let mut previous = None;
    match fs::symlink_metadata(output) {
        Ok(meta) => {
            if !meta.is_file()
                || meta.permissions().readonly()
                || !crate::storage::can_replace(output)
            {
                return Err(format!(
                    "Cannot replace {name}. Check file permissions or links."
                ));
            }
            // Aliases and case-insensitive paths may point to the source itself.
            if fs::canonicalize(input).map_err(|e| e.to_string())?
                == fs::canonicalize(output).map_err(|e| e.to_string())?
            {
                return Err("The JPEG destination is the source image".into());
            }
            let revision = outcome::revision(output);
            if args.get("replace").is_none() {
                return Ok(json!({"conflict": {"name": name, "revision": revision}}));
            }
            if args["replace"] != revision {
                return Err(format!("{name} changed. Review it and try again."));
            }
            previous = Some(photo_io::bytes(output).map_err(|e| e.to_string())?);
            if outcome::revision(output) != revision {
                return Err(format!("{name} changed during save."));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound && args.get("replace").is_none() => {}
        Err(e) => return Err(format!("Cannot check {name}: {e}")),
    }
    let revision = outcome::revision(input);
    let jpeg = decode_export(data, &recipe)?;
    let jpeg = crate::metadata_edit::inherit_metadata(input, jpeg)?;
    if outcome::revision(input) != revision {
        return Err("The input changed while copying metadata. Export again.".into());
    }
    if let Some(file) = edit {
        publish_edit(file, recipe, &jpeg, previous.as_deref())?;
    } else {
        photo_write::replace_file(output, &jpeg, previous.as_deref())?;
    }
    Ok(json!({"exported":name, "exportedPath":folders::ui_path(output)}))
}

fn publish_edit(
    mut file: Sidecar,
    recipe: Recipe,
    jpeg: &[u8],
    previous: Option<&[u8]>,
) -> Result<(), String> {
    let value = json!(recipe);
    let key = format!("{}.jpg", file.profile());
    let changed = key != file.key || file.doc.recipes.get(&key) != Some(&value);
    let yaml = if changed {
        file.doc.recipes.remove(&file.key);
        file.doc.recipes.insert(key, value);
        let yaml = serde_saphyr::to_string(&file.doc).map_err(|e| e.to_string())?;
        if yaml.len() > MAX_BYTES
            || serde_saphyr::from_str::<Document>(&yaml).as_ref().ok() != Some(&file.doc)
        {
            return Err("Cannot safely rewrite this .amba file".into());
        }
        photo_write::replace_file(&file.path, yaml.as_bytes(), file.original.as_deref())?;
        Some(yaml)
    } else {
        None
    };

    if let Err(err) = photo_write::replace_file(&file.output, jpeg, previous) {
        let name = file.output.file_name().unwrap().to_string_lossy();
        // Two separate renames cannot be atomic. Undo our recipe change only
        // if the sidecar still contains exactly the bytes we published.
        if let Some(yaml) = yaml
            && let Err(rollback) =
                restore_sidecar(&file.path, file.original.as_deref(), yaml.as_bytes())
        {
            return Err(format!(
                "Could not save {name}: {err}. Could not restore .amba: {rollback}"
            ));
        }
        return Err(format!("Could not save {name}: {err}"));
    }
    Ok(())
}

fn restore_sidecar(path: &Path, original: Option<&[u8]>, written: &[u8]) -> Result<(), String> {
    if let Some(bytes) = original {
        return photo_write::replace_file(path, bytes, Some(written));
    }
    if photo_io::bytes(path).map_err(|e| e.to_string())? != written {
        return Err("The .amba file changed during save".into());
    }
    photo_io::change(|| fs::remove_file(path)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export_args(photo: &Path) -> Value {
        use base64::prelude::*;
        let mut jpeg = vec![];
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(360, 360))
            .unwrap();
        let view = read(photo).unwrap();
        json!({"jpeg":BASE64_STANDARD.encode(jpeg),"revision":view["revision"],"recipe":{"source":view["source"],"size":[640,360],"steps":[
            {"op":"rotate","degrees":90.0},
            {"op":"crop","aspectRatio":"1:1","x":0.0,"y":12.5,"width":360.0,"height":360.0}
        ]}})
    }

    #[test]
    fn render_restores_a_missing_named_export_without_rewriting_yaml() {
        let (_temp, dir) = crate::test_dir();
        let original = dir.join("A.v1.jpg");
        let named = dir.join("A.v1.web.jpg");
        let path = dir.join("A.v1.detail.print.amba");
        let output = dir.join("A.v1.detail.print.jpg");
        fs::write(&original, b"photo").unwrap();
        let image = include_bytes!("../../scripts/fixtures/alpha.jpg");
        let named_jpeg = crate::metadata_edit::updated_jpeg(image, -33.875, 151.25).unwrap();
        fs::write(&named, &named_jpeg).unwrap();
        fs::write(
            dir.join("A.v1.xmp"),
            include_bytes!("../../scripts/fixtures/alpha.xmp"),
        )
        .unwrap();
        let mut args = export_args(&original);
        args["recipe"]["source"] = json!("web.jpg");
        let yaml = format!(
            "# keep\nversion: 2\nrecipes:\n  detail.print.jpeg: {}\n",
            args["recipe"]
        );
        fs::write(&path, &yaml).unwrap();
        let job = prepare_render(&path).unwrap();
        assert_eq!(job["sourcePath"], folders::ui_path(&named));
        args["revision"] = job["revision"].clone();
        assert_eq!(
            render(&path, &args).unwrap()["exportedPath"],
            folders::ui_path(&output)
        );
        let existing = fs::read(&output).unwrap();
        let info = crate::metadata::read_metadata(&output).unwrap();
        assert_eq!(
            (info.latitude, info.longitude),
            (Some(-33.875), Some(151.25))
        );
        assert_eq!(info.rating, None);
        assert_eq!(fs::read(&named).unwrap(), named_jpeg);
        args["replace"] = render(&path, &args).unwrap()["conflict"]["revision"].clone();
        fs::write(&path, format!("{yaml}# edited\n")).unwrap();
        assert!(render(&path, &args).is_err());
        fs::write(&path, &yaml).unwrap();
        fs::write(&named, "changed input").unwrap();
        assert!(render(&path, &args).is_err());
        assert_eq!(fs::read(&output).unwrap(), existing);
        assert_eq!(fs::read_to_string(&path).unwrap(), yaml);
        assert_eq!(fs::read(original).unwrap(), b"photo");
        // Only an explicit Edit > Save migrates an older recipe key.
        let mut edit = export_args(&output);
        edit["replace"] = json!(outcome::revision(&output));
        save(&output, &edit).unwrap();
        let saved = fs::read_to_string(path).unwrap();
        assert!(saved.contains("detail.print.jpg:"));
        assert!(!saved.contains("detail.print.jpeg:"));
        assert!(!output.with_extension("jpeg").exists());
    }

    #[test]
    fn moved_named_input_and_uppercase_pair_survive_render_and_edit() {
        let (_temp, dir) = crate::test_dir();
        let input = dir.join("A.denoise.jpg");
        let settings = dir.join("A.square.AMBA");
        let output = dir.join("A.square.JPG");
        fs::write(&input, b"photo").unwrap();
        let mut args = export_args(&input);
        args["recipe"]["source"] = json!("denoise.jpg");
        let doc = json!({"version":2,"recipes":{"square.jpg":args["recipe"]}});
        fs::write(&settings, doc.to_string()).unwrap();
        let job = prepare_render(&settings).unwrap();
        assert_eq!(job["sourcePath"], folders::ui_path(&input));
        args["revision"] = job["revision"].clone();
        fs::write(&output, b"old").unwrap();
        let prompt = render(&settings, &args).unwrap();
        assert_eq!(prompt["conflict"]["name"], "A.square.JPG");
        args["replace"] = prompt["conflict"]["revision"].clone();
        render(&settings, &args).unwrap();
        let state = read(&output).unwrap();
        assert_eq!(state["profile"], "square");
        assert_eq!(state["settingsName"], "A.square.AMBA");
        assert_eq!(state["sourceName"], "A.denoise.jpg");
        args["revision"] = state["revision"].clone();
        args["replace"] = json!(outcome::revision(&output));
        save(&output, &args).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert!(settings.is_file() && output.is_file());
        assert_eq!(fs::read(input).unwrap(), b"photo");
    }

    #[test]
    fn conflicting_extensions_and_profile_suffixes_block_render_and_edit() {
        let (_temp, dir) = crate::test_dir();
        let input = dir.join("A.jpg");
        let settings = dir.join("A.detail.square.amba");
        let output = settings.with_extension("jpg");
        fs::write(&input, b"photo").unwrap();
        let recipe = export_args(&input)["recipe"].clone();
        let mut doc = json!({"version":2,"recipes":{"detail.square.jpg":recipe}});
        fs::write(&settings, doc.to_string()).unwrap();
        fs::write(settings.with_extension("jpeg"), "other").unwrap();
        assert!(
            prepare_render(&settings)
                .unwrap_err()
                .contains("Conflicting")
        );
        fs::write(&output, b"old").unwrap();
        assert!(read(&output).is_err());
        fs::remove_file(settings.with_extension("jpeg")).unwrap();
        for duplicate in [
            settings.with_extension("AMBA"),
            output.with_extension("JPG"),
        ] {
            if !duplicate.exists() {
                fs::write(&duplicate, doc.to_string()).unwrap();
                assert!(prepare_render(&settings).unwrap_err().contains("Ambiguous"));
                assert!(read(&output).unwrap_err().contains("Ambiguous"));
                fs::remove_file(duplicate).unwrap();
            }
        }
        assert!(prepare_render(&settings).is_ok());
        doc["recipes"]["square.jpg"] = recipe;
        fs::write(&settings, doc.to_string()).unwrap();
        assert!(prepare_render(&settings).unwrap_err().contains("Ambiguous"));
        assert!(read(&output).unwrap_err().contains("Ambiguous"));
        assert_eq!(fs::read(output).unwrap(), b"old");
    }

    #[test]
    fn render_requires_a_matching_export_and_a_separate_input() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.jpg");
        let path = dir.join("A.square.amba");
        fs::write(&photo, b"photo").unwrap();
        let mut args = export_args(&photo);
        for (key, source) in [
            ("other.jpg", "jpg"),
            ("square.jpg", "../B.jpg"),
            ("square.jpg", "square.jpg"),
            ("square.jpg", "missing.jpg"),
        ] {
            args["recipe"]["source"] = json!(source);
            let doc = json!({"version": 2, "recipes": { (key): &args["recipe"] }});
            fs::write(&path, doc.to_string()).unwrap();
            assert!(prepare_render(&path).is_err());
        }
        assert!(!path.with_extension("jpg").exists());
    }

    #[test]
    fn crop_recipe_tracks_the_export_source_and_preserves_unrelated_recipes() {
        let (_temp, dir) = crate::test_dir();
        let file = dir.join("A.crop.amba");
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
            let mut args = export_args(image);
            assert!(read(image).unwrap()["recipe"].is_null());
            let target = dir.join("A.crop.jpg");
            if target.exists() {
                args["replace"] = json!(outcome::revision(&target));
            }
            save(image, &args).unwrap();
            assert_eq!(read(image).unwrap()["recipe"], args["recipe"]);
            assert!(save(image, &args).is_err());
        }
        let doc = Sidecar::load(&images[0]).unwrap().doc;
        assert_eq!(doc.recipes.len(), 2);
        assert_eq!(doc.recipes["crop.jpg"]["source"], "ARW.jpg");
        assert!(read(&images[0]).unwrap()["recipe"].is_null());
        assert!(read(&images[1]).unwrap()["recipe"].is_null());
        assert_eq!(doc.recipes["web"]["steps"][0]["longEdge"], 800);
        for image in &images {
            assert_eq!(fs::read(image).unwrap(), b"photo");
        }
        assert_eq!(fs::read(dir.join("A.xmp")).unwrap(), b"external");
    }

    #[test]
    fn editor_lists_shot_jpegs_and_reopens_the_selected_input() {
        let (_temp, dir) = crate::test_dir();
        for name in [
            "A.ARW",
            "A.ARW.jpg",
            "A.JPG",
            "A.xmp",
            "A.web.jpeg",
            "A-bw.jpg",
            "B.JPG",
        ] {
            fs::write(dir.join(name), name).unwrap();
        }
        let photo = dir.join("A.ARW.jpg");
        let target = dir.join("A.crop.jpg");
        let state = read(&photo).unwrap();
        let inputs = state["inputs"].as_array().unwrap();
        assert_eq!(inputs.len(), 4);
        let mut args = export_args(&photo);
        for name in ["A.JPG", "A.web.jpeg", "A-bw.jpg", "A.ARW.jpg"] {
            let input = inputs.iter().find(|i| i["name"] == name).unwrap();
            let current = if target.exists() { &target } else { &photo };
            let state = read(current).unwrap();
            let option = state["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["name"] == name)
                .unwrap();
            args["recipe"]["source"] = input["source"].clone();
            args["revision"] = option["revision"].clone();
            if target.exists() {
                args["replace"] = json!(outcome::revision(&target));
            }
            save(current, &args).unwrap();
            let saved = read(&target).unwrap();
            assert_eq!(saved["sourceName"], name);
            assert_eq!(saved["sourcePath"], input["path"]);
            assert_eq!(saved["inputs"].as_array().unwrap().len(), 4);
            assert!(
                !saved["inputs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["name"] == "A.crop.jpg")
            );
        }
        let before = fs::read(&target).unwrap();
        let state = read(&target).unwrap();
        let option = state["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "A.JPG")
            .unwrap();
        args["revision"] = option["revision"].clone();
        args["recipe"]["source"] = option["source"].clone();
        args["replace"] = json!(outcome::revision(&target));
        fs::write(dir.join("A.JPG"), "replaced").unwrap();
        assert!(save(&target, &args).unwrap_err().contains("changed"));
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn named_profiles_share_only_the_input_and_accept_dotted_names() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.v1.ARW.jpeg");
        fs::write(&photo, "photo").unwrap();
        let mut args = export_args(&photo);
        assert_eq!(read(&photo).unwrap()["profile"], "crop");
        args["profile"] = json!("square");
        save(&photo, &args).unwrap();
        let square = dir.join("A.v1.square.jpg");
        let settings = dir.join("A.v1.square.amba");
        let first = fs::read(&settings).unwrap();
        let view = read(&square).unwrap();
        assert_eq!(view["profile"], "square");
        assert_eq!(view["sourceName"], "A.v1.ARW.jpeg");
        assert_eq!(view["recipe"], args["recipe"]);
        assert!(save(&photo, &args).is_err());
        let mut second = export_args(&square);
        second["profile"] = json!("detail.print");
        second["recipe"]["steps"][1]["y"] = json!(22.0);
        save(&square, &second).unwrap();
        let print = dir.join("A.v1.detail.print.jpg");
        let view = read(&print).unwrap();
        assert_eq!(view["sourcePath"], folders::ui_path(&photo));
        assert_eq!(view["profile"], "detail.print");
        assert_eq!(view["recipe"], second["recipe"]);
        assert_eq!(view["outputName"], "A.v1.detail.print.jpg");
        let mut edit = export_args(&print);
        edit["profile"] = json!("detail.print");
        edit["replace"] = json!(outcome::revision(&print));
        save(&print, &edit).unwrap();
        assert_eq!(read(&print).unwrap()["recipe"], edit["recipe"]);
        assert_eq!(fs::read(&settings).unwrap(), first);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
        assert!(read(&photo).unwrap()["recipe"].is_null());
    }

    #[test]
    fn a_profile_cannot_replace_the_source_or_existing_files() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.ARW.jpg");
        fs::write(&photo, "photo").unwrap();
        fs::write(dir.join("A.print.amba"), "settings").unwrap();
        fs::write(dir.join("A.square.jpg"), "image").unwrap();
        let mut args = export_args(&photo);
        for name in [
            "ARW", "arw", "../path", "A/B", "A\\B", ".x", "x.", "x..y", "", "print", "square",
        ] {
            args["profile"] = json!(name);
            assert!(save(&photo, &args).is_err(), "{name}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert_eq!(fs::read(&photo).unwrap(), b"photo");
        assert_eq!(fs::read(dir.join("A.print.amba")).unwrap(), b"settings");
        assert_eq!(fs::read(dir.join("A.square.jpg")).unwrap(), b"image");
    }

    #[test]
    fn reediting_jpeg_reuses_its_pair_and_checks_the_original() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.v1.ARW.jpeg");
        let target = dir.join("A.v1.crop.jpg");
        let profile = dir.join("A.v1.crop.amba");
        fs::write(&photo, "photo").unwrap();
        let args = export_args(&photo);
        save(&photo, &args).unwrap();
        let view = read(&target).unwrap();
        assert_eq!(view["sourcePath"], folders::ui_path(&photo));
        assert_eq!(view["recipe"], args["recipe"]);
        assert_eq!(view["outputName"], "A.v1.crop.jpg");
        assert_eq!(read(&photo).unwrap(), view);
        let mut update = export_args(&target);
        update["recipe"]["steps"][1]["y"] = json!(50.0);
        update["replace"] = json!(outcome::revision(&target));
        save(&target, &update).unwrap();
        assert_eq!(read(&target).unwrap()["recipe"], update["recipe"]);
        assert_eq!(read(&photo).unwrap(), read(&target).unwrap());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        let before = fs::read(&profile).unwrap();
        let edit = export_args(&target);
        fs::write(&photo, "different photo").unwrap();
        assert!(save(&target, &edit).is_err());
        fs::remove_file(&photo).unwrap();
        assert!(read(&target).unwrap_err().contains("unavailable"));
        assert_eq!(fs::read(&profile).unwrap(), before);
        fs::remove_file(profile).unwrap();
        assert!(read(&target).unwrap_err().contains("No export recipe"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn old_nested_crop_cannot_take_over_the_first_export() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.ARW.jpg");
        let target = dir.join("A.crop.jpg");
        let nested = dir.join("A.crop.crop.jpg");
        let profile = dir.join("A.crop.amba");
        let old = dir.join("A.amba");
        fs::write(&photo, "photo").unwrap();
        let recipe = export_args(&photo)["recipe"].clone();
        let legacy = json!({"version":1,"recipes":{"crop.jpg":recipe}}).to_string();
        let mut second = recipe.clone();
        second["source"] = json!("jpg");
        let prior = json!({"version":1,"recipes":{"crop.jpg":second}}).to_string();
        fs::write(&old, &legacy).unwrap();
        fs::write(&target, "first crop").unwrap();
        fs::write(&profile, &prior).unwrap();
        fs::write(&nested, "nested crop").unwrap();
        assert_eq!(read(&target).unwrap()["recipe"], recipe);
        let mut args = export_args(&target);
        args["recipe"]["steps"][1]["y"] = json!(21.0);
        let conflict = save(&target, &args).unwrap();
        assert_eq!(fs::read_to_string(&profile).unwrap(), prior);
        args["replace"] = conflict["conflict"]["revision"].clone();
        save(&target, &args).unwrap();
        let doc = Sidecar::load(&photo).unwrap().doc;
        assert_eq!(doc.version, 2);
        assert_eq!(doc.recipes["crop.jpg"], args["recipe"]);
        assert_eq!(doc.recipes["crop.crop.jpg"], second);
        assert_eq!(fs::read_to_string(&old).unwrap(), legacy);
        assert_eq!(fs::read_to_string(&nested).unwrap(), "nested crop");
        assert_eq!(read(&target).unwrap()["recipe"], args["recipe"]);
    }

    #[test]
    fn export_cannot_redirect_the_editor_to_a_different_capture_or_itself() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.jpg");
        let target = dir.join("A.crop.jpg");
        fs::write(&photo, "photo").unwrap();
        fs::write(&target, "crop").unwrap();
        fs::write(dir.join("B.web.jpg"), "other").unwrap();
        let mut recipe = export_args(&photo)["recipe"].clone();
        for suffix in ["B.web.jpg", "crop.jpg", "../B.jpg", "x\\B.jpg", "x:alt.jpg"] {
            recipe["source"] = json!(suffix);
            let doc = json!({"version":2,"recipes":{"crop.jpg":recipe}});
            fs::write(dir.join("A.crop.amba"), doc.to_string()).unwrap();
            assert!(read(&target).is_err());
        }
    }

    #[test]
    fn legacy_draft_is_read_only_until_export() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.JPG");
        fs::write(&photo, "photo").unwrap();
        let file = dir.join("A.amba");
        let draft = export_args(&photo)["recipe"].clone();
        let old = json!({"version":1,"recipes":{"viewer.JPG":draft}}).to_string();
        fs::write(&file, &old).unwrap();
        assert_eq!(read(&photo).unwrap()["recipe"], draft);
        assert_eq!(fs::read_to_string(&file).unwrap(), old);
        assert!(!dir.join("A.crop.jpg").exists());
        let mut args = export_args(&photo);
        args["recipe"]["steps"][1]["y"] = json!(20.0);
        save(&photo, &args).unwrap();
        assert_eq!(read(&photo).unwrap()["recipe"], args["recipe"]);
        assert!(dir.join("A.crop.jpg").exists());
    }

    #[test]
    fn export_uses_capture_stem_and_only_replaces_the_confirmed_revision() {
        use base64::prelude::*;
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("DSC01260.ARW.jpg");
        let target = dir.join("DSC01260.crop.jpg");
        for name in ["DSC01260.ARW", "DSC01260.JPG", "DSC01260.ARW.jpg"] {
            let image = dir.join(name);
            fs::write(&image, "photo").unwrap();
            assert_eq!(Sidecar::load(&image).unwrap().output, target);
        }
        let original = include_bytes!("../../scripts/fixtures/alpha.jpg");
        fs::write(&photo, original).unwrap();
        let mut args = export_args(&photo);
        let jpeg = args.as_object_mut().unwrap().remove("jpeg").unwrap();
        assert!(save(&photo, &args).is_err());
        // A 640x360 JPEG cannot represent the requested square.
        args["jpeg"] = json!(BASE64_STANDARD.encode(original));
        assert!(save(&photo, &args).is_err());
        assert!(!target.exists());
        assert!(!dir.join("DSC01260.crop.amba").exists());

        args["jpeg"] = jpeg;
        let jpeg = BASE64_STANDARD
            .decode(args["jpeg"].as_str().unwrap())
            .unwrap();
        let result = save(&photo, &args).unwrap();
        assert_eq!(result["exported"], "DSC01260.crop.jpg");
        let exported = fs::read(&target).unwrap();
        let scan = |bytes: &[u8]| memchr::memmem::find(bytes, &[0xff, 0xda]).unwrap();
        assert_eq!(&exported[scan(&exported)..], &jpeg[scan(&jpeg)..]);
        let info = crate::metadata::read_metadata(&target).unwrap();
        assert_eq!(info.camera_make.as_deref(), Some("TestCamera"));
        assert_eq!((info.width, info.height), (Some(360), Some(360)));
        assert_eq!(result["exportedPath"], folders::ui_path(&target));
        args["revision"] = read(&photo).unwrap()["revision"].clone();
        let conflict = save(&photo, &args).unwrap();
        assert_eq!(conflict["conflict"]["name"], "DSC01260.crop.jpg");
        args["replace"] = conflict["conflict"]["revision"].clone();
        fs::write(&target, b"changed").unwrap();
        assert!(save(&photo, &args).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"changed");
        args["replace"] = json!(outcome::revision(&target));
        save(&photo, &args).unwrap();
        assert_eq!(fs::read(&target).unwrap(), exported);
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
        let mut args = export_args(&photo);
        args["jpeg"] = json!("invalid");
        assert!(save(&photo, &args).unwrap_err().contains("source image"));
        assert_eq!(fs::read(&target).unwrap(), b"source");
        assert!(!dir.join("A.crop.amba").exists());
    }

    #[test]
    fn failed_export_can_only_undo_its_own_sidecar_changes() {
        let (_temp, dir) = crate::test_dir();
        let file = dir.join("A.crop.amba");
        fs::write(&file, b"saved").unwrap();
        restore_sidecar(&file, None, b"saved").unwrap();
        assert!(!file.exists());
        fs::write(&file, b"saved").unwrap();
        restore_sidecar(&file, Some(b"previous"), b"saved").unwrap();
        assert!(restore_sidecar(&file, None, b"saved").is_err());
        assert!(restore_sidecar(&file, Some(b"older"), b"saved").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"previous");
    }

    #[test]
    fn rejects_stale_invalid_and_unsupported_edits() {
        let (_temp, dir) = crate::test_dir();
        let photo = dir.join("A.edit.jpg");
        let file = dir.join("A.edit.crop.amba");
        fs::write(&photo, "original").unwrap();
        let args = export_args(&photo);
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
            "version: 2\nrecipes: {crop.jpeg: {}, crop.jpg: {}}",
            "version: 2\nrecipes: {crop.jpg: {unknown: true}}",
        ] {
            fs::write(&file, data).unwrap();
            assert!(read(&photo).is_err());
            assert!(save(&photo, &args).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), data);
        }
    }
}
