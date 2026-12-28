//! A pretend engraver: enough of Grbl 1.1 to rehearse a whole job with no hardware.
//!
//! It keeps the two limits that make streaming to a real board hard — a 127-byte receive
//! buffer and a 15-move planner — and it takes real time to "move", so pause, stop and
//! progress behave as they do on the machine. Tests use it with time sped up, and the app
//! offers it as practice mode.
//!
//! It models behaviour described in the Grbl 1.1 interface documentation. It is not a
//! copy of any Grbl or LaserGRBL source.

use super::transport::Transport;
use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bytes Grbl can hold before it has parsed them.
pub const RX_BUFFER: usize = 127;
/// Moves Grbl can have queued.
const PLANNER_BLOCKS: usize = 15;
/// Speed of laser-off travel moves, millimetres per minute.
const RAPID_MM_MIN: f64 = 6000.0;
const WELCOME: &str = "Grbl 1.1h ['$' for help]";

/// A stretch the laser travelled with the beam on, in machine millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burn {
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Laser power in S units (0–1000).
    pub power: f64,
}

#[derive(Clone, Copy, Debug)]
struct Block {
    from: [f64; 2],
    to: [f64; 2],
    rate_mm_min: f64,
    power: f64,
    jog: bool,
}

impl Block {
    fn length(&self) -> f64 {
        (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    Run,
    Hold,
    Jog,
    Alarm,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Laser {
    Off,
    Constant,
    Dynamic,
}

enum Outcome {
    Done,
    /// The line has to wait for queued moves to finish first.
    Blocked,
}

struct Sim {
    out: VecDeque<u8>,
    partial: Vec<u8>,
    waiting: VecDeque<String>,
    rx_bytes: usize,
    planner: VecDeque<Block>,
    current: Option<(Block, f64)>,
    /// Where the head is now.
    pos: [f64; 2],
    /// Where the head will be once everything queued has run.
    plan_pos: [f64; 2],
    /// `G92` offset: machine position = work position + offset.
    offset: [f64; 2],
    absolute: bool,
    motion: u8,
    feed: f64,
    spindle: f64,
    laser: Laser,
    state: State,
    last_tick: Instant,
    speedup: f64,
    homing_lock: bool,
    overflowed: bool,
    unplugged: bool,
    record_burns: bool,
    burns: Vec<Burn>,
    burn_distance: f64,
}

/// The pretend engraver's end of the wire. Hand it to the controller as a transport.
pub struct Simulator {
    sim: Arc<Mutex<Sim>>,
}

/// A handle for tests and practice mode to poke the pretend engraver from outside.
#[derive(Clone)]
pub struct SimControl {
    sim: Arc<Mutex<Sim>>,
}

impl Simulator {
    /// `speedup` is how many times faster than a real machine it moves. `homing_lock`
    /// makes it start locked in alarm, the way a board with homing enabled does.
    pub fn new(speedup: f64, homing_lock: bool) -> (Self, SimControl) {
        let mut sim = Sim {
            out: VecDeque::new(),
            partial: Vec::new(),
            waiting: VecDeque::new(),
            rx_bytes: 0,
            planner: VecDeque::new(),
            current: None,
            pos: [0.0; 2],
            plan_pos: [0.0; 2],
            offset: [0.0; 2],
            absolute: true,
            motion: 0,
            feed: 0.0,
            spindle: 0.0,
            laser: Laser::Off,
            state: State::Idle,
            last_tick: Instant::now(),
            speedup,
            homing_lock,
            overflowed: false,
            unplugged: false,
            record_burns: false,
            burns: Vec::new(),
            burn_distance: 0.0,
        };
        sim.greet();
        let sim = Arc::new(Mutex::new(sim));
        (Self { sim: sim.clone() }, SimControl { sim })
    }
}

impl Transport for Simulator {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut sim = self.sim.lock().unwrap();
        if sim.unplugged {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        sim.tick();
        for &byte in bytes {
            sim.receive(byte);
        }
        sim.pump();
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = {
            let mut sim = self.sim.lock().unwrap();
            if sim.unplugged {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            sim.tick();
            let count = buf.len().min(sim.out.len());
            for (slot, byte) in buf.iter_mut().zip(sim.out.drain(..count)) {
                *slot = byte;
            }
            count
        };
        if count == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(count)
    }
}

impl SimControl {
    /// True if more bytes were ever sent than the receive buffer could hold. On a real
    /// board that silently corrupts the job, so a correct sender never causes it.
    pub fn overflowed(&self) -> bool {
        self.sim.lock().unwrap().overflowed
    }

    /// Start remembering every beam-on stretch, for checking what was engraved.
    pub fn record_burns(&self) {
        self.sim.lock().unwrap().record_burns = true;
    }

    pub fn burns(&self) -> Vec<Burn> {
        self.sim.lock().unwrap().burns.clone()
    }

    /// Total millimetres travelled with the beam on.
    pub fn burn_distance(&self) -> f64 {
        self.sim.lock().unwrap().burn_distance
    }

    pub fn position(&self) -> [f64; 2] {
        let mut sim = self.sim.lock().unwrap();
        sim.tick();
        sim.pos
    }

    pub fn is_moving(&self) -> bool {
        let mut sim = self.sim.lock().unwrap();
        sim.tick();
        matches!(sim.state, State::Run | State::Jog)
    }

    /// Raise an alarm, as a limit switch or the Comgo's tilt sensor would.
    pub fn trip_alarm(&self, code: u32) {
        let mut sim = self.sim.lock().unwrap();
        sim.tick();
        sim.halt_motion();
        sim.state = State::Alarm;
        sim.say(&format!("ALARM:{code}"));
    }

    /// Pull the cable.
    pub fn unplug(&self) {
        self.sim.lock().unwrap().unplugged = true;
    }
}

impl Sim {
    fn say(&mut self, line: &str) {
        self.out.extend(line.as_bytes());
        self.out.extend(b"\r\n");
    }

    fn greet(&mut self) {
        self.say("");
        self.say(WELCOME);
        if self.homing_lock {
            self.state = State::Alarm;
            self.say("[MSG:'$H'|'$X' to unlock]");
        }
    }

    fn halt_motion(&mut self) {
        self.planner.clear();
        self.current = None;
        self.plan_pos = self.pos;
    }

    /// Move the head for the real time that has passed since the last call.
    fn tick(&mut self) {
        let now = Instant::now();
        let mut budget = now.duration_since(self.last_tick).as_secs_f64() * self.speedup;
        self.last_tick = now;

        while matches!(self.state, State::Run | State::Jog) {
            let Some((block, done)) = self.current.take().or_else(|| self.planner.pop_front().map(|b| (b, 0.0)))
            else {
                self.state = State::Idle;
                break;
            };
            let length = block.length();
            let rate = block.rate_mm_min / 60.0;
            let needed = (length - done) / rate;
            if needed <= budget {
                budget -= needed;
                self.pos = block.to;
                if block.power > 0.0 {
                    self.burn_distance += length;
                    if self.record_burns {
                        self.burns.push(Burn {
                            from: block.from,
                            to: block.to,
                            power: block.power,
                        });
                    }
                }
                // A planner slot is free, so a waiting line may now be read.
                self.pump();
            } else {
                let done = done + budget * rate;
                let t = done / length;
                self.pos = [
                    block.from[0] + (block.to[0] - block.from[0]) * t,
                    block.from[1] + (block.to[1] - block.from[1]) * t,
                ];
                self.current = Some((block, done));
                break;
            }
        }
    }

    /// Take one byte off the wire.
    fn receive(&mut self, byte: u8) {
        match byte {
            b'?' => self.report_status(),
            b'!' => match self.state {
                State::Run => self.state = State::Hold,
                State::Jog => {
                    self.halt_motion();
                    self.state = State::Idle;
                }
                _ => {}
            },
            b'~' => {
                if self.state == State::Hold {
                    self.state = State::Run;
                }
            }
            0x18 => self.reset(),
            0x85 => {
                if self.state == State::Jog {
                    self.halt_motion();
                    self.state = State::Idle;
                }
            }
            b'\r' => {}
            b'\n' => {
                self.rx_bytes += 1;
                let line = String::from_utf8_lossy(&self.partial).into_owned();
                self.partial.clear();
                self.waiting.push_back(line);
            }
            other => {
                self.rx_bytes += 1;
                self.partial.push(other);
            }
        }
        if self.rx_bytes > RX_BUFFER {
            self.overflowed = true;
        }
    }

    fn reset(&mut self) {
        let was_moving = matches!(self.state, State::Run | State::Jog);
        self.partial.clear();
        self.waiting.clear();
        self.rx_bytes = 0;
        self.halt_motion();
        self.offset = [0.0; 2];
        self.absolute = true;
        self.motion = 0;
        self.feed = 0.0;
        self.spindle = 0.0;
        self.laser = Laser::Off;
        self.state = State::Idle;
        self.greet();
        if was_moving {
            // Grbl cannot know where the head coasted to after an abrupt stop.
            self.state = State::Alarm;
            self.say("ALARM:3");
        }
    }

    fn report_status(&mut self) {
        let state = match self.state {
            State::Idle => "Idle",
            State::Run => "Run",
            State::Hold => "Hold:0",
            State::Jog => "Jog",
            State::Alarm => "Alarm",
        };
        let (feed, power) = match (&self.current, self.state) {
            (Some((block, _)), State::Run | State::Jog) => (block.rate_mm_min, block.power),
            _ => (0.0, 0.0),
        };
        let line = format!(
            "<{state}|MPos:{:.3},{:.3},0.000|Bf:{},{}|FS:{feed:.0},{power:.0}|WCO:{:.3},{:.3},0.000>",
            self.pos[0],
            self.pos[1],
            PLANNER_BLOCKS - self.planner.len(),
            RX_BUFFER.saturating_sub(self.rx_bytes),
            self.offset[0],
            self.offset[1],
        );
        self.say(&line);
    }

    /// Read waiting lines for as long as there is room to act on them.
    fn pump(&mut self) {
        while let Some(line) = self.waiting.front().cloned() {
            match self.execute(&line) {
                Outcome::Blocked => break,
                Outcome::Done => {
                    self.waiting.pop_front();
                    self.rx_bytes = self.rx_bytes.saturating_sub(line.len() + 1);
                }
            }
        }
    }

    fn reply(&mut self, result: Result<(), u32>) -> Outcome {
        match result {
            Ok(()) => self.say("ok"),
            Err(code) => self.say(&format!("error:{code}")),
        }
        Outcome::Done
    }

    fn is_settled(&self) -> bool {
        self.planner.is_empty() && self.current.is_none()
    }

    fn execute(&mut self, raw: &str) -> Outcome {
        let line = clean(raw);
        if line.is_empty() {
            return self.reply(Ok(()));
        }
        if let Some(command) = line.strip_prefix('$') {
            return self.system(command);
        }
        if self.state == State::Alarm {
            return self.reply(Err(9));
        }
        if self.planner.len() >= PLANNER_BLOCKS {
            return Outcome::Blocked;
        }
        let words = match parse_words(&line) {
            Ok(words) => words,
            Err(code) => return self.reply(Err(code)),
        };
        // Offsets take effect at a known position, so Grbl finishes queued moves first.
        let sets_offset = words.iter().any(|&(l, v)| l == 'G' && (v == 92.0 || v == 92.1));
        if sets_offset && !self.is_settled() {
            return Outcome::Blocked;
        }
        let result = self.gcode(&words, false);
        self.reply(result)
    }

    fn system(&mut self, command: &str) -> Outcome {
        if let Some(jog) = command.strip_prefix("J=") {
            if !matches!(self.state, State::Idle | State::Jog) {
                return self.reply(Err(if self.state == State::Alarm { 9 } else { 16 }));
            }
            if self.planner.len() >= PLANNER_BLOCKS {
                return Outcome::Blocked;
            }
            let result = parse_words(jog).and_then(|words| self.gcode(&words, true));
            return self.reply(result);
        }
        if matches!(self.state, State::Run | State::Hold | State::Jog) {
            return self.reply(Err(8));
        }
        match command {
            "X" => {
                if self.state == State::Alarm {
                    self.state = State::Idle;
                    self.say("[MSG:Caution: Unlocked]");
                }
                self.reply(Ok(()))
            }
            "H" => {
                self.pos = [0.0; 2];
                self.plan_pos = [0.0; 2];
                self.state = State::Idle;
                self.reply(Ok(()))
            }
            "$" => {
                let homing = u8::from(self.homing_lock);
                for setting in [
                    "$10=1".to_string(),
                    format!("$22={homing}"),
                    "$23=3".to_string(),
                    "$30=1000".to_string(),
                    "$31=0".to_string(),
                    "$32=1".to_string(),
                    "$130=400.000".to_string(),
                    "$131=400.000".to_string(),
                ] {
                    self.say(&setting);
                }
                self.reply(Ok(()))
            }
            "I" => {
                self.say("[VER:1.1h.20190825:]");
                self.say("[OPT:V,15,128]");
                self.reply(Ok(()))
            }
            // A setting change such as `$32=1`.
            other if other.contains('=') => self.reply(Ok(())),
            _ => self.reply(Err(3)),
        }
    }

    /// Act on one line of G-code. `jog` is true for the body of a `$J=` command.
    fn gcode(&mut self, words: &[(char, f64)], jog: bool) -> Result<(), u32> {
        let mut absolute = self.absolute;
        let mut motion = self.motion;
        let mut feed = self.feed;
        let mut spindle = self.spindle;
        let mut laser = self.laser;
        let mut target: [Option<f64>; 2] = [None; 2];
        let mut set_offset = false;
        let mut clear_offset = false;
        // `G53`: this line's coordinates are the machine's own, ignoring any offset.
        let mut machine_coordinates = false;

        for &(letter, value) in words {
            match letter {
                'G' => match value {
                    0.0 => motion = 0,
                    1.0 => motion = 1,
                    90.0 => absolute = true,
                    91.0 => absolute = false,
                    92.0 => set_offset = true,
                    92.1 => clear_offset = true,
                    53.0 => machine_coordinates = true,
                    v if [4.0, 17.0, 21.0, 54.0, 94.0].contains(&v) => {}
                    _ => return Err(20),
                },
                'M' if jog => return Err(16),
                'M' => match value as i64 {
                    3 => laser = Laser::Constant,
                    4 => laser = Laser::Dynamic,
                    5 => laser = Laser::Off,
                    0 | 2 | 8 | 9 | 30 => {}
                    _ => return Err(20),
                },
                'X' => target[0] = Some(value),
                'Y' => target[1] = Some(value),
                'Z' | 'P' => {}
                'F' => feed = value,
                'S' => spindle = value,
                _ => return Err(20),
            }
        }

        if clear_offset {
            self.offset = [0.0; 2];
        } else if set_offset {
            for axis in 0..2 {
                if let Some(value) = target[axis] {
                    self.offset[axis] = self.plan_pos[axis] - value;
                }
            }
        } else if target.iter().any(Option::is_some) {
            if (jog || motion == 1) && feed <= 0.0 {
                return Err(22);
            }
            let mut to = self.plan_pos;
            for axis in 0..2 {
                if let Some(value) = target[axis] {
                    to[axis] = if machine_coordinates {
                        value
                    } else if absolute {
                        value + self.offset[axis]
                    } else {
                        self.plan_pos[axis] + value
                    };
                }
            }
            let cutting = !jog && motion == 1;
            let block = Block {
                from: self.plan_pos,
                to,
                rate_mm_min: if cutting || jog { feed } else { RAPID_MM_MIN },
                power: if cutting && laser != Laser::Off { spindle } else { 0.0 },
                jog,
            };
            if block.length() > 1e-9 {
                self.plan_pos = to;
                self.planner.push_back(block);
                if self.state == State::Idle {
                    self.state = if block.jog { State::Jog } else { State::Run };
                }
            }
        } else if jog {
            return Err(16);
        }

        if !jog {
            // A jog's settings apply to that jog only.
            self.absolute = absolute;
            self.motion = motion;
            self.feed = feed;
            self.spindle = spindle;
            self.laser = laser;
        }
        Ok(())
    }
}

/// Strip comments and spaces and upper-case the rest, as Grbl does before parsing.
fn clean(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_comment = false;
    for c in raw.chars() {
        match c {
            ';' => break,
            '(' => in_comment = true,
            ')' => in_comment = false,
            c if in_comment || c.is_whitespace() => {}
            c => out.push(c.to_ascii_uppercase()),
        }
    }
    out
}

/// Split `G1X10.5S300` into `[('G', 1.0), ('X', 10.5), ('S', 300.0)]`.
fn parse_words(line: &str) -> Result<Vec<(char, f64)>, u32> {
    let mut words = Vec::new();
    let mut chars = line.chars().filter(|c| !c.is_whitespace()).peekable();
    while let Some(letter) = chars.next() {
        let letter = letter.to_ascii_uppercase();
        if !letter.is_ascii_alphabetic() {
            return Err(1);
        }
        let mut number = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() || matches!(c, '.' | '-' | '+') {
                number.push(c);
                chars.next();
            } else {
                break;
            }
        }
        words.push((letter, number.parse().map_err(|_| 2u32)?));
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Send text and collect every line of reply once the simulator has gone quiet.
    fn talk(sim: &mut Simulator, text: &str) -> Vec<String> {
        sim.write(text.as_bytes()).unwrap();
        let mut bytes = Vec::new();
        let mut quiet = 0;
        while quiet < 20 {
            let mut buf = [0u8; 256];
            let n = sim.read(&mut buf).unwrap();
            if n == 0 {
                quiet += 1;
            } else {
                quiet = 0;
                bytes.extend(&buf[..n]);
            }
        }
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn greets_like_grbl() {
        let (mut sim, _) = Simulator::new(1e6, false);
        assert_eq!(talk(&mut sim, ""), [WELCOME]);
    }

    #[test]
    fn burns_only_on_cutting_moves_with_the_laser_on() {
        let (mut sim, control) = Simulator::new(1e6, false);
        control.record_burns();
        let replies = talk(&mut sim, "M4 S0\nG1 F1000\nG0 X10\nG1 X20 S500\nG1 X30 S0\nM5\nG1 X40 S900\n");
        assert_eq!(replies.iter().filter(|r| *r == "ok").count(), 7);
        assert_eq!(
            control.burns(),
            [Burn {
                from: [10.0, 0.0],
                to: [20.0, 0.0],
                power: 500.0
            }]
        );
        assert_eq!(control.position(), [40.0, 0.0]);
    }

    #[test]
    fn g92_makes_the_current_spot_the_origin() {
        let (mut sim, control) = Simulator::new(1e6, false);
        talk(&mut sim, "G0 X50 Y60\nG92 X0 Y0\nG0 X-5 Y5\n");
        assert_eq!(control.position(), [45.0, 65.0]);
        talk(&mut sim, "G92.1\nG0 X1 Y1\n");
        assert_eq!(control.position(), [1.0, 1.0]);
    }

    #[test]
    fn starts_locked_when_homing_is_enabled() {
        let (mut sim, _) = Simulator::new(1e6, true);
        let replies = talk(&mut sim, "G0 X1\n$X\nG0 X1\n");
        assert!(replies.contains(&"error:9".to_string()));
        assert_eq!(replies.last().unwrap(), "ok");
    }

    #[test]
    fn rejects_what_it_does_not_understand() {
        let (mut sim, _) = Simulator::new(1e6, false);
        let replies = talk(&mut sim, "G5 X1\nG1 X5\n");
        assert_eq!(&replies[1..], ["error:20", "error:22"]);
    }

    #[test]
    fn feed_hold_stops_the_head_and_resume_continues() {
        let (mut sim, control) = Simulator::new(1.0, false);
        talk(&mut sim, "G1 F600\nG1 X100 S100\n");
        talk(&mut sim, "!");
        let held = control.position();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(control.position(), held);
        assert!(talk(&mut sim, "?")[0].starts_with("<Hold:0|"));
        talk(&mut sim, "~");
        std::thread::sleep(Duration::from_millis(30));
        assert!(control.position()[0] > held[0]);
    }

    #[test]
    fn resetting_mid_move_raises_alarm_3() {
        let (mut sim, _) = Simulator::new(1.0, false);
        talk(&mut sim, "G1 F600\nG1 X100\n");
        let replies = talk(&mut sim, "\x18");
        assert_eq!(replies, [WELCOME, "ALARM:3"]);
    }
}
