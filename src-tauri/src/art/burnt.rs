//! A likeness of the finished engraving: how dark each part should come out, given
//! how the engraver is driven.
//!
//! This is a simple model, not a measurement. Each sweep of the laser leaves a line
//! whose darkness falls off either side of its middle like a bell curve the width of
//! the laser's spot. Lines closer together than the spot overlap and darken; lines
//! further apart leave pale gaps. How dark a line is follows the energy it puts
//! down — power over speed, times the number of passes — compared with what the
//! material table recommends, which is taken to give a good dark mark.

use super::Bitmap;
use crate::job::raster::DOT_MM;

/// How far from the middle of a line the burn fades, mm (the standard deviation of the
/// bell curve). The Comgo Z1's spot is stated as about 0.08 mm across.
const SPOT_SIGMA_MM: f64 = 0.04;
/// How quickly more energy saturates to full dark. With the recommended settings and
/// lines 0.1 mm apart, a solid area comes out about 85 % dark.
const SATURATION: f64 = 1.9;
/// The most pixels worked out before the picture is scaled for the screen.
const MOST_PIXELS: usize = 12_000_000;

/// What is needed to picture a finished engraving.
#[derive(Clone, Debug)]
pub struct Burn {
    /// The dots as engraved, one per laser spot.
    pub dots: Bitmap,
    /// The size of one dot, mm: (across the picture, down it).
    pub pitch: (f64, f64),
    /// Sweeps run front to back rather than side to side.
    pub up_and_down: bool,
    /// Energy put down compared with the recommended settings: 1 is as recommended.
    pub strength: f64,
    /// Lines followed like a pen rather than swept: no gaps between rows to show.
    pub drawn: bool,
}

/// Energy compared with the recommended settings.
pub fn strength(speed: f64, power: f64, passes: u32, usual_speed: f64, usual_power: f64) -> f64 {
    let usual = usual_power / usual_speed.max(1.0);
    if usual <= 0.0 {
        return 1.0;
    }
    (power / speed.max(1.0)) * passes as f64 / usual
}

/// How dark a spot comes out, 0 to 1, for a share of a full dose of energy.
fn darkness(dose: f64) -> f64 {
    1.0 - (-SATURATION * dose).exp()
}

/// The finished look as a grey picture, dark where burned, at most `max_side` pixels
/// wide or tall, as a PNG.
pub fn picture(burn: &Burn, max_side: u32) -> Vec<u8> {
    let image = render(burn);
    let (width_mm, height_mm) = (burn.dots.width as f64 * burn.pitch.0, burn.dots.height as f64 * burn.pitch.1);
    let scale = max_side as f64 / width_mm.max(height_mm).max(1e-6);
    let image = image::imageops::resize(
        &image,
        ((width_mm * scale).round() as u32).max(1),
        ((height_mm * scale).round() as u32).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encoding a PNG to memory cannot fail");
    png
}

/// The finished look on a grid fine enough to show each line: one pixel per dot along
/// a sweep and several across it. The pixels are not square; [`picture`] squares them.
fn render(burn: &Burn) -> image::GrayImage {
    let dots = &burn.dots;
    let shade = |dark: f64| (255.0 * (1.0 - dark.clamp(0.0, 1.0))).round() as u8;
    if burn.drawn || dots.width == 0 || dots.height == 0 {
        let ink = shade(darkness(burn.strength));
        let pixels = dots.burn.iter().map(|&b| if b { ink } else { 255 }).collect();
        return image::GrayImage::from_raw(dots.width as u32, dots.height as u32, pixels).expect("sizes match");
    }
    // Lines and the dots along them, whichever way the laser sweeps.
    let (lines, along, line_mm) = if burn.up_and_down {
        (dots.width, dots.height, burn.pitch.0)
    } else {
        (dots.height, dots.width, burn.pitch.1)
    };
    let burned = |line: usize, dot: usize| if burn.up_and_down { dots.burn[dot * dots.width + line] } else { dots.burn[line * dots.width + dot] };
    let mut slices = ((line_mm / 0.025).ceil() as usize).clamp(1, 8);
    while slices > 1 && lines * slices * along > MOST_PIXELS {
        slices -= 1;
    }
    // How much each nearby line adds at each slice across a line. Scaled so that solid
    // lines 0.1 mm apart add up to a full dose on average.
    let peak = DOT_MM / (SPOT_SIGMA_MM * (2.0 * std::f64::consts::PI).sqrt());
    const NEAR: isize = 3;
    let weights: Vec<Vec<f64>> = (0..slices)
        .map(|slice| {
            let offset = ((slice as f64 + 0.5) / slices as f64 - 0.5) * line_mm;
            (-NEAR..=NEAR)
                .map(|neighbour| {
                    let away = offset - neighbour as f64 * line_mm;
                    peak * (-away * away / (2.0 * SPOT_SIGMA_MM * SPOT_SIGMA_MM)).exp()
                })
                .collect()
        })
        .collect();
    let (width, height) = if burn.up_and_down { (lines * slices, along) } else { (along, lines * slices) };
    let mut image = image::GrayImage::from_pixel(width as u32, height as u32, image::Luma([255]));
    for line in 0..lines {
        for (slice, weights) in weights.iter().enumerate() {
            for dot in 0..along {
                let mut dose = 0.0;
                for (index, weight) in weights.iter().enumerate() {
                    let other = line as isize + index as isize - NEAR;
                    if other >= 0 && (other as usize) < lines && burned(other as usize, dot) {
                        dose += weight;
                    }
                }
                if dose > 0.0 {
                    let (x, y) = if burn.up_and_down { (line * slices + slice, dot) } else { (dot, line * slices + slice) };
                    image.put_pixel(x as u32, y as u32, image::Luma([shade(darkness(dose * burn.strength))]));
                }
            }
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(pitch: (f64, f64), strength: f64) -> Burn {
        Burn {
            dots: Bitmap { width: 40, height: 40, burn: vec![true; 1600] },
            pitch,
            up_and_down: false,
            strength,
            drawn: false,
        }
    }

    /// Average darkness away from the edges, 0 (blank) to 1 (black).
    fn average(burn: &Burn) -> f64 {
        let image = render(burn);
        let (w, h) = (image.width(), image.height());
        let mut total = 0.0;
        let mut count = 0.0;
        for y in h / 4..h * 3 / 4 {
            for x in w / 4..w * 3 / 4 {
                total += 1.0 - image.get_pixel(x, y).0[0] as f64 / 255.0;
                count += 1.0;
            }
        }
        total / count
    }

    #[test]
    fn recommended_settings_give_a_good_dark_mark() {
        let dark = average(&solid((0.1, 0.1), 1.0));
        assert!((0.75..0.95).contains(&dark), "{dark}");
    }

    #[test]
    fn more_energy_is_darker_and_less_is_lighter() {
        let usual = average(&solid((0.1, 0.1), 1.0));
        assert!(average(&solid((0.1, 0.1), 0.4)) < usual - 0.2);
        assert!(average(&solid((0.1, 0.1), 3.0)) > usual);
        assert_eq!(strength(3000.0, 600.0, 1, 3000.0, 600.0), 1.0);
        assert_eq!(strength(1500.0, 600.0, 2, 3000.0, 600.0), 4.0);
        assert_eq!(strength(3000.0, 300.0, 1, 3000.0, 600.0), 0.5);
    }

    #[test]
    fn lines_further_apart_leave_pale_gaps_and_closer_ones_darken() {
        let usual = average(&solid((0.1, 0.1), 1.0));
        assert!(average(&solid((0.1, 0.3), 1.0)) < usual - 0.2);
        assert!(average(&solid((0.1, 0.05), 1.0)) > usual);
        // Wide spacing shows as stripes: the darkest and palest rows differ a lot.
        let image = render(&solid((0.1, 0.3), 1.0));
        let column: Vec<u8> = (image.height() / 4..image.height() * 3 / 4).map(|y| image.get_pixel(20, y).0[0]).collect();
        assert!(column.iter().max().unwrap() - column.iter().min().unwrap() > 120);
    }

    #[test]
    fn nothing_burned_stays_blank_and_the_picture_keeps_its_shape() {
        let mut blank = solid((0.1, 0.2), 1.0);
        blank.dots.burn = vec![false; 1600];
        assert!(render(&blank).pixels().all(|p| p.0[0] == 255));
        // 4 mm wide by 8 mm tall.
        let png = picture(&blank, 400);
        let shown = image::load_from_memory(&png).unwrap();
        assert_eq!((shown.width(), shown.height()), (200, 400));
        let mut sideways = solid((0.2, 0.1), 1.0);
        sideways.up_and_down = true;
        let shown = image::load_from_memory(&picture(&sideways, 400)).unwrap();
        assert_eq!((shown.width(), shown.height()), (400, 200));
    }
}
