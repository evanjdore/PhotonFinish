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
