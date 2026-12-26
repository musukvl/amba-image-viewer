use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde::Serialize;

use crate::photoshot;

fn histogram_cache() -> &'static Mutex<HashMap<PathBuf, (String, Histogram)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (String, Histogram)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn invalidate_all() {
    if let Ok(mut guard) = histogram_cache().lock() {
        guard.clear();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Histogram {
    pub red: Vec<u32>,
    pub green: Vec<u32>,
    pub blue: Vec<u32>,
    pub luminance: Vec<u32>,
}

fn empty_bins() -> Vec<u32> {
    vec![0; 256]
}

pub fn image_histogram(path: &Path) -> Result<Histogram, String> {
    let viewable = photoshot::resolve_viewable_path(path)?;
    let stamp = crate::folder_cache::path_stamp(&viewable);
    if let Ok(guard) = histogram_cache().lock() {
        if let Some((cached_stamp, histogram)) = guard.get(&viewable) {
            if cached_stamp == &stamp {
                return Ok(histogram.clone());
            }
        }
    }
    // Close the source before CPU-heavy decoding, including on network shares.
    let bytes = crate::photo_io::bytes(&viewable)
        .map_err(|err| crate::folders::io_error_message(err, &viewable))?;
    let image = image::load_from_memory(&bytes).map_err(|err| {
        if photoshot::is_arw_path(path) || photoshot::is_arw_path(&photoshot::display_image_path(path))
        {
            format!("ARW cannot be rendered: {err}")
        } else {
            format!("JPEG cannot be decoded: {err}")
        }
    })?;
    drop(bytes);
    let rgb = image.into_rgb8();
    let (width, height) = rgb.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    let step = if pixels > 2_000_000 { 2 } else { 1 };
    let mut red = empty_bins();
    let mut green = empty_bins();
    let mut blue = empty_bins();
    let mut luminance = empty_bins();
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let pixel = rgb.get_pixel(x, y).0;
            red[pixel[0] as usize] += 1;
            green[pixel[1] as usize] += 1;
            blue[pixel[2] as usize] += 1;
            let luma = ((u32::from(pixel[0]) * 299
                + u32::from(pixel[1]) * 587
                + u32::from(pixel[2]) * 114)
                / 1000) as usize;
            luminance[luma.min(255)] += 1;
        }
    }
    let histogram = Histogram {
        red,
        green,
        blue,
        luminance,
    };
    if let Ok(mut guard) = histogram_cache().lock() {
        if guard.len() >= 128 { guard.clear(); }
        guard.insert(viewable, (stamp, histogram.clone()));
    }
    Ok(histogram)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn histogram_counts_solid_color_pixels() {
        let dir = std::env::temp_dir().join("amba-histogram-solid");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("red.jpg");
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 10, 10]))
            .save(&path)
            .unwrap();
        let histogram = image_histogram(&path).unwrap();
        assert_eq!(histogram.red.len(), 256);
        assert!(histogram.red[200] > 0);
        assert_eq!(histogram.red.iter().sum::<u32>(), 64);
    }

    #[test]
    fn undecodable_jpeg_reports_an_error() {
        let dir = std::env::temp_dir().join("amba-histogram-bad");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.jpg");
        fs::write(&path, b"not-a-jpeg").unwrap();
        let err = image_histogram(&path).unwrap_err();
        assert!(err.contains("JPEG cannot be decoded") || err.contains("cannot"));
    }
}
