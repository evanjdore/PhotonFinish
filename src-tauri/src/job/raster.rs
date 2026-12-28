//! Engraving a grid of dots by sweeping the laser back and forth, one row at a time.

use super::{number, Program};
use crate::art::Bitmap;

/// Distance between rows and between dots: the Comgo Z1's stated accuracy (manual,
/// "Parameters": engraving accuracy 0.1 mm).
pub const DOT_MM: f64 = 0.1;

/// Travel speed with the laser off, for the time estimate only, mm/min.
const RAPID_MM_MIN: f64 = 6000.0;
/// Time the head spends turning around at the end of each row, for the estimate only.
const TURNAROUND_SECS: f64 = 0.15;

/// How hard and how fast to burn.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Head speed while engraving, mm/min.
    pub speed_mm_min: f64,
    /// Laser power for a burned dot, in the controller's S units (0–1000).
    pub power: f64,
}

impl Settings {
    /// Extra travel past each end of a row with the laser off, so the head is at full
    /// speed over the picture and the edges do not burn darker than the middle. Sized
    /// as LightBurn's documentation describes overscan: a share of the speed.
    pub fn overscan_mm(&self) -> f64 {
        (self.speed_mm_min / 60.0 * 0.04).max(1.0)
    }
}

/// Build the program that engraves `bitmap`, centred on wherever the head starts.
///
/// Rows run bottom to top and alternate direction. The laser runs in Grbl's dynamic
/// power mode (`M4`), in which the beam dims as the head slows and is off when it stops,
/// so a pause can never leave it burning one spot.
pub fn engrave(bitmap: &Bitmap, settings: Settings) -> Program {
    let width_mm = bitmap.width as f64 * DOT_MM;
    let height_mm = bitmap.height as f64 * DOT_MM;
    let left = -width_mm / 2.0;
    let overscan = settings.overscan_mm();
    let on = format!("S{:.0}", settings.power);

    let mut lines = vec![
        "G21".to_string(),
        "G90".into(),
        // Call the starting spot (0, 0) so the picture is centred on it.
        "G92 X0 Y0".into(),
        "M4 S0".into(),
        format!("G1 F{:.0}", settings.speed_mm_min),
    ];
    let mut burn_mm = 0.0;
    let mut travel_mm = 0.0;
    let mut rows_burned = 0usize;
    let mut head = (0.0f64, 0.0f64);
    let mut rightward = true;

    for row in (0..bitmap.height).rev() {
        let dots = bitmap.row(row);
        let Some(first) = dots.iter().position(|&b| b) else {
            continue;
        };
        let last = dots.iter().rposition(|&b| b).expect("row has a burned dot");
        let y = height_mm / 2.0 - (row as f64 + 0.5) * DOT_MM;
        let x_at = |column: usize| left + column as f64 * DOT_MM;
        let (start, end) = (x_at(first), x_at(last + 1));

        // Where each stretch of same-valued dots ends, in the direction of travel.
        let mut stops: Vec<(f64, bool)> = Vec::new();
        let mut run_start = first;
        for column in first..=last {
            if column == last || dots[column + 1] != dots[run_start] {
                if rightward {
                    stops.push((x_at(column + 1), dots[run_start]));
                } else {
                    stops.insert(0, (x_at(run_start), dots[run_start]));
                }
                run_start = column + 1;
            }
        }

        let (enter, exit) = if rightward { (start, end) } else { (end, start) };
        let direction = if rightward { 1.0 } else { -1.0 };
        let run_up = enter - direction * overscan;
        let run_out = exit + direction * overscan;

        lines.push(format!("G0 X{} Y{}", number(run_up), number(y)));
        lines.push(format!("G1 X{} S0", number(enter)));
        for (x, burn) in stops {
            lines.push(format!("X{} {}", number(x), if burn { &on } else { "S0" }));
        }
        lines.push(format!("X{} S0", number(run_out)));

        travel_mm += (run_up - head.0).hypot(y - head.1);
        burn_mm += (end - start) + 2.0 * overscan;
        head = (run_out, y);
        rows_burned += 1;
        rightward = !rightward;
    }

    lines.push("M5".into());
    lines.push("G0 X0 Y0".into());
    // Forget the temporary origin so the next job starts clean.
    lines.push("G92.1".into());
    travel_mm += head.0.hypot(head.1);

    Program {
        lines,
        width_mm,
        height_mm,
        reach_x_mm: width_mm / 2.0 + overscan,
        seconds: burn_mm / settings.speed_mm_min * 60.0
            + travel_mm / RAPID_MM_MIN * 60.0
            + rows_burned as f64 * TURNAROUND_SECS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::testing::replay;

    const SETTINGS: Settings = Settings {
        speed_mm_min: 2500.0,
        power: 1000.0,
    };

    /// A repeatable scatter of dots with blank rows, blank edges and long runs.
    fn speckled(width: usize, height: usize) -> Bitmap {
        let mut seed = 0x2545F491u32;
        let mut burn = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let blank = y % 7 == 3 || x < 2 || (10..14).contains(&x) && y % 2 == 0;
                burn.push(!blank && seed % 3 != 0);
            }
        }
        Bitmap { width, height, burn }
    }

    /// Rebuild the picture from where the pretend engraver had its beam on.
    fn burned_dots(bitmap: &Bitmap, burns: &[crate::machine::simulator::Burn]) -> Vec<bool> {
        let left = -(bitmap.width as f64) * DOT_MM / 2.0;
        let top = bitmap.height as f64 * DOT_MM / 2.0;
        let mut dots = vec![false; bitmap.burn.len()];
        for burn in burns {
            assert_eq!(burn.from[1], burn.to[1], "burns run along a row");
            let row = ((top - burn.from[1]) / DOT_MM - 0.5).round() as usize;
            let a = ((burn.from[0].min(burn.to[0]) - left) / DOT_MM).round() as usize;
            let b = ((burn.from[0].max(burn.to[0]) - left) / DOT_MM).round() as usize;
            for column in a..b {
                assert!(!dots[row * bitmap.width + column], "dot burned twice");
                dots[row * bitmap.width + column] = true;
            }
        }
        dots
    }

    #[test]
    fn the_engraver_burns_exactly_the_dots_in_the_picture() {
        let bitmap = speckled(61, 40);
        let program = engrave(&bitmap, SETTINGS);
        let sim = replay(program.lines);
        assert_eq!(burned_dots(&bitmap, &sim.burns()), bitmap.burn);
        assert!(sim.burns().iter().all(|b| b.power == 1000.0));
    }

    #[test]
    fn the_head_returns_to_where_it_started() {
        let sim = replay(engrave(&speckled(30, 30), SETTINGS).lines);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9, "ended at {x}, {y}");
    }

    #[test]
    fn rows_alternate_direction() {
        let bitmap = Bitmap {
            width: 10,
            height: 4,
            burn: vec![true; 40],
        };
        let sim = replay(engrave(&bitmap, SETTINGS).lines);
        let directions: Vec<bool> = sim.burns().iter().map(|b| b.to[0] > b.from[0]).collect();
        assert_eq!(directions, [true, false, true, false]);
    }

    #[test]
    fn the_head_never_strays_past_the_stated_reach() {
        let bitmap = speckled(80, 25);
        let program = engrave(&bitmap, SETTINGS);
        for line in &program.lines {
            for word in line.split_whitespace() {
                if let Some(x) = word.strip_prefix('X').and_then(|v| v.parse::<f64>().ok()) {
                    // Coordinates are written to the nearest 0.01 mm.
                    assert!(x.abs() <= program.reach_x_mm + 0.005, "{line}");
                }
                if let Some(y) = word.strip_prefix('Y').and_then(|v| v.parse::<f64>().ok()) {
                    assert!(y.abs() <= program.height_mm / 2.0, "{line}");
                }
            }
        }
    }

    #[test]
    fn a_blank_picture_makes_a_harmless_program() {
        let bitmap = Bitmap {
            width: 5,
            height: 5,
            burn: vec![false; 25],
        };
        let program = engrave(&bitmap, SETTINGS);
        assert_eq!(replay(program.lines).burn_distance(), 0.0);
    }

    #[test]
    fn the_time_estimate_is_about_right_for_a_solid_square() {
        // 20 mm square: 200 rows of 20 mm (+ run-up) at 2500 mm/min is roughly 110 s.
        let bitmap = Bitmap {
            width: 200,
            height: 200,
            burn: vec![true; 40_000],
        };
        let program = engrave(&bitmap, SETTINGS);
        assert!((100.0..150.0).contains(&program.seconds), "{}", program.seconds);
    }

    #[test]
    fn overscan_grows_with_speed_but_never_vanishes() {
        let slow = Settings { speed_mm_min: 300.0, power: 1000.0 };
        let fast = Settings { speed_mm_min: 5000.0, power: 1000.0 };
        assert_eq!(slow.overscan_mm(), 1.0);
        assert!(fast.overscan_mm() > 3.0);
    }
}
