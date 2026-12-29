//! Telling the subject of a picture from a plain background behind it, so the
//! background can be left unburned.
//!
//! This looks at the colours along the top and sides of the picture, takes those to be
//! the background, and clears everything of those colours that can be reached from the
//! edge. It suits a subject in front of a wall, a sheet of paper or a clear sky. It
//! cannot pick a person out of a busy room.

use image::RgbImage;

use super::picture::Picture;

/// How much of each part of a picture is background: 1.0 is background, 0.0 is subject.
#[derive(Clone, Debug)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub away: Vec<f32>,
}

/// Kinds of background colour looked for along the edge.
const KINDS: usize = 3;
/// A kind seen on less of the edge than this is taken to be the subject poking out.
const SMALLEST_SHARE: f32 = 0.10;
/// How far a colour may be from a background colour and still count, out of 255.
const NEAREST: f32 = 18.0;
const FURTHEST: f32 = 34.0;
/// A cut-out that clears less or more of the picture than this found nothing useful.
/// How much of the top and sides must be background for it to count as plain.
const PLAIN_EDGE: f32 = 0.93;
const LEAST: f32 = 0.15;
const MOST: f32 = 0.92;

/// Find the background of a picture, or `None` when there is no plain one to find.
pub fn background(colours: &RgbImage) -> Option<Mask> {
    let (width, height) = (colours.width() as usize, colours.height() as usize);
    if width < 8 || height < 8 {
        return None;
    }
    let sharp: Vec<[f32; 3]> = colours.pixels().map(|p| p.0.map(f32::from)).collect();
    // Smoothed a little, so that grain and JPEG speckle do not break the background up.
    let soft = smooth(width, height, &sharp);

    // The top and sides. A subject usually stands on the bottom edge.
    let band = (width.min(height) / 50).max(2);
    let mut edge = Vec::new();
    for y in 0..height {
        for x in 0..width {
            if y < band || x < band || x >= width - band {
                edge.push(soft[y * width + x]);
            }
        }
    }
    let kinds = kinds_of(&edge);
    if kinds.is_empty() {
        return None;
    }

    let like_background = |colour: [f32; 3]| kinds.iter().any(|&(centre, reach)| distance(colour, centre) < reach);
    // Spread in from the edges over everything that looks like background.
    let mut away = vec![false; width * height];
    let mut queue = std::collections::VecDeque::new();
    let visit = |x: usize, y: usize, away: &mut Vec<bool>, queue: &mut std::collections::VecDeque<(usize, usize)>| {
        let i = y * width + x;
        if !away[i] && like_background(soft[i]) {
            away[i] = true;
            queue.push_back((x, y));
        }
    };
    for x in 0..width {
        visit(x, 0, &mut away, &mut queue);
        visit(x, height - 1, &mut away, &mut queue);
    }
    for y in 0..height {
        visit(0, y, &mut away, &mut queue);
        visit(width - 1, y, &mut away, &mut queue);
    }
    while let Some((x, y)) = queue.pop_front() {
        if x > 0 {
            visit(x - 1, y, &mut away, &mut queue);
        }
        if x + 1 < width {
            visit(x + 1, y, &mut away, &mut queue);
        }
        if y > 0 {
            visit(x, y - 1, &mut away, &mut queue);
        }
        if y + 1 < height {
            visit(x, y + 1, &mut away, &mut queue);
        }
    }

    let share = away.iter().filter(|&&a| a).count() as f32 / away.len() as f32;
    if !(LEAST..=MOST).contains(&share) {
        return None;
    }
    // A plain background fills the top and sides. If much of the edge was left behind,
    // the picture is busy all over and a cut-out would only take bites out of it.
    let (mut along, mut cleared) = (0.0f32, 0.0f32);
    for y in 0..height {
        for x in 0..width {
            if y < band || x < band || x >= width - band {
                along += 1.0;
                if away[y * width + x] {
                    cleared += 1.0;
                }
            }
        }
    }
    if cleared < PLAIN_EDGE * along {
        return None;
    }

    // Tidy stray specks, then soften the boundary so it does not look cut with scissors.
    let mut amount: Vec<f32> = away.iter().map(|&a| if a { 1.0 } else { 0.0 }).collect();
    for _ in 0..2 {
        amount = average(width, height, &amount).into_iter().map(|v| if v > 0.5 { 1.0 } else { 0.0 }).collect();
    }
    let amount = average(width, height, &amount);
    Some(Mask {
        width: width as u32,
        height: height as u32,
        away: amount,
    })
}

impl Picture {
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

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The few colours that make up most of the edge, each with how far from it still counts.
fn kinds_of(edge: &[[f32; 3]]) -> Vec<([f32; 3], f32)> {
    let brightness = |c: &[f32; 3]| c[0] + c[1] + c[2];
    let mut ordered: Vec<[f32; 3]> = edge.to_vec();
    ordered.sort_by(|a, b| brightness(a).total_cmp(&brightness(b)));
    // Start from a dark, a middling and a light edge colour.
    let mut centres: Vec<[f32; 3]> =
        (0..KINDS).map(|k| ordered[(ordered.len() - 1) * (2 * k + 1) / (2 * KINDS)]).collect();
    let mut owner = vec![0usize; edge.len()];
    for _ in 0..8 {
        for (i, colour) in edge.iter().enumerate() {
            owner[i] = (0..KINDS)
                .min_by(|&a, &b| distance(*colour, centres[a]).total_cmp(&distance(*colour, centres[b])))
                .unwrap_or(0);
        }
        for (k, centre) in centres.iter_mut().enumerate() {
            let mut sum = [0.0f32; 3];
            let mut count = 0.0f32;
            for (colour, _) in edge.iter().zip(&owner).filter(|(_, o)| **o == k) {
                for c in 0..3 {
                    sum[c] += colour[c];
                }
                count += 1.0;
            }
            if count > 0.0 {
                *centre = sum.map(|s| s / count);
            }
        }
    }
    (0..KINDS)
        .filter_map(|k| {
            let own: Vec<f32> =
                edge.iter().zip(&owner).filter(|(_, o)| **o == k).map(|(colour, _)| distance(*colour, centres[k])).collect();
            if (own.len() as f32) < SMALLEST_SHARE * edge.len() as f32 {
                return None;
            }
            let spread = (own.iter().map(|d| d * d).sum::<f32>() / own.len() as f32).sqrt();
            Some((centres[k], (2.5 * spread).clamp(NEAREST, FURTHEST)))
        })
        .collect()
}

/// Each pixel averaged with its eight neighbours.
fn smooth(width: usize, height: usize, pixels: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; pixels.len()];
    for c in 0..3 {
        let plane: Vec<f32> = pixels.iter().map(|p| p[c]).collect();
        for (o, v) in out.iter_mut().zip(average(width, height, &plane)) {
            o[c] = v;
        }
    }
    out
}

fn average(width: usize, height: usize, values: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0f32; values.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0.0;
            let mut count = 0.0;
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    sum += values[ny * width + nx];
                    count += 1.0;
                }
            }
            out[y * width + x] = sum / count;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark red disc on a pale wall that is a little brighter on one side.
    fn disc_on_wall(reaches_bottom: bool) -> RgbImage {
        RgbImage::from_fn(120, 100, |x, y| {
            let (dx, dy) = (x as f32 - 60.0, y as f32 - 50.0);
            let inside = dx * dx + dy * dy < 30.0 * 30.0 || (reaches_bottom && dx.abs() < 25.0 && y > 50);
            if inside {
                image::Rgb([150, 30, 30])
            } else {
                let shade = 200 + (x / 4) as u8;
                image::Rgb([shade, shade, shade - 10])
            }
        })
    }

    fn at(mask: &Mask, x: u32, y: u32) -> f32 {
        mask.away[(y * mask.width + x) as usize]
    }

    #[test]
    fn a_plain_wall_is_cleared_and_the_subject_kept() {
        let mask = background(&disc_on_wall(false)).expect("a plain background");
        assert_eq!(at(&mask, 3, 3), 1.0);
        assert_eq!(at(&mask, 115, 95), 1.0);
        assert_eq!(at(&mask, 60, 50), 0.0);
    }

    #[test]
    fn a_subject_standing_on_the_bottom_edge_is_kept() {
        let mask = background(&disc_on_wall(true)).expect("a plain background");
        assert_eq!(at(&mask, 60, 95), 0.0);
        assert_eq!(at(&mask, 5, 95), 1.0);
    }

    #[test]
    fn a_busy_picture_has_no_background_to_find() {
        // Speckle of every colour, with nothing plain about it.
        let mut seed = 7u32;
        let busy = RgbImage::from_fn(96, 96, |_, _| {
            let mut next = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            };
            image::Rgb([next(), next(), next()])
        });
        // Coarse blocks, so smoothing does not blend it to grey.
        let busy = image::imageops::resize(&busy, 12, 12, image::imageops::FilterType::Nearest);
        let busy = image::imageops::resize(&busy, 96, 96, image::imageops::FilterType::Nearest);
        assert!(background(&busy).is_none());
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
