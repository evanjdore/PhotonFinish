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
    /// A rough running time.
    pub seconds: f64,
}

/// Speed for moving the head with the laser off while showing the outline, mm/min.
const FRAME_SPEED: f64 = 3000.0;

/// Moves that trace the edge of a `width` × `height` mm box centred on the head, laser
/// off, ending back where they began.
pub fn frame(width_mm: f64, height_mm: f64) -> Vec<String> {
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
        let sim = testing::replay(frame(80.0, 50.0));
        assert_eq!(sim.burn_distance(), 0.0);
        let [x, y] = sim.position();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
    }
}
