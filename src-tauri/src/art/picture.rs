//! Loading a photo and getting its tones ready for the laser.

use image::{DynamicImage, ImageDecoder, ImageReader};
use std::path::Path;

/// Longest side kept in memory. Engravings are at most 4000 dots across (400 mm at
/// 0.1 mm), so nothing is lost.
const MAX_SIDE: u32 = 4000;

/// A picture as brightness only: 0.0 is black, 1.0 is white.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub luma: Vec<f32>,
}

/// Open an image file as brightness only.
pub fn load(path: &Path) -> Result<Picture, String> {
    open(path).map(|image| from_image(&image))
}

/// Open an image file, turned the right way up and no larger than needed. Errors are
/// sentences for the person, not for a programmer.
pub fn open(path: &Path) -> Result<DynamicImage, String> {
    const UNREADABLE: &str =
        "Photon Finish could not open that picture. Try a JPEG or PNG file.";
    let reader = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| UNREADABLE.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|_| {
        let heic = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"));
        if heic {
            "That picture is in the iPhone's HEIC format, which Photon Finish cannot open yet. \
             Save or export it as a JPEG first."
                .to_string()
        } else {
            UNREADABLE.to_string()
        }
    })?;
    // Phone photos are stored sideways with a note saying which way is up.
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| UNREADABLE.to_string())?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > MAX_SIDE {
        image = image.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    Ok(image)
}

/// Brightness of each pixel, with see-through areas treated as white (unburned).
pub fn from_image(image: &DynamicImage) -> Picture {
    let rgba = image.to_rgba8();
    let luma = rgba
        .pixels()
        .map(|p| {
            let [r, g, b, a] = p.0.map(|c| c as f32 / 255.0);
            let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            grey * a + (1.0 - a)
        })
        .collect();
    Picture {
        width: rgba.width(),
        height: rgba.height(),
        luma,
    }
}

impl Picture {
    /// Height divided by width.
    pub fn aspect(&self) -> f64 {
        self.height as f64 / self.width as f64
    }

    /// Scale to exactly `width` × `height` dots.
    pub fn resized(&self, width: u32, height: u32) -> Picture {
        let buffer = image::ImageBuffer::<image::Luma<f32>, _>::from_raw(self.width, self.height, self.luma.clone())
            .expect("picture dimensions match its data");
        let scaled = image::imageops::resize(&buffer, width, height, image::imageops::FilterType::CatmullRom);
        Picture {
            width,
            height,
            luma: scaled.into_raw().into_iter().map(|v| v.clamp(0.0, 1.0)).collect(),
        }
    }

    /// Stretch the tones so the darkest part of the photo is black and the lightest is
    /// white, ignoring the most extreme 1% at each end. A flat, grey photo engraves as a
    /// flat, grey smudge without this.
    pub fn auto_levels(&mut self) {
        let mut sorted = self.luma.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |fraction: f64| sorted[((sorted.len() - 1) as f64 * fraction) as usize];
        let (low, high) = (at(0.01), at(0.99));
        if high - low < 0.05 {
            return;
        }
        for v in &mut self.luma {
            *v = ((*v - low) / (high - low)).clamp(0.0, 1.0);
        }
    }

    /// Make the whole picture darker (positive steps) or lighter (negative steps).
    pub fn shift_tone(&mut self, steps: f32) {
        if steps == 0.0 {
            return;
        }
        let gamma = 1.35f32.powf(steps);
        for v in &mut self.luma {
            *v = v.powf(gamma);
        }
    }

    /// Push tones away from middle grey (positive steps) or toward it (negative).
    pub fn shift_contrast(&mut self, steps: f32) {
        if steps == 0.0 {
            return;
        }
        let gain = 1.3f32.powf(steps);
        for v in &mut self.luma {
            *v = (0.5 + (*v - 0.5) * gain).clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(values: &[f32]) -> Picture {
        Picture {
            width: values.len() as u32,
            height: 1,
            luma: values.to_vec(),
        }
    }

    #[test]
    fn transparent_pixels_count_as_white() {
        let mut image = image::RgbaImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        image.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        let picture = from_image(&DynamicImage::ImageRgba8(image));
        assert_eq!(picture.luma, [1.0, 0.0]);
    }

    #[test]
    fn auto_levels_uses_the_full_range() {
        let values: Vec<f32> = (0..=100).map(|i| 0.4 + 0.2 * i as f32 / 100.0).collect();
        let mut picture = flat(&values);
        picture.auto_levels();
        assert_eq!(picture.luma[0], 0.0);
        assert_eq!(picture.luma[100], 1.0);
        assert!((picture.luma[50] - 0.5).abs() < 0.02);
    }

    #[test]
    fn auto_levels_leaves_a_blank_picture_alone() {
        let mut picture = flat(&[0.9; 10]);
        picture.auto_levels();
        assert_eq!(picture.luma, [0.9; 10]);
    }

    #[test]
    fn tone_steps_darken_and_lighten() {
        let mut darker = flat(&[0.0, 0.5, 1.0]);
        darker.shift_tone(1.0);
        assert!(darker.luma[1] < 0.5);
        assert_eq!((darker.luma[0], darker.luma[2]), (0.0, 1.0));
        let mut lighter = flat(&[0.5]);
        lighter.shift_tone(-1.0);
        assert!(lighter.luma[0] > 0.5);
    }

    #[test]
    fn resizing_gives_the_requested_size() {
        let picture = flat(&[0.0, 1.0, 0.0, 1.0]).resized(8, 3);
        assert_eq!((picture.width, picture.height, picture.luma.len()), (8, 3, 24));
    }
}
