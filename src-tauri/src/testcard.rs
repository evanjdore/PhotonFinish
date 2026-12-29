//! A test card: one engraving that shows, on a scrap of the material, what different
//! powers and speeds come out like, how small lettering and how fine a line can be, and
//! whether sizes come out true.
//!
//! Unlike a picture, which is engraved at one speed and one power, every dot of the card
//! has its own. The card is laid out in millimetres, its lettering and rules are drawn
//! as a design, and the squares and patches are then filled in dot by dot.

use serde::{Deserialize, Serialize};

use crate::art::design;
use crate::job::raster::DOT_MM;
use crate::job::{number, Program};

/// Which card to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Just the power and speed squares, fewer of them: quick, and fits on an offcut.
    Small,
    /// Every panel.
    Full,
}

/// One square of the power and speed panel: where it is on the card, each from 0 to 1
/// from the top-left, and what it was burned with.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Square {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub speed_mm_min: f64,
    pub power_percent: f64,
}

pub struct Card {
    pub program: Program,
    /// How the card should come out, dark where burned, as a PNG.
    pub preview: Vec<u8>,
    pub squares: Vec<Square>,
    /// The longest run-up past the ends of a sweep, mm.
    pub run_up_mm: f64,
}

/// Dots per millimetre.
const PER_MM: f64 = 1.0 / DOT_MM;
/// The fastest and slowest a square is ever burned, mm/min.
const FASTEST: f64 = 6000.0;
const SLOWEST: f64 = 100.0;
/// Travel speed with the laser off, and the pause at each end of a sweep, for the
/// time estimate only.
const RAPID_MM_MIN: f64 = 6000.0;
const TURNAROUND_SECS: f64 = 0.15;

/// A square or patch of the card, millimetres from the top-left.
#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// What every dot is burned with: power in the controller's S units (0 is not burned)
/// and speed in mm/min.
struct Dots {
    columns: usize,
    rows: usize,
    power: Vec<u16>,
    speed: Vec<f32>,
}

impl Dots {
    /// Fill an area, asking `burn(column, row)` (counted within the area) for each dot.
    fn fill(&mut self, area: Area, power: f64, speed: f64, burn: impl Fn(usize, usize) -> bool) {
        let edge = |mm: f64, most: usize| ((mm * PER_MM).round().max(0.0) as usize).min(most);
        let (left, right) = (edge(area.x, self.columns), edge(area.x + area.w, self.columns));
        let (top, bottom) = (edge(area.y, self.rows), edge(area.y + area.h, self.rows));
        for row in top..bottom {
            for column in left..right {
                let at = row * self.columns + column;
                let on = burn(column - left, row - top);
                self.power[at] = if on { power.round().clamp(0.0, 1000.0) as u16 } else { 0 };
                self.speed[at] = speed as f32;
            }
        }
    }
}

/// The speeds down the side of the power and speed panel, fastest first, set around
/// the speed recommended for the material, which is always one of them.
fn speeds(kind: Kind, usual: f64) -> Vec<f64> {
    let tidy = |speed: f64| ((speed / 50.0).round() * 50.0).clamp(SLOWEST, FASTEST);
    // Above the usual speed there may be little room before the fastest the head goes.
    let top = (2.0f64).min(FASTEST / usual).max(1.0);
    let factors: Vec<f64> = match kind {
        Kind::Full => vec![top, top.sqrt(), 1.0, 0.75, 0.5],
        Kind::Small => vec![top.sqrt(), 1.0, 0.6],
    };
    let mut speeds: Vec<f64> = factors.into_iter().map(|factor| tidy(usual * factor)).collect();
    speeds.dedup();
    speeds
}

/// The powers across the top of the panel, percent.
fn powers(kind: Kind) -> Vec<f64> {
    match kind {
        Kind::Full => (1..=10).map(|step| step as f64 * 10.0).collect(),
        Kind::Small => (1..=5).map(|step| step as f64 * 20.0).collect(),
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A threshold pattern for shading: dot (x, y) burns when the tone is above it.
fn shade(x: usize, y: usize) -> f64 {
    const PATTERN: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (PATTERN[y % 4][x % 4] as f64 + 0.5) / 16.0
}

/// Make the card for a material whose recommended settings are `usual_speed` (mm/min)
/// and `usual_power` (percent). `heading` and `date` are engraved across the top.
pub fn make(kind: Kind, heading: &str, date: &str, usual_speed: f64, usual_power: f64) -> Result<Card, String> {
    let full = kind == Kind::Full;
    let speeds = speeds(kind, usual_speed);
    let powers = powers(kind);

    // ---- Layout, millimetres ------------------------------------------------
    const MARGIN: f64 = 3.0;
    const FONT: &str = r#"font-family="Arial, Helvetica, sans-serif""#;
    let (square_w, square_h, gap_x, gap_y) = (10.0, 8.0, 2.6, 2.0);
    let header_h = if full { 10.0 } else { 12.0 };
    let grid_left = MARGIN + 16.0;
    let grid_top = MARGIN + header_h + 3.0 + 15.0;
    let grid_w = powers.len() as f64 * (square_w + gap_x) - gap_x;
    let grid_h = speeds.len() as f64 * (square_h + gap_y) - gap_y;
    let width = grid_left + grid_w + 2.0 + MARGIN;
    let panel_top = MARGIN + header_h + 3.0;
    let panel_bottom = grid_top + grid_h + 2.0;
    let band_top = panel_bottom + 3.0;
    let band_h = 40.0;
    let height = if full { band_top + band_h + MARGIN } else { panel_bottom + MARGIN };

    let mut art = String::new();
    let mut put = |piece: String| art.push_str(&piece);
    let frame = |x: f64, y: f64, w: f64, h: f64| format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="1.5" fill="none" stroke="black" stroke-width="0.3"/>"#);
    let title = |x: f64, y: f64, text: &str| format!(r#"<text x="{x}" y="{y}" {FONT} font-size="3.2" font-weight="bold">{text}</text>"#);

    put(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}mm" height="{height}mm" viewBox="0 0 {width} {height}">"#));
    // A solid edge with white inside it, so the drawing is exactly the size of the card.
    put(format!(r#"<rect x="0" y="0" width="{width}" height="{height}" rx="3" fill="black"/>"#));
    put(format!(r#"<rect x="0.4" y="0.4" width="{}" height="{}" rx="2.6" fill="white"/>"#, width - 0.8, height - 0.8));

    // The heading.
    put(frame(MARGIN, MARGIN, width - 2.0 * MARGIN, header_h));
    if full {
        put(format!(r#"<text x="{}" y="{}" {FONT} font-size="4.6" font-weight="bold">{} · {}</text>"#, MARGIN + 2.5, MARGIN + 6.7, escaped(heading), escaped(date)));
    } else {
        put(format!(r#"<text x="{}" y="{}" {FONT} font-size="3.4" font-weight="bold">{}</text>"#, MARGIN + 2.0, MARGIN + 5.0, escaped(heading)));
        put(format!(r#"<text x="{}" y="{}" {FONT} font-size="2.8">{}</text>"#, MARGIN + 2.0, MARGIN + 9.6, escaped(date)));
    }

    // Power and speed.
    put(frame(MARGIN, panel_top, width - 2.0 * MARGIN, panel_bottom - panel_top));
    put(title(MARGIN + 2.0, panel_top + 5.5, if full { "Power across, speed down (mm per minute)" } else { "Power across, speed down" }));
    for (column, power) in powers.iter().enumerate() {
        let middle = grid_left + column as f64 * (square_w + gap_x) + square_w / 2.0;
        put(format!(r#"<text x="{middle}" y="{}" {FONT} font-size="2.6" text-anchor="middle">{power:.0}%</text>"#, grid_top - 2.0));
    }
    for (row, speed) in speeds.iter().enumerate() {
        let middle = grid_top + row as f64 * (square_h + gap_y) + square_h / 2.0;
        put(format!(r#"<text x="{}" y="{}" {FONT} font-size="2.6" text-anchor="end">{speed:.0}</text>"#, grid_left - 2.0, middle + 0.9));
    }

    // The panels along the bottom of the full card.
    let lettering = Area { x: MARGIN, y: band_top, w: 41.0, h: band_h };
    let thickness = Area { x: 46.0, y: band_top, w: 24.0, h: band_h };
    let spacing = Area { x: 72.0, y: band_top, w: 25.0, h: band_h };
    let shading = Area { x: 99.0, y: band_top, w: width - MARGIN - 99.0, h: band_h };
    let mut patches: Vec<(Area, usize)> = Vec::new();
    let mut tones: Vec<(Area, f64)> = Vec::new();
    if full {
        for panel in [lettering, thickness, spacing, shading] {
            put(frame(panel.x, panel.y, panel.w, panel.h));
        }
        put(title(lettering.x + 2.0, band_top + 5.5, "Lettering"));
        let mut baseline = band_top + 8.0;
        for (size, sample) in [(2.0, "2 mm ABCDE abcde 123"), (3.0, "3 mm ABCDE abc 123"), (4.0, "4 mm ABCDE 123"), (5.0, "5 mm ABC 123"), (6.0, "6 mm ABC 12")] {
            baseline += size * 0.8 + 1.4;
            put(format!(r#"<text x="{}" y="{baseline:.2}" {FONT} font-size="{size}">{sample}</text>"#, lettering.x + 2.0));
        }

        put(title(thickness.x + 2.0, band_top + 5.5, "Lines, mm"));
        for (index, thick) in [0.1, 0.2, 0.3, 0.5, 0.75, 1.0].into_iter().enumerate() {
            let y = band_top + 11.0 + index as f64 * 5.0;
            put(format!(r#"<rect x="{}" y="{:.2}" width="12" height="{thick}" fill="black"/>"#, thickness.x + 2.0, y - thick / 2.0));
            put(format!(r#"<text x="{}" y="{:.2}" {FONT} font-size="2.4">{thick}</text>"#, thickness.x + 16.0, y + 0.85));
        }

        put(title(spacing.x + 2.0, band_top + 5.5, "Spacing, mm"));
        for (index, every) in [1usize, 2, 3, 4].into_iter().enumerate() {
            let patch = Area {
                x: spacing.x + 2.5 + (index % 2) as f64 * 11.0,
                y: band_top + 8.5 + (index / 2) as f64 * 15.5,
                w: 9.0,
                h: 10.0,
            };
            put(format!(r#"<text x="{}" y="{}" {FONT} font-size="2.4" text-anchor="middle">{}</text>"#, patch.x + patch.w / 2.0, patch.y + patch.h + 3.0, number(every as f64 * DOT_MM)));
            patches.push((patch, every));
        }

        put(title(shading.x + 2.0, band_top + 5.5, "Shading, and a ruler in cm"));
        let strip_left = shading.x + 2.5;
        for step in 0..10 {
            tones.push((Area { x: strip_left + step as f64 * 4.0, y: band_top + 8.5, w: 4.0, h: 10.0 }, (step + 1) as f64 / 10.0));
        }
        put(format!(r#"<text x="{strip_left}" y="{}" {FONT} font-size="2.4">light</text>"#, band_top + 21.8));
        put(format!(r#"<text x="{}" y="{}" {FONT} font-size="2.4" text-anchor="end">dark</text>"#, strip_left + 40.0, band_top + 21.8));
        let rule = band_top + 31.0;
        put(format!(r#"<rect x="{strip_left}" y="{rule}" width="40" height="0.25" fill="black"/>"#));
        for tick in 0..=40 {
            let tall = if tick % 10 == 0 { 3.5 } else if tick % 5 == 0 { 2.4 } else { 1.4 };
            put(format!(r#"<rect x="{:.2}" y="{:.2}" width="0.2" height="{tall}" fill="black"/>"#, strip_left + tick as f64 - 0.1, rule - tall));
        }
        for centimetre in 0..=4 {
            put(format!(r#"<text x="{}" y="{}" {FONT} font-size="2.4" text-anchor="middle">{centimetre}</text>"#, strip_left + centimetre as f64 * 10.0, rule + 3.6));
        }
    }
    put("</svg>".into());

    // ---- Dots ---------------------------------------------------------------
    let columns = (width * PER_MM).round() as usize;
    let rows = (height * PER_MM).round() as usize;
    let drawn = design::read(art.as_bytes())?.picture(columns as u32, rows as u32);
    let usual_s = (usual_power * 10.0).clamp(0.0, 1000.0);
    let mut dots = Dots {
        columns,
        rows,
        power: drawn.luma.iter().map(|&light| if light < 0.5 { usual_s.round() as u16 } else { 0 }).collect(),
        speed: vec![usual_speed as f32; columns * rows],
    };

    let mut squares = Vec::new();
    for (row, &speed) in speeds.iter().enumerate() {
        for (column, &power) in powers.iter().enumerate() {
            let area = Area {
                x: grid_left + column as f64 * (square_w + gap_x),
                y: grid_top + row as f64 * (square_h + gap_y),
                w: square_w,
                h: square_h,
            };
            dots.fill(area, power * 10.0, speed, |_, _| true);
            squares.push(Square {
                left: area.x / width,
                top: area.y / height,
                width: area.w / width,
                height: area.h / height,
                speed_mm_min: speed,
                power_percent: power,
            });
        }
    }
    for (patch, every) in patches {
        dots.fill(patch, usual_s, usual_speed, |_, row| row % every == 0);
    }
    for (patch, tone) in tones {
        dots.fill(patch, usual_s, usual_speed, |column, row| tone > shade(column, row));
    }

    let (program, run_up_mm) = engrave(&dots);
    Ok(Card {
        preview: picture(&dots, usual_speed, usual_s),
        program,
        squares,
        run_up_mm,
    })
}

/// How the card should come out: darker where more energy lands, as a PNG.
fn picture(dots: &Dots, usual_speed: f64, usual_s: f64) -> Vec<u8> {
    let usual = (usual_s / usual_speed.max(1.0)).max(1e-9);
    let pixels = dots
        .power
        .iter()
        .zip(&dots.speed)
        .map(|(&power, &speed)| {
            if power == 0 {
                return 255u8;
            }
            // The recommended settings come out a good dark brown, not yet black.
            let dose = (power as f64 / (speed as f64).max(1.0)) / usual;
            let dark = 1.0 - (-1.6 * dose).exp();
            (255.0 * (1.0 - dark)).round() as u8
        })
        .collect();
    let image = image::GrayImage::from_raw(dots.columns as u32, dots.rows as u32, pixels).expect("the card's dots match its size");
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encoding a PNG to memory cannot fail");
    png
}

/// The run-up past each end of a sweep at a speed, as for a picture.
fn run_up(speed: f64) -> f64 {
    (speed / 60.0 * 0.04).max(1.0)
}

/// The program that burns the dots, centred on wherever the head starts: sweeps left
/// and right from the front of the card to the back, each stretch at its own power and
/// speed. The laser runs in Grbl's dynamic power mode, as for a picture.
fn engrave(dots: &Dots) -> (Program, f64) {
    let width_mm = dots.columns as f64 * DOT_MM;
    let height_mm = dots.rows as f64 * DOT_MM;
    let at = |dot: usize| -width_mm / 2.0 + dot as f64 * DOT_MM;
    let mut lines = vec!["G21".to_string(), "G90".into(), "G92 X0 Y0".into(), "M4 S0".into(), "G1 F1000".into()];
    let (mut seconds, mut widest_run_up) = (0.0, 0.0f64);
    let mut head = (0.0f64, 0.0f64);
    let mut rightward = true;

    for row in (0..dots.rows).rev() {
        let power = &dots.power[row * dots.columns..(row + 1) * dots.columns];
        let speed = &dots.speed[row * dots.columns..(row + 1) * dots.columns];
        let Some(first) = power.iter().position(|&p| p > 0) else {
            continue;
        };
        let last = power.iter().rposition(|&p| p > 0).expect("the row has a burned dot");
        // A blank stretch moves at the speed of the burn that follows it, so the head
        // is already at that speed when the burn begins.
        let same = |a: usize, b: usize| power[a] == power[b] && (power[a] == 0 || speed[a] == speed[b]);
        // Stretches of like dots, as (first dot, one past the last, power).
        let mut runs: Vec<(usize, usize, u16)> = Vec::new();
        let mut start = first;
        for dot in first..=last {
            if dot == last || !same(dot + 1, start) {
                runs.push((start, dot + 1, power[start]));
                start = dot + 1;
            }
        }
        // The speed of each stretch: its own if burned, else that of the next burned
        // stretch in the direction of travel.
        let order: Vec<usize> = if rightward { (0..runs.len()).collect() } else { (0..runs.len()).rev().collect() };
        let mut feeds = vec![0.0f64; runs.len()];
        let mut ahead = 0.0;
        for &index in order.iter().rev() {
            if runs[index].2 > 0 {
                ahead = speed[runs[index].0] as f64;
            }
            feeds[index] = ahead;
        }

        let offset = height_mm / 2.0 - (row as f64 + 0.5) * DOT_MM;
        let (enter, exit) = if rightward { (at(first), at(last + 1)) } else { (at(last + 1), at(first)) };
        let direction = if rightward { 1.0 } else { -1.0 };
        let (first_feed, last_feed) = (feeds[order[0]], feeds[*order.last().expect("a burned row has a stretch")]);
        let (run_in, run_out) = (enter - direction * run_up(first_feed), exit + direction * run_up(last_feed));
        widest_run_up = widest_run_up.max(run_up(first_feed)).max(run_up(last_feed));

        lines.push(format!("G0 X{} Y{}", number(run_in), number(offset)));
        lines.push(format!("G1 X{} S0 F{first_feed:.0}", number(enter)));
        let mut feed = first_feed;
        for &index in &order {
            let (from, to, s) = runs[index];
            let stop = if rightward { at(to) } else { at(from) };
            let change = if feeds[index] != feed { format!(" F{:.0}", feeds[index]) } else { String::new() };
            feed = feeds[index];
            lines.push(format!("X{} S{s}{change}", number(stop)));
            seconds += (to - from) as f64 * DOT_MM / feed * 60.0;
        }
        lines.push(format!("X{} S0", number(run_out)));

        seconds += (run_in - head.0).hypot(offset - head.1) / RAPID_MM_MIN * 60.0;
        seconds += run_up(first_feed) / first_feed * 60.0 + run_up(last_feed) / last_feed * 60.0 + TURNAROUND_SECS;
        head = (run_out, offset);
        rightward = !rightward;
    }

    lines.push("M5".into());
    lines.push("G0 X0 Y0".into());
    lines.push("G92.1".into());
    seconds += head.0.hypot(head.1) / RAPID_MM_MIN * 60.0;
    let program = Program {
        lines,
        width_mm,
        height_mm,
        reach_x_mm: width_mm / 2.0 + widest_run_up,
        reach_y_mm: height_mm / 2.0,
        seconds,
    };
    (program, widest_run_up)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::testing::replay;

    #[test]
    fn the_recommended_speed_is_always_on_the_card() {
        for usual in [300.0, 800.0, 2500.0, 5000.0] {
            for kind in [Kind::Small, Kind::Full] {
                let speeds = speeds(kind, usual);
                assert!(speeds.contains(&usual), "{usual}: {speeds:?}");
                assert!(speeds.windows(2).all(|pair| pair[0] > pair[1]), "{speeds:?}");
                assert!(speeds.iter().all(|&speed| (SLOWEST..=FASTEST).contains(&speed)));
            }
        }
    }

    #[test]
    fn every_square_is_burned_at_its_own_power_and_the_head_comes_back() {
        let card = make(Kind::Small, "Wood board · 5 watt laser", "December 29, 2026", 2500.0, 100.0).unwrap();
        assert_eq!(card.squares.len(), 15);
        let (width, height) = (card.program.width_mm, card.program.height_mm);
        assert_eq!(card.program.lines.iter().rev().find(|l| l.starts_with('M')).map(String::as_str), Some("M5"));
        let sim = replay(card.program.lines.clone());
        let burns = sim.burns();
        // Nothing is burned off the card.
        for burn in &burns {
            for end in [burn.from, burn.to] {
                assert!(end[0].abs() <= width / 2.0 + 1e-6 && end[1].abs() <= height / 2.0 + 1e-6, "{burn:?}");
            }
        }
        // Through the middle of each square the laser was on at that square's power.
        for square in &card.squares {
            let x = (square.left + square.width / 2.0 - 0.5) * width;
            let y = (0.5 - square.top - square.height / 2.0) * height;
            let through = burns.iter().find(|burn| (burn.from[1] - y).abs() < 0.06 && burn.from[0].min(burn.to[0]) <= x && x <= burn.from[0].max(burn.to[0]));
            assert_eq!(through.map(|burn| burn.power), Some(square.power_percent * 10.0), "{square:?}");
        }
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "ended at {x}, {y}");
        // Each speed on the card is asked for somewhere in the program.
        for speed in speeds(Kind::Small, 2500.0) {
            assert!(card.program.lines.iter().any(|line| line.ends_with(&format!("F{speed:.0}"))), "{speed}");
        }
    }

    #[test]
    fn the_full_card_has_every_panel_and_fits_the_engraver() {
        let card = make(Kind::Full, "Stainless steel · 10 watt laser", "September 29, 2026", 600.0, 100.0).unwrap();
        assert_eq!(card.squares.len(), 50);
        assert!(card.program.width_mm < 160.0 && card.program.height_mm < 140.0);
        assert!(card.program.seconds > 60.0);
        assert!(!card.preview.is_empty());
    }
}
