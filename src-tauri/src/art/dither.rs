//! Deciding which dots to burn.

use super::picture::Picture;
use super::{Bitmap, Style};

/// Turn a picture's tones into burn / don't-burn dots, one per pixel.
pub fn dots(picture: &Picture, style: Style) -> Bitmap {
    let burn = match style {
        Style::Photo | Style::Sketch => floyd_steinberg(picture),
        Style::Bold | Style::Outline => picture.luma.iter().map(|&v| v < 0.5).collect(),
    };
    Bitmap {
        width: picture.width as usize,
        height: picture.height as usize,
        burn,
    }
}

/// Floyd–Steinberg error diffusion (Floyd & Steinberg, 1976): each dot is rounded to
/// black or white and the rounding error is shared among its unvisited neighbours, so
/// the density of dots follows the tone. Rows are walked in alternating directions to
/// avoid the diagonal "worm" patterns a single direction leaves.
fn floyd_steinberg(picture: &Picture) -> Vec<bool> {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let mut tone = picture.luma.clone();
    let mut burn = vec![false; tone.len()];
    for y in 0..height {
        let leftward = y % 2 == 1;
        for step in 0..width {
            let x = if leftward { width - 1 - step } else { step };
            let i = y * width + x;
            let old = tone[i];
            let dark = old < 0.5;
            burn[i] = dark;
            let error = old - if dark { 0.0 } else { 1.0 };
            let ahead: isize = if leftward { -1 } else { 1 };
            let mut share = |dx: isize, dy: usize, weight: f32| {
                let nx = x as isize + dx;
                if nx >= 0 && (nx as usize) < width && y + dy < height {
                    tone[(y + dy) * width + nx as usize] += error * weight;
                }
            };
            share(ahead, 0, 7.0 / 16.0);
            share(-ahead, 1, 3.0 / 16.0);
            share(0, 1, 5.0 / 16.0);
            share(ahead, 1, 1.0 / 16.0);
        }
    }
    burn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(tone: f32, width: u32, height: u32) -> Picture {
        Picture {
            width,
            height,
            luma: vec![tone; (width * height) as usize],
        }
    }

    fn coverage(bitmap: &Bitmap) -> f64 {
        bitmap.burn.iter().filter(|&&b| b).count() as f64 / bitmap.burn.len() as f64
    }

    #[test]
    fn white_burns_nothing_and_black_burns_everything() {
        for style in [Style::Photo, Style::Bold] {
            assert_eq!(coverage(&dots(&flat(1.0, 20, 20), style)), 0.0);
            assert_eq!(coverage(&dots(&flat(0.0, 20, 20), style)), 1.0);
        }
    }

    #[test]
    fn photo_dot_density_follows_the_tone() {
        for tone in [0.2f32, 0.5, 0.8] {
            let burned = coverage(&dots(&flat(tone, 100, 100), Style::Photo));
            assert!((burned - (1.0 - tone as f64)).abs() < 0.02, "tone {tone}: {burned}");
        }
    }

    #[test]
    fn bold_has_no_shading() {
        assert_eq!(coverage(&dots(&flat(0.4, 10, 10), Style::Bold)), 1.0);
        assert_eq!(coverage(&dots(&flat(0.6, 10, 10), Style::Bold)), 0.0);
    }
}
