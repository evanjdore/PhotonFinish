//! Talking to the engraver.
//!
//! [`transport`] is the wire (a USB serial port, or the built-in pretend engraver),
//! [`grbl`] is the conversation held over it, [`simulator`] is the pretend engraver and
//! [`messages`] turns the controller's numeric codes into sentences a person can act on.

pub mod grbl;
pub mod messages;
pub mod simulator;
pub mod transport;

use serde::Serialize;

/// What the engraver says it is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MachineState {
    /// Port is open but the controller has not answered yet.
    Connecting,
    Idle,
    Run,
    Hold,
    Jog,
    Alarm,
    Home,
    Door,
    Check,
    Sleep,
}

impl MachineState {
    /// Read the state word of a Grbl status report (`Idle`, `Hold:0`, `Door:1`…).
    pub fn parse(word: &str) -> Option<Self> {
        let name = word.split(':').next().unwrap_or(word);
        Some(match name {
            "Idle" => Self::Idle,
            "Run" => Self::Run,
            "Hold" => Self::Hold,
            "Jog" => Self::Jog,
            "Alarm" => Self::Alarm,
            "Home" => Self::Home,
            "Door" => Self::Door,
            "Check" => Self::Check,
            "Sleep" => Self::Sleep,
            _ => return None,
        })
    }
}

/// Which kind of program is running, so the interface can word things properly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    /// Tracing the outline box with the laser off.
    Frame,
    /// The engraving itself.
    Burn,
}

/// How far through the running program we are.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JobProgress {
    pub kind: JobKind,
    /// Lines the controller has accepted.
    pub done: usize,
    pub total: usize,
    pub elapsed_secs: f64,
    pub paused: bool,
}

/// Everything the interface needs to draw the machine's current condition.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub state: MachineState,
    /// Head position in machine coordinates, millimetres.
    pub x: f64,
    pub y: f64,
    pub job: Option<JobProgress>,
    /// The engraver can find its own starting corner and has not done so yet, so
    /// nobody knows where the head is on the bed.
    pub needs_home: bool,
    /// The area the head can reach, once the engraver has found its home corner.
    pub bed: Option<Bed>,
    /// The laser is burning right now.
    pub laser_on: bool,
    /// How far the head can travel, once the engraver has said or someone has typed it.
    pub area: Option<Area>,
}

/// How far the laser head can travel across and front to back, millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Area {
    pub width_mm: f64,
    pub depth_mm: f64,
    /// What the engraver itself reports (`$130`, `$131`), when it has.
    pub reported: Option<(f64, f64)>,
    /// The size in use was typed in by a person rather than read from the engraver.
    pub typed: bool,
}

impl Area {
    /// The smallest and largest travel that may be typed, millimetres.
    pub const TYPED_RANGE: std::ops::RangeInclusive<f64> = 50.0..=2000.0;
}

/// The area the head can reach, in machine coordinates, millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bed {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

impl Bed {
    /// Work out the bed from where the head rests after finding its home corner.
    ///
    /// Nothing is assumed about which numbers the board gives that corner: stock Grbl
    /// puts the whole bed in negative coordinates while many laser boards call the
    /// corner (0, 0). What is known is the direction each axis travels to find its
    /// switch (`toward_negative`, from setting `$23`) and how far it can travel from
    /// there (`$130`, `$131`). `pull_off` is how far the head backs away from the
    /// switch once it has found it (`$27`), which is travel already used up.
    pub fn from_home(home: (f64, f64), toward_negative: (bool, bool), travel: (f64, f64), pull_off: f64) -> Bed {
        let span = |home: f64, negative: bool, travel: f64| {
            let reach = (travel - pull_off).max(0.0);
            if negative { (home, home + reach) } else { (home - reach, home) }
        };
        let (min_x, max_x) = span(home.0, toward_negative.0, travel.0);
        let (min_y, max_y) = span(home.1, toward_negative.1, travel.1);
        Bed { min_x, max_x, min_y, max_y }
    }

    /// The bed for each of the two ways an axis can home.
    #[cfg(test)]
    fn spans(home: f64, toward_negative: bool) -> (f64, f64) {
        let bed = Bed::from_home((home, home), (toward_negative, toward_negative), (400.0, 300.0), 0.0);
        (bed.min_x, bed.max_x)
    }

    pub fn width(&self) -> f64 {
        self.max_x - self.min_x
    }

    pub fn height(&self) -> f64 {
        self.max_y - self.min_y
    }
}

/// Things the engraver link tells the rest of the program.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The controller answered. `version` is its greeting, e.g. `Grbl 1.1h`.
    Connected { version: String },
    Status(Snapshot),
    JobFinished { kind: JobKind },
    /// The person pressed Stop.
    JobStopped { kind: JobKind },
    /// The job ended because something went wrong. `message` is plain English.
    JobFailed { kind: JobKind, message: String },
    /// A problem outside a job (a refused move, an alarm while idle).
    Problem { message: String },
    /// The cable was pulled or the engraver switched off.
    Disconnected { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bed_runs_away_from_the_home_corner() {
        // Homing toward smaller numbers: the bed is everything above the corner.
        assert_eq!(Bed::spans(0.0, true), (0.0, 400.0));
        assert_eq!(Bed::spans(-399.0, true), (-399.0, 1.0));
        // Homing toward larger numbers: the bed is everything below it.
        assert_eq!(Bed::spans(0.0, false), (-400.0, 0.0));
        assert_eq!(Bed::spans(400.0, false), (0.0, 400.0));
    }

    #[test]
    fn each_axis_has_its_own_direction_and_travel() {
        let bed = Bed::from_home((-1.0, -1.0), (true, false), (400.0, 300.0), 1.0);
        // The pull-off from the switch is travel already used.
        assert_eq!((bed.min_x, bed.max_x), (-1.0, 398.0));
        assert_eq!((bed.min_y, bed.max_y), (-300.0, -1.0));
        assert_eq!((bed.width(), bed.height()), (399.0, 299.0));
    }
}
