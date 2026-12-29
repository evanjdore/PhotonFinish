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

/// Which way the head sweeps while it engraves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sweep {
    /// Left and right, working from the front of the piece to the back.
    Across,
    /// Front to back, working from the left of the piece to the right.
    UpAndDown,
}

/// How hard, how fast and in what pattern to burn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Head speed while engraving, mm/min.
    pub speed_mm_min: f64,
    /// Laser power for a burned dot, in the controller's S units (0–1000).
    pub power: f64,
    /// Distance between one sweep and the next, mm. Dots along a sweep stay
    /// [`DOT_MM`] apart whatever this is: finer dots along the way cost no time, while
    /// every extra sweep does.
    pub line_mm: f64,
    /// Extra travel past each end of a sweep, mm, or `None` to size it from the speed.
    pub run_up_mm: Option<f64>,
    /// Burn on the way back as well as on the way out.
    pub both_ways: bool,
    pub sweep: Sweep,
}

impl Settings {
    /// The settings Photon Finish picks when nobody has asked for anything else.
    pub const fn recommended(speed_mm_min: f64, power: f64) -> Settings {
        Settings {
            speed_mm_min,
            power,
            line_mm: DOT_MM,
            run_up_mm: None,
            both_ways: true,
            sweep: Sweep::Across,
        }
    }

    /// Extra travel past each end of a row with the laser off, so the head is at full
    /// speed over the picture and the edges do not burn darker than the middle. Sized
    /// as LightBurn's documentation describes overscan: a share of the speed.
    pub fn overscan_mm(&self) -> f64 {
        self.run_up_mm.unwrap_or((self.speed_mm_min / 60.0 * 0.04).max(1.0))
    }

    /// Dots across and down for a picture that would be `columns` × `rows` dots at
    /// [`DOT_MM`] both ways: the count across the sweeps follows the line spacing.
    pub fn grid(&self, columns: u32, rows: u32) -> (u32, u32) {
        let lines = |dots: u32| ((dots as f64 * DOT_MM / self.line_mm).round() as u32).max(1);
        match self.sweep {
            Sweep::Across => (columns, lines(rows)),
            Sweep::UpAndDown => (lines(columns), rows),
        }
    }

    /// The size of one dot of the grid, mm: (across the picture, down it).
    pub fn pitch(&self) -> (f64, f64) {
        match self.sweep {
            Sweep::Across => (DOT_MM, self.line_mm),
            Sweep::UpAndDown => (self.line_mm, DOT_MM),
        }
    }
}

/// Build the program that engraves `bitmap`, centred on wherever the head starts.
///
/// Sweeps run from the front of the piece to the back (or left to right when sweeping
/// up and down) and alternate direction unless told to burn one way only. The laser
/// runs in Grbl's dynamic power mode (`M4`), in which the beam dims as the head slows
/// and is off when it stops, so a pause can never leave it burning one spot.
pub fn engrave(bitmap: &Bitmap, settings: Settings) -> Program {
    let across = settings.sweep == Sweep::Across;
    let (pitch_x, pitch_y) = settings.pitch();
    let width_mm = bitmap.width as f64 * pitch_x;
    let height_mm = bitmap.height as f64 * pitch_y;
    let overscan = settings.overscan_mm();
    let on = format!("S{:.0}", settings.power);
    // The letter the head moves along during a sweep, and where a sweep's first dot is.
    let (along, first_mm) = if across { ('X', -width_mm / 2.0) } else { ('Y', -height_mm / 2.0) };
    let sweeps = if across { bitmap.height } else { bitmap.width };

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
    // Where the head is: (along the sweep, across the sweeps).
    let mut head = (0.0f64, 0.0f64);
    let mut rightward = true;

    for sweep in 0..sweeps {
        // The dots of this sweep in the order of increasing position, and where the
        // sweep sits on the other axis.
        let (dots, offset): (Vec<bool>, f64) = if across {
            let row = bitmap.height - 1 - sweep;
            (bitmap.row(row).to_vec(), height_mm / 2.0 - (row as f64 + 0.5) * pitch_y)
        } else {
            let column = (0..bitmap.height).rev().map(|row| bitmap.burn[row * bitmap.width + sweep]).collect();
            (column, -width_mm / 2.0 + (sweep as f64 + 0.5) * pitch_x)
        };
        let Some(first) = dots.iter().position(|&b| b) else {
            continue;
        };
        let last = dots.iter().rposition(|&b| b).expect("row has a burned dot");
        let at = |dot: usize| first_mm + dot as f64 * DOT_MM;
        let (start, end) = (at(first), at(last + 1));

        // Where each stretch of same-valued dots ends, in the direction of travel.
        let mut stops: Vec<(f64, bool)> = Vec::new();
        let mut run_start = first;
        for dot in first..=last {
            if dot == last || dots[dot + 1] != dots[run_start] {
                if rightward {
                    stops.push((at(dot + 1), dots[run_start]));
                } else {
                    stops.insert(0, (at(run_start), dots[run_start]));
                }
                run_start = dot + 1;
            }
        }

        let (enter, exit) = if rightward { (start, end) } else { (end, start) };
        let direction = if rightward { 1.0 } else { -1.0 };
        let run_up = enter - direction * overscan;
        let run_out = exit + direction * overscan;

        if across {
            lines.push(format!("G0 X{} Y{}", number(run_up), number(offset)));
        } else {
            lines.push(format!("G0 X{} Y{}", number(offset), number(run_up)));
        }
        lines.push(format!("G1 {along}{} S0", number(enter)));
        for (stop, burn) in stops {
            lines.push(format!("{along}{} {}", number(stop), if burn { &on } else { "S0" }));
        }
        lines.push(format!("{along}{} S0", number(run_out)));

        travel_mm += (run_up - head.0).hypot(offset - head.1);
        burn_mm += (end - start) + 2.0 * overscan;
        head = (run_out, offset);
        rows_burned += 1;
        if settings.both_ways {
            rightward = !rightward;
        }
    }

    lines.push("M5".into());
    lines.push("G0 X0 Y0".into());
    // Forget the temporary origin so the next job starts clean.
    lines.push("G92.1".into());
    travel_mm += head.0.hypot(head.1);

    let (run_x, run_y) = if across { (overscan, 0.0) } else { (0.0, overscan) };
    Program {
        lines,
        width_mm,
        height_mm,
        reach_x_mm: width_mm / 2.0 + run_x,
        reach_y_mm: height_mm / 2.0 + run_y,
        seconds: burn_mm / settings.speed_mm_min * 60.0
            + travel_mm / RAPID_MM_MIN * 60.0
            + rows_burned as f64 * TURNAROUND_SECS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::testing::replay;

    const SETTINGS: Settings = Settings::recommended(2500.0, 1000.0);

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

    /// A fingerprint of a program's text (FNV-1a), to notice any change in it.
    fn fingerprint(lines: &[String]) -> u64 {
        let mut hash = 0xcbf29ce484222325u64;
        for byte in lines.join("\n").bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    fn shaded() -> Bitmap {
        crate::art::dither::dots(
            &crate::art::picture::Picture {
                width: 90,
                height: 60,
                luma: (0..5400).map(|i| ((i % 90) as f32 / 89.0 + (i / 90) as f32 / 59.0) / 2.0).collect(),
            },
            crate::art::Style::Photo,
            crate::art::dither::Shading::FloydSteinberg,
        )
    }

    /// Recorded before the advanced settings existed. If these change, a job with
    /// nothing changed from "recommended" no longer engraves as it used to.
    #[test]
    fn recommended_settings_engrave_exactly_as_before() {
        assert_eq!(fingerprint(&engrave(&speckled(61, 40), SETTINGS).lines), 0xeb15cc6308579039);
        assert_eq!(fingerprint(&engrave(&shaded(), SETTINGS).lines), 0xad7304f02b6dfe65);
    }

    /// Every X and Y a program names, to check it stays within its stated reach.
    fn stays_within_reach(program: &Program) {
        for line in &program.lines {
            for word in line.split_whitespace() {
                if let Some(x) = word.strip_prefix('X').and_then(|v| v.parse::<f64>().ok()) {
                    assert!(x.abs() <= program.reach_x_mm + 0.005, "{line}");
                }
                if let Some(y) = word.strip_prefix('Y').and_then(|v| v.parse::<f64>().ok()) {
                    assert!(y.abs() <= program.reach_y_mm + 0.005, "{line}");
                }
            }
        }
    }

    fn burned_count(bitmap: &Bitmap) -> f64 {
        bitmap.burn.iter().filter(|&&b| b).count() as f64
    }

    #[test]
    fn sweeping_up_and_down_burns_the_same_dots_along_columns() {
        let bitmap = speckled(40, 30);
        let settings = Settings { sweep: Sweep::UpAndDown, ..SETTINGS };
        let program = engrave(&bitmap, settings);
        stays_within_reach(&program);
        assert!(program.reach_y_mm > program.height_mm / 2.0, "the run-up is front to back");
        assert_eq!(program.reach_x_mm, program.width_mm / 2.0);
        let sim = replay(program.lines);
        assert!(sim.burns().iter().all(|b| b.from[0] == b.to[0]), "burns run along a column");
        assert!((sim.burn_distance() - burned_count(&bitmap) * DOT_MM).abs() < 1e-6);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
    }

    #[test]
    fn one_way_sweeps_all_run_the_same_direction() {
        let bitmap = Bitmap { width: 10, height: 4, burn: vec![true; 40] };
        let sim = replay(engrave(&bitmap, Settings { both_ways: false, ..SETTINGS }).lines);
        assert!(sim.burns().iter().all(|b| b.to[0] > b.from[0]));
        assert_eq!(sim.burns().len(), 4);
    }

    #[test]
    fn line_spacing_sets_how_far_apart_the_sweeps_are() {
        let bitmap = Bitmap { width: 10, height: 5, burn: vec![true; 50] };
        let program = engrave(&bitmap, Settings { line_mm: 0.2, ..SETTINGS });
        assert!((program.height_mm - 1.0).abs() < 1e-9 && (program.width_mm - 1.0).abs() < 1e-9);
        let sim = replay(program.lines);
        let mut rows: Vec<f64> = sim.burns().iter().map(|b| b.from[1]).collect();
        rows.dedup();
        assert_eq!(rows.len(), 5);
        assert!((rows[1] - rows[0] - 0.2).abs() < 1e-9, "{rows:?}");
        assert_eq!(Settings { line_mm: 0.2, ..SETTINGS }.grid(100, 80), (100, 40));
        assert_eq!(Settings { line_mm: 0.2, sweep: Sweep::UpAndDown, ..SETTINGS }.grid(100, 80), (50, 80));
    }

    #[test]
    fn a_run_up_set_by_hand_is_used_as_given() {
        let bitmap = speckled(30, 10);
        let program = engrave(&bitmap, Settings { run_up_mm: Some(0.0), ..SETTINGS });
        assert_eq!(program.reach_x_mm, program.width_mm / 2.0);
        stays_within_reach(&program);
        let wide = engrave(&bitmap, Settings { run_up_mm: Some(7.5), ..SETTINGS });
        assert_eq!(wide.reach_x_mm, wide.width_mm / 2.0 + 7.5);
        stays_within_reach(&wide);
    }

    #[test]
    fn extra_passes_repeat_the_whole_engraving() {
        let bitmap = speckled(30, 20);
        let once = engrave(&bitmap, SETTINGS);
        let thrice = once.clone().repeated(3);
        assert!(thrice.seconds > once.seconds * 2.9);
        stays_within_reach(&thrice);
        let sim = replay(thrice.lines);
        assert!((sim.burn_distance() - 3.0 * burned_count(&bitmap) * DOT_MM).abs() < 1e-6);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
        assert_eq!(once.clone().repeated(1).lines, once.lines);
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
        let slow = Settings::recommended(300.0, 1000.0);
        let fast = Settings::recommended(5000.0, 1000.0);
        assert_eq!(slow.overscan_mm(), 1.0);
        assert!(fast.overscan_mm() > 3.0);
    }
}
