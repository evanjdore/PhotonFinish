//! Deciding which dots to burn.

use super::picture::Picture;
use super::{Bitmap, Style};

/// How shades of grey are turned into dots, for the styles that have shading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shading {
    /// Fine scattered dots; the method Photon Finish has always used.
    #[default]
    FloydSteinberg,
    /// Smoother than Floyd–Steinberg, spreading each rounding error further.
    Stucki,
    /// Like Stucki with slightly different shares (Jarvis, Judice & Ninke).
    Jarvis,
    /// Crisper and higher in contrast: a quarter of each error is thrown away.
    Atkinson,
    /// A regular grid of dots, like newsprint.
    Ordered,
    /// No shading: darker than middle grey burns, lighter does not.
    Threshold,
}

/// Turn a picture's tones into burn / don't-burn dots, one per pixel.
pub fn dots(picture: &Picture, style: Style, shading: Shading) -> Bitmap {
    let plain = |picture: &Picture| picture.luma.iter().map(|&v| v < 0.5).collect();
    let burn = match (style, shading) {
        (Style::Bold | Style::Outline, _) | (_, Shading::Threshold) => plain(picture),
        (_, Shading::FloydSteinberg) => floyd_steinberg(picture),
        (_, Shading::Stucki) => diffuse(picture, &STUCKI, 42.0),
        (_, Shading::Jarvis) => diffuse(picture, &JARVIS, 48.0),
        (_, Shading::Atkinson) => diffuse(picture, &ATKINSON, 8.0),
        (_, Shading::Ordered) => ordered(picture),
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

/// Where an error-diffusion method sends a dot's rounding error: (steps ahead, rows
/// down, share). Shares are out of the divisor given with the table.
type Shares = [(isize, usize, f32)];

/// Stucki (1981).
const STUCKI: [(isize, usize, f32); 12] = [
    (1, 0, 8.0), (2, 0, 4.0),
    (-2, 1, 2.0), (-1, 1, 4.0), (0, 1, 8.0), (1, 1, 4.0), (2, 1, 2.0),
    (-2, 2, 1.0), (-1, 2, 2.0), (0, 2, 4.0), (1, 2, 2.0), (2, 2, 1.0),
];
/// Jarvis, Judice & Ninke (1976).
const JARVIS: [(isize, usize, f32); 12] = [
    (1, 0, 7.0), (2, 0, 5.0),
    (-2, 1, 3.0), (-1, 1, 5.0), (0, 1, 7.0), (1, 1, 5.0), (2, 1, 3.0),
    (-2, 2, 1.0), (-1, 2, 3.0), (0, 2, 5.0), (1, 2, 3.0), (2, 2, 1.0),
];
/// Bill Atkinson's method from the first Macintosh: only six eighths of the error is
/// passed on, which keeps light and dark areas clean.
const ATKINSON: [(isize, usize, f32); 6] =
    [(1, 0, 1.0), (2, 0, 1.0), (-1, 1, 1.0), (0, 1, 1.0), (1, 1, 1.0), (0, 2, 1.0)];

/// Error diffusion with any table of shares, walking rows in alternating directions as
/// [`floyd_steinberg`] does.
fn diffuse(picture: &Picture, shares: &Shares, divisor: f32) -> Vec<bool> {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let mut tone = picture.luma.clone();
    let mut burn = vec![false; tone.len()];
    for y in 0..height {
        let leftward = y % 2 == 1;
        for step in 0..width {
            let x = if leftward { width - 1 - step } else { step };
            let i = y * width + x;
            let dark = tone[i] < 0.5;
            burn[i] = dark;
            let error = tone[i] - if dark { 0.0 } else { 1.0 };
            for &(ahead, down, share) in shares {
                let nx = x as isize + if leftward { -ahead } else { ahead };
                if nx >= 0 && (nx as usize) < width && y + down < height {
                    tone[(y + down) * width + nx as usize] += error * share / divisor;
                }
            }
        }
    }
    burn
}

/// Ordered dithering against an 8 × 8 Bayer matrix (Bayer, 1973): each dot is compared
/// with a threshold that repeats in a fixed pattern.
fn ordered(picture: &Picture) -> Vec<bool> {
    const BAYER: [[u8; 8]; 8] = [
        [0, 32, 8, 40, 2, 34, 10, 42],
        [48, 16, 56, 24, 50, 18, 58, 26],
        [12, 44, 4, 36, 14, 46, 6, 38],
        [60, 28, 52, 20, 62, 30, 54, 22],
        [3, 35, 11, 43, 1, 33, 9, 41],
        [51, 19, 59, 27, 49, 17, 57, 25],
        [15, 47, 7, 39, 13, 45, 5, 37],
        [63, 31, 55, 23, 61, 29, 53, 21],
    ];
    let width = picture.width as usize;
    picture
        .luma
        .iter()
        .enumerate()
        .map(|(i, &tone)| tone < (BAYER[(i / width) % 8][(i % width) % 8] as f32 + 0.5) / 64.0)
        .collect()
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
            assert_eq!(coverage(&dots(&flat(1.0, 20, 20), style, Shading::default())), 0.0);
            assert_eq!(coverage(&dots(&flat(0.0, 20, 20), style, Shading::default())), 1.0);
        }
    }

    #[test]
    fn photo_dot_density_follows_the_tone() {
        for tone in [0.2f32, 0.5, 0.8] {
            let burned = coverage(&dots(&flat(tone, 100, 100), Style::Photo, Shading::default()));
            assert!((burned - (1.0 - tone as f64)).abs() < 0.02, "tone {tone}: {burned}");
        }
    }

    #[test]
    fn bold_has_no_shading() {
        assert_eq!(coverage(&dots(&flat(0.4, 10, 10), Style::Bold, Shading::default())), 1.0);
        assert_eq!(coverage(&dots(&flat(0.6, 10, 10), Style::Bold, Shading::default())), 0.0);
    }

    #[test]
    fn every_shading_method_follows_the_tone() {
        for shading in [Shading::Stucki, Shading::Jarvis, Shading::Atkinson, Shading::Ordered] {
            assert_eq!(coverage(&dots(&flat(1.0, 40, 40), Style::Photo, shading)), 0.0, "{shading:?}");
            assert_eq!(coverage(&dots(&flat(0.0, 40, 40), Style::Photo, shading)), 1.0, "{shading:?}");
            let light = coverage(&dots(&flat(0.75, 96, 96), Style::Photo, shading));
            let dark = coverage(&dots(&flat(0.25, 96, 96), Style::Photo, shading));
            assert!((0.1..0.4).contains(&light) && (0.6..0.9).contains(&dark), "{shading:?}: {light} {dark}");
        }
        let plain = dots(&flat(0.4, 10, 10), Style::Photo, Shading::Threshold);
        assert_eq!(coverage(&plain), 1.0);
    }
}
