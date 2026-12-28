//! Engraving a drawing by following its lines, the way a pen plotter would.

use super::raster::Settings;
use super::{number, Program};
use crate::art::outline::Drawing;

/// Travel speed with the laser off, for the time estimate only, mm/min.
const RAPID_MM_MIN: f64 = 6000.0;
/// Time lost slowing down and setting off again at each line, for the estimate only.
const PER_LINE_SECS: f64 = 0.2;

/// Build the program that engraves `drawing`, centred on wherever the head starts.
///
/// Lines are taken in an order that keeps the head from wandering: after each one, the
/// nearest end of any remaining line comes next. As in raster engraving, the laser runs
/// in Grbl's dynamic power mode (`M4`), so it dims on tight corners and is off whenever
/// the head stops.
pub fn engrave(drawing: &Drawing, settings: Settings) -> Program {
    let (half_w, half_h) = (drawing.width_mm / 2.0, drawing.height_mm / 2.0);
    // Centre on the start position and flip to the engraver's upward y.
    let mut waiting: Vec<Vec<[f64; 2]>> = drawing
        .strokes
        .iter()
        .filter(|stroke| stroke.len() >= 2)
        .map(|stroke| stroke.iter().map(|p| [p[0] - half_w, half_h - p[1]]).collect())
        .collect();

    let mut lines = vec![
        "G21".to_string(),
        "G90".into(),
        // Call the starting spot (0, 0) so the picture is centred on it.
        "G92 X0 Y0".into(),
        "M4 S0".into(),
        format!("G1 F{:.0}", settings.speed_mm_min),
    ];
    let on = format!("S{:.0}", settings.power);
    let mut head = [0.0f64, 0.0];
    let (mut burn_mm, mut travel_mm, mut count) = (0.0, 0.0, 0usize);

    while !waiting.is_empty() {
        let distance = |p: [f64; 2]| (p[0] - head[0]).hypot(p[1] - head[1]);
        let (index, backwards, gap) = waiting
            .iter()
            .enumerate()
            .flat_map(|(i, stroke)| [(i, false, distance(stroke[0])), (i, true, distance(stroke[stroke.len() - 1]))])
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .expect("there is a line left");
        let mut stroke = waiting.swap_remove(index);
        if backwards {
            stroke.reverse();
        }

        lines.push(format!("G0 X{} Y{} S0", number(stroke[0][0]), number(stroke[0][1])));
        travel_mm += gap;
        let mut previous = (number(stroke[0][0]), number(stroke[0][1]));
        let mut first = true;
        for pair in stroke.windows(2) {
            let (x, y) = (number(pair[1][0]), number(pair[1][1]));
            burn_mm += (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            if (&x, &y) == (&previous.0, &previous.1) {
                continue;
            }
            // Only say what changed: shorter lines keep the board's buffer fuller.
            let mut line = String::from(if first { "G1" } else { "" });
            if x != previous.0 {
                line.push_str(&format!("{}X{x}", if line.is_empty() { "" } else { " " }));
            }
            if y != previous.1 {
                line.push_str(&format!("{}Y{y}", if line.is_empty() { "" } else { " " }));
            }
            if first {
                line.push_str(&format!(" {on}"));
                first = false;
            }
            lines.push(line);
            previous = (x, y);
        }
        head = stroke[stroke.len() - 1];
        count += 1;
    }

    lines.push("M5".into());
    lines.push("G0 X0 Y0".into());
    // Forget the temporary origin so the next job starts clean.
    lines.push("G92.1".into());
    travel_mm += head[0].hypot(head[1]);

    Program {
        lines,
        width_mm: drawing.width_mm,
        height_mm: drawing.height_mm,
        reach_x_mm: half_w,
        seconds: burn_mm / settings.speed_mm_min * 60.0
            + travel_mm / RAPID_MM_MIN * 60.0
            + count as f64 * PER_LINE_SECS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::testing::replay;

    const SETTINGS: Settings = Settings {
        speed_mm_min: 2500.0,
        power: 800.0,
    };

    fn drawing() -> Drawing {
        Drawing {
            width_mm: 40.0,
            height_mm: 20.0,
            strokes: vec![
                // A square, a diagonal, and a far-off short line.
                vec![[5.0, 5.0], [15.0, 5.0], [15.0, 15.0], [5.0, 15.0], [5.0, 5.0]],
                vec![[20.0, 2.0], [30.0, 12.0]],
                vec![[38.0, 18.0], [35.0, 18.0]],
            ],
        }
    }

    #[test]
    fn burns_exactly_the_lines_of_the_drawing() {
        let drawing = drawing();
        let sim = replay(engrave(&drawing, SETTINGS).lines);
        assert!((sim.burn_distance() - drawing.length_mm()).abs() < 0.05, "{}", sim.burn_distance());
        for burn in sim.burns() {
            assert_eq!(burn.power, 800.0);
            for [x, y] in [burn.from, burn.to] {
                assert!(x.abs() <= 20.0 + 1e-6 && y.abs() <= 10.0 + 1e-6, "outside the picture: {x}, {y}");
            }
        }
    }

    #[test]
    fn the_picture_is_centred_and_the_right_way_up() {
        let drawing = Drawing {
            width_mm: 40.0,
            height_mm: 20.0,
            // Along the top edge, left half.
            strokes: vec![vec![[0.0, 0.0], [20.0, 0.0]]],
        };
        let sim = replay(engrave(&drawing, SETTINGS).lines);
        let burns = sim.burns();
        assert_eq!(burns.len(), 1);
        let mut ends = [burns[0].from, burns[0].to];
        ends.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(ends, [[-20.0, 10.0], [0.0, 10.0]]);
    }

    #[test]
    fn the_head_comes_back_to_where_it_started() {
        let sim = replay(engrave(&drawing(), SETTINGS).lines);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
    }

    #[test]
    fn nearby_lines_are_done_together() {
        // Two lines near the start and one far away: the far one must come last.
        let drawing = Drawing {
            width_mm: 100.0,
            height_mm: 10.0,
            strokes: vec![
                vec![[52.0, 5.0], [55.0, 5.0]],
                vec![[98.0, 5.0], [95.0, 5.0]],
                vec![[56.0, 5.0], [59.0, 5.0]],
            ],
        };
        let sim = replay(engrave(&drawing, SETTINGS).lines);
        let starts: Vec<f64> = sim.burns().iter().map(|b| b.from[0]).collect();
        assert_eq!(starts, [2.0, 6.0, 45.0]);
    }

    #[test]
    fn an_empty_drawing_burns_nothing() {
        let empty = Drawing {
            width_mm: 10.0,
            height_mm: 10.0,
            strokes: Vec::new(),
        };
        let sim = replay(engrave(&empty, SETTINGS).lines);
        assert_eq!(sim.burn_distance(), 0.0);
    }

    #[test]
    fn following_lines_is_much_quicker_than_filling() {
        let program = engrave(&drawing(), SETTINGS);
        assert!(program.seconds > 1.0 && program.seconds < 10.0, "{}", program.seconds);
    }
}
