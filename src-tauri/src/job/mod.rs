//! Turning dots or lines into the moves the engraver makes.
//!
//! Every program is written relative to where the laser head is when it starts, with the
//! picture centred on that spot. The person lines the head up over the middle of their
//! piece and never sees a coordinate.

pub mod raster;
pub mod vector;

/// A finished set of instructions for the engraver.
#[derive(Clone, Debug)]
pub struct Program {
    /// G-code, one instruction per entry.
    pub lines: Vec<String>,
    /// Size of the engraved picture, millimetres.
    pub width_mm: f64,
    pub height_mm: f64,
    /// How far the head travels left or right of centre, including the run-up at the
    /// end of each line.
    pub reach_x_mm: f64,
    /// How far the head travels in front of or behind centre, likewise.
    pub reach_y_mm: f64,
    /// A rough running time.
    pub seconds: f64,
}

/// Lines every engraving program opens with (units, origin, laser mode, speed) and
/// closes with (laser off, return, forget the origin).
const OPENING: usize = 5;
const CLOSING: usize = 3;

impl Program {
    /// The same engraving done `passes` times over, for a deeper mark. Each pass ends
    /// wherever it ends and the next begins with its own move to the first line, so the
    /// moves in between can simply be said again.
    pub fn repeated(mut self, passes: u32) -> Program {
        if passes <= 1 || self.lines.len() <= OPENING + CLOSING {
            return self;
        }
        let closing = self.lines.split_off(self.lines.len() - CLOSING);
        let body = self.lines.split_off(OPENING);
        for _ in 0..passes {
            self.lines.extend(body.iter().cloned());
        }
        self.lines.extend(closing);
        self.seconds *= passes as f64;
        self
    }
}

/// Speed for moving the head with the laser off while showing the outline, mm/min.
const FRAME_SPEED: f64 = 3000.0;

/// Power of the faint dot that can be shown while tracing the outline, in the
/// controller's S units (0–1000): 1 % of full power. On the real engraver 3 % was
/// plainly visible and judged too bright.
pub const FAINT_DOT_POWER: f64 = 10.0;
/// Power of the dot kept on while the head is still, for lining a piece up under it:
/// 0.1 % of full power, the least the controller can be asked for. Dimmer than the
/// tracing dot because it rests on one spot. Whether the laser lights at all this low
/// has to be seen on the real engraver; raise it a step at a time if it stays dark.
pub const STANDING_DOT_POWER: f64 = 1.0;
/// The most the faint dot may ever be, whatever asks for it: 3 % of full power.
pub const FAINT_DOT_LIMIT: f64 = 30.0;

/// Moves that trace the edge of a `width` × `height` mm box centred on the head, ending
/// back where they began.
///
/// With `dot_power` the laser is on, very dimly, along the edge only, so the dot can be
/// seen on the piece: in Grbl's dynamic mode (`M4`) the beam is off whenever the head is
/// still, the trips to and from the edge are travel moves, and the program ends by
/// switching the laser off. A power above [`FAINT_DOT_LIMIT`] is refused.
pub fn frame(width_mm: f64, height_mm: f64, dot_power: Option<f64>) -> Result<Vec<String>, String> {
    let Some(power) = dot_power else {
        return Ok(dark_frame(width_mm, height_mm));
    };
    // Written so that a power that is not a number at all is refused too.
    if !(power > 0.0 && power <= FAINT_DOT_LIMIT) {
        return Err("The faint dot cannot be made that bright.".into());
    }
    let (w, h) = (number(width_mm), number(height_mm));
    let (half_w, half_h) = (number(width_mm / 2.0), number(height_mm / 2.0));
    Ok(vec![
        "G21".into(),
        "G91".into(),
        "M5".into(),
        format!("G0 X-{half_w} Y-{half_h}"),
        format!("M4 S{power:.0}"),
        format!("G1 X{w} F{FRAME_SPEED:.0}"),
        format!("G1 Y{h}"),
        format!("G1 X-{w}"),
        format!("G1 Y-{h}"),
        "M5".into(),
        format!("G0 X{half_w} Y{half_h}"),
        "G90".into(),
    ])
}

/// The shape of the piece being engraved, as the person described it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceShape {
    Rectangle,
    Circle,
    Oval,
}

/// How many straight steps a round edge is drawn in.
const ROUND_STEPS: usize = 96;

/// Moves that trace the edge of a piece `width` × `height` mm, centred on the head,
/// ending back where they began. The faint dot follows the same rules as in [`frame`].
pub fn piece_edge(shape: PieceShape, width_mm: f64, height_mm: f64, dot_power: Option<f64>) -> Result<Vec<String>, String> {
    if shape == PieceShape::Rectangle {
        return frame(width_mm, height_mm, dot_power);
    }
    if dot_power.is_some_and(|power| !(power > 0.0 && power <= FAINT_DOT_LIMIT)) {
        return Err("The faint dot cannot be made that bright.".into());
    }
    // Every point is rounded where it lies, and each move is the difference of two
    // rounded points, so the steps cannot drift and the last one closes the loop.
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let mut points: Vec<(f64, f64)> = (0..=ROUND_STEPS)
        .map(|step| {
            let angle = std::f64::consts::PI + std::f64::consts::TAU * (step % ROUND_STEPS) as f64 / ROUND_STEPS as f64;
            (round(width_mm / 2.0 * angle.cos()), round(height_mm / 2.0 * angle.sin()))
        })
        .collect();
    points.push((0.0, 0.0));
    let step = |from: (f64, f64), to: (f64, f64)| {
        let mut text = String::new();
        for (axis, delta) in [("X", to.0 - from.0), ("Y", to.1 - from.1)] {
            let delta = number(delta);
            if delta != "0" {
                text.push_str(&format!(" {axis}{delta}"));
            }
        }
        text
    };
    let mut lines: Vec<String> = match dot_power {
        Some(_) => vec!["G21".into(), "G91".into(), "M5".into()],
        None => vec!["M5".into(), "G21".into(), "G91".into()],
    };
    let mut at = (0.0, 0.0);
    for (index, &to) in points.iter().enumerate() {
        let moved = step(at, to);
        at = to;
        let (first, last) = (index == 0, index == points.len() - 1);
        if let (Some(_), true) = (dot_power, last) {
            lines.push("M5".into());
        }
        if !moved.is_empty() {
            let travel = dot_power.is_some() && (first || last);
            let speed = if (first && dot_power.is_none()) || (index == 1 && dot_power.is_some()) { format!(" F{FRAME_SPEED:.0}") } else { String::new() };
            lines.push(format!("{}{moved}{speed}", if travel { "G0" } else { "G1" }));
        }
        if let (Some(power), true) = (dot_power, first) {
            lines.push(format!("M4 S{power:.0}"));
        }
    }
    lines.push("G90".into());
    Ok(lines)
}

/// The outline with the laser off throughout.
fn dark_frame(width_mm: f64, height_mm: f64) -> Vec<String> {
    let (w, h) = (number(width_mm), number(height_mm));
    let (half_w, half_h) = (number(width_mm / 2.0), number(height_mm / 2.0));
    vec![
        "M5".into(),
        "G21".into(),
        "G91".into(),
        format!("G1 X-{half_w} Y-{half_h} F{FRAME_SPEED:.0}"),
        format!("G1 X{w}"),
        format!("G1 Y{h}"),
        format!("G1 X-{w}"),
        format!("G1 Y-{h}"),
        format!("G1 X{half_w} Y{half_h}"),
        "G90".into(),
    ]
}

/// A coordinate to 0.01 mm with no trailing zeros, the shortest form Grbl accepts.
/// Short lines matter: more of them fit in the board's small receive buffer.
pub(crate) fn number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::machine::grbl::Controller;
    use crate::machine::simulator::{SimControl, Simulator};
    use crate::machine::{Event, JobKind};
    use std::sync::mpsc;
    use std::time::Duration;

    /// Run a program on the pretend engraver and return it once the program has ended.
    pub fn replay(lines: Vec<String>) -> SimControl {
        let (transport, sim) = Simulator::new(1e9, false);
        sim.record_burns();
        let (tx, events) = mpsc::channel();
        let controller = Controller::start(Box::new(transport), move |event| {
            let _ = tx.send(event);
        });
        controller.run(JobKind::Burn, lines);
        loop {
            match events.recv_timeout(Duration::from_secs(20)).expect("program did not end") {
                Event::JobFinished { .. } => break,
                Event::JobFailed { message, .. } => panic!("program failed: {message}"),
                _ => {}
            }
        }
        assert!(!sim.overflowed());
        sim
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(number(12.0), "12");
        assert_eq!(number(-3.10), "-3.1");
        assert_eq!(number(0.126), "0.13");
        assert_eq!(number(-0.001), "0");
    }

    #[test]
    fn frame_traces_the_box_without_burning_and_comes_back() {
        let sim = testing::replay(frame(80.0, 50.0, None).unwrap());
        assert_eq!(sim.burn_distance(), 0.0);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
    }

    #[test]
    fn the_faint_dot_lights_only_the_edge_and_is_off_at_the_end() {
        let lines = frame(80.0, 50.0, Some(FAINT_DOT_POWER)).unwrap();
        assert_eq!(lines.iter().rev().find(|l| l.starts_with('M')).map(String::as_str), Some("M5"));
        let sim = testing::replay(lines);
        let burns = sim.burns();
        // Exactly the four edges of the box, nothing on the way there or back.
        assert!((sim.burn_distance() - 2.0 * (80.0 + 50.0)).abs() < 1e-6, "{}", sim.burn_distance());
        for burn in &burns {
            assert!(burn.power <= FAINT_DOT_LIMIT && burn.power == FAINT_DOT_POWER, "{burn:?}");
            for end in [burn.from, burn.to] {
                let on_edge = (end[0].abs() - 40.0).abs() < 1e-6 || (end[1].abs() - 25.0).abs() < 1e-6;
                assert!(on_edge && end[0].abs() <= 40.0 + 1e-6 && end[1].abs() <= 25.0 + 1e-6, "{burn:?}");
            }
        }
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9, "ended at {x}, {y}");
    }

    #[test]
    fn a_round_edge_is_traced_without_burning_and_comes_back() {
        for shape in [PieceShape::Circle, PieceShape::Oval] {
            let sim = testing::replay(piece_edge(shape, 76.2, 50.0, None).unwrap());
            assert_eq!(sim.burn_distance(), 0.0);
            let [x, y] = sim.position();
            assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "ended at {x}, {y}");
        }
    }

    #[test]
    fn the_faint_dot_follows_a_round_edge_only() {
        let lines = piece_edge(PieceShape::Circle, 76.2, 76.2, Some(FAINT_DOT_POWER)).unwrap();
        assert_eq!(lines.iter().rev().find(|l| l.starts_with('M')).map(String::as_str), Some("M5"));
        let sim = testing::replay(lines);
        // Nearly the rim of the circle, and every lit point on it.
        let rim = std::f64::consts::PI * 76.2;
        assert!((sim.burn_distance() - rim).abs() < 0.5, "{}", sim.burn_distance());
        for burn in sim.burns() {
            assert_eq!(burn.power, FAINT_DOT_POWER);
            for end in [burn.from, burn.to] {
                assert!((end[0].hypot(end[1]) - 38.1).abs() < 0.02, "{burn:?}");
            }
        }
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "ended at {x}, {y}");
        assert!(piece_edge(PieceShape::Oval, 80.0, 50.0, Some(FAINT_DOT_LIMIT + 1.0)).is_err());
        assert_eq!(piece_edge(PieceShape::Rectangle, 80.0, 50.0, None).unwrap(), frame(80.0, 50.0, None).unwrap());
    }

    #[test]
    fn a_dot_brighter_than_the_limit_is_refused() {
        const { assert!(FAINT_DOT_POWER <= FAINT_DOT_LIMIT && FAINT_DOT_LIMIT <= 30.0) };
        assert!(frame(80.0, 50.0, Some(FAINT_DOT_LIMIT)).is_ok());
        for power in [FAINT_DOT_LIMIT + 1.0, 1000.0, 0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert!(frame(80.0, 50.0, Some(power)).is_err(), "{power}");
        }
    }
}
