//! Telling the subject of a picture from what is behind it, so the background can be
//! left unburned.
//!
//! The work is done by U²-Net, a neural network trained to find the main subject of a
//! photograph (Qin et al., 2020; Apache-2.0). It looks at a small copy of the picture
//! and answers, for every part of it, how sure it is that the part belongs to the
//! subject. See `resources/README.md` for where the weights come from.

use std::path::Path;

use image::RgbImage;
use tract_onnx::prelude::*;

use super::picture::Picture;

/// How much of each part of a picture is background: 1.0 is background, 0.0 is subject.
#[derive(Clone, Debug)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub away: Vec<f32>,
}

/// Side of the square picture the network is shown, pixels.
const SIDE: usize = 320;
/// How the network's training pictures were centred and scaled, per colour.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
/// A cut-out that keeps less of the picture than this has found no subject.
const LEAST_SUBJECT: f32 = 0.01;

/// The subject-finding network, ready to run.
pub struct Network {
    model: std::sync::Arc<TypedRunnableModel>,
}

impl Network {
    /// Load the network from its file. This takes a moment, so it is done once.
    pub fn from_file(path: &Path) -> Result<Network, String> {
        let model = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|model| model.with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into()))
            .and_then(|model| model.into_optimized())
            .and_then(|model| model.into_runnable())
            .map_err(|_| "The background remover's files are damaged.".to_string())?;
        Ok(Network { model })
    }

    /// Find the background of a picture.
    pub fn background(&self, colours: &RgbImage) -> Result<Mask, String> {
        const NOTHING: &str =
            "Photon Finish could not find a subject to keep in this picture, so the background was left in.";
        let small = image::imageops::resize(colours, SIDE as u32, SIDE as u32, image::imageops::FilterType::Triangle);
        let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, SIDE, SIDE), |(_, c, y, x)| {
            (small.get_pixel(x as u32, y as u32).0[c] as f32 / 255.0 - MEAN[c]) / SPREAD[c]
        })
        .into();
        let outputs = self.model.run(tvec!(input.into())).map_err(|_| NOTHING.to_string())?;
        // The first answer is the network's final one; the rest are its working.
        let subject: Vec<f32> = outputs
            .first()
            .and_then(|answer| answer.to_plain_array_view::<f32>().ok().map(|view| view.iter().copied().collect()))
            .ok_or(NOTHING)?;
        if subject.len() != SIDE * SIDE {
            return Err(NOTHING.into());
        }
        // Stretch the answer to run from 0 to 1, as the network's authors do.
        let low = subject.iter().copied().fold(f32::INFINITY, f32::min);
        let high = subject.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if (high - low).is_nan() || high - low <= 1e-3 {
            return Err(NOTHING.into());
        }
        let away: Vec<f32> = subject.iter().map(|v| 1.0 - (v - low) / (high - low)).collect();
        let kept = away.iter().filter(|&&a| a < 0.5).count() as f32 / away.len() as f32;
        if kept < LEAST_SUBJECT {
            return Err(NOTHING.into());
        }
        Ok(Mask {
            width: SIDE as u32,
            height: SIDE as u32,
            away,
        })
    }
}

impl Mask {
    /// The part of the picture the subject takes up: left, top, right and bottom edges
    /// as fractions of the picture's width and height. `None` when nothing was kept.
    pub fn subject_box(&self) -> Option<[f64; 4]> {
        let (w, h) = (self.width as usize, self.height as usize);
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if self.away[y * w + x] < 0.5 {
                    left = left.min(x);
                    right = right.max(x + 1);
                    top = top.min(y);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        if left >= right || top >= bottom {
            return None;
        }
        // One cell to spare all round: the edge of the subject fades over about that much.
        let (left, top) = (left.saturating_sub(1), top.saturating_sub(1));
        let (right, bottom) = ((right + 1).min(w), (bottom + 1).min(h));
        Some([left as f64 / w as f64, top as f64 / h as f64, right as f64 / w as f64, bottom as f64 / h as f64])
    }
}

impl Picture {
    /// The part of this picture inside a box given as fractions of its width and height
    /// (left, top, right, bottom), as [`Mask::subject_box`] gives it.
    pub fn trimmed(&self, [left, top, right, bottom]: [f64; 4]) -> Picture {
        let x0 = ((left * self.width as f64).floor() as u32).min(self.width - 1);
        let y0 = ((top * self.height as f64).floor() as u32).min(self.height - 1);
        let x1 = ((right * self.width as f64).ceil() as u32).clamp(x0 + 1, self.width);
        let y1 = ((bottom * self.height as f64).ceil() as u32).clamp(y0 + 1, self.height);
        let mut luma = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize);
        for y in y0..y1 {
            let row = (y * self.width) as usize;
            luma.extend_from_slice(&self.luma[row + x0 as usize..row + x1 as usize]);
        }
        Picture {
            width: x1 - x0,
            height: y1 - y0,
            luma,
        }
    }

    /// This picture with its background turned to blank, unburned paper.
    pub fn without(&self, background: &Mask) -> Picture {
        let buffer =
            image::ImageBuffer::<image::Luma<f32>, _>::from_raw(background.width, background.height, background.away.clone())
                .expect("mask dimensions match its data");
        let fitted = image::imageops::resize(&buffer, self.width, self.height, image::imageops::FilterType::Triangle);
        Picture {
            width: self.width,
            height: self.height,
            luma: self
                .luma
                .iter()
                .zip(fitted.into_raw())
                .map(|(&value, away)| value + (1.0 - value) * away.clamp(0.0, 1.0))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_to_the_subject() {
        // The subject fills the middle half across and the lower half down.
        let mut away = vec![1.0f32; 8 * 8];
        for y in 4..8 {
            for x in 2..6 {
                away[y * 8 + x] = 0.0;
            }
        }
        let mask = Mask { width: 8, height: 8, away };
        let found = mask.subject_box().unwrap();
        assert_eq!(found, [1.0 / 8.0, 3.0 / 8.0, 7.0 / 8.0, 1.0]);
        let picture = Picture { width: 80, height: 40, luma: vec![0.5; 80 * 40] };
        let trimmed = picture.trimmed(found);
        assert_eq!((trimmed.width, trimmed.height), (60, 25));
        assert_eq!(trimmed.luma.len(), 60 * 25);
        let nothing = Mask { width: 8, height: 8, away: vec![1.0; 64] };
        assert!(nothing.subject_box().is_none());
    }

    #[test]
    fn a_missing_or_damaged_network_is_refused_politely() {
        let nowhere = std::env::temp_dir().join("photon-finish-no-such-network.onnx");
        assert!(Network::from_file(&nowhere).is_err());
    }

    /// Runs only where the weights have been fetched; they are too large to keep in git.
    #[test]
    fn a_dark_shape_on_a_pale_wall_is_kept_and_the_wall_cleared() {
        let weights = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/u2net.onnx");
        if !weights.is_file() {
            return;
        }
        let network = Network::from_file(&weights).expect("the fetched weights load");
        let picture = RgbImage::from_fn(240, 240, |x, y| {
            let (dx, dy) = (x as f32 - 120.0, y as f32 - 120.0);
            if dx * dx + dy * dy < 60.0 * 60.0 {
                image::Rgb([150, 30, 30])
            } else {
                image::Rgb([225, 225, 215])
            }
        });
        let mask = network.background(&picture).expect("a clear subject");
        let at = |x: usize, y: usize| mask.away[y * SIDE + x];
        assert!(at(SIDE / 2, SIDE / 2) < 0.2, "centre {}", at(SIDE / 2, SIDE / 2));
        assert!(at(8, 8) > 0.8, "corner {}", at(8, 8));
    }

    #[test]
    fn a_cleared_background_becomes_blank_paper() {
        let picture = Picture {
            width: 2,
            height: 1,
            luma: vec![0.2, 0.2],
        };
        let mask = Mask {
            width: 2,
            height: 1,
            away: vec![1.0, 0.0],
        };
        let cut = picture.without(&mask);
        assert!(cut.luma[0] > 0.7 && cut.luma[1] < 0.5, "{:?}", cut.luma);
    }
}
