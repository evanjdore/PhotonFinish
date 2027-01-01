//! Turning a picture into something a laser can draw.
//!
//! A diode laser either marks a spot or it does not, so every picture ends up as a
//! [`Bitmap`] of burn / don't-burn dots. [`picture`] loads and tones the photo and
//! [`dither`] decides the dots. The exception is the Outline style, where [`outline`]
//! finds lines for the laser to follow instead.

pub mod burnt;
pub mod cutout;
pub mod design;
pub mod dither;
pub mod outline;
pub mod picture;
pub mod sketch;
pub mod studio3;

use serde::{Deserialize, Serialize};

/// How the picture should be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Shading built from fine scattered dots. Best for photographs.
    Photo,
    /// Solid black and white with no shading. Best for logos, text and clip art.
    Bold,
    /// Lines only, like a pen drawing. Quick to engrave.
    Outline,
    /// A pencil drawing of a photograph, made by a small neural network.
    Sketch,
}

/// A grid of dots, one per laser spot. `true` means burn.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top-left.
    pub burn: Vec<bool>,
}

impl Bitmap {
    pub fn row(&self, y: usize) -> &[bool] {
        &self.burn[y * self.width..(y + 1) * self.width]
    }

    /// A PNG of the dots, dark where the laser will burn, at most `max_side` pixels wide
    /// or tall.
    pub fn to_png(&self, max_side: u32) -> Vec<u8> {
        let pixels = self.burn.iter().map(|&b| if b { 0u8 } else { 255 }).collect();
        let mut image = image::GrayImage::from_raw(self.width as u32, self.height as u32, pixels)
            .expect("bitmap dimensions match its data");
        let longest = image.width().max(image.height());
        if longest > max_side {
            let scale = max_side as f64 / longest as f64;
            image = image::imageops::resize(
                &image,
                ((image.width() as f64 * scale).round() as u32).max(1),
                ((image.height() as f64 * scale).round() as u32).max(1),
                image::imageops::FilterType::Triangle,
            );
        }
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encoding a PNG to memory cannot fail");
        png
    }
}
