//! The conversation with a Grbl controller.
//!
//! One background thread owns the wire. It sends program lines as fast as the board can
//! take them without overfilling its small receive buffer, asks for the machine's status
//! a few times a second, and turns what comes back into [`Event`]s.
//!
//! The protocol is Grbl 1.1's, as described in its interface documentation: every line is
//! answered with `ok` or `error:n`, and single bytes (`?`, `!`, `~`, Ctrl-X) act at once
//! without waiting their turn.

use super::messages;
use super::transport::Transport;
use super::{Area, Bed, Event, JobKind, JobProgress, MachineState, Snapshot};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Most bytes we let sit unanswered in the board's 127-byte receive buffer. The margin
/// is for the board being a little behind what we have counted.
const RX_LIMIT: usize = 120;
const POLL_EVERY: Duration = Duration::from_millis(200);
/// How long a connected board may stay silent before we call the link dead.
const SILENCE_LIMIT: Duration = Duration::from_secs(6);
/// Travel assumed on each axis when the board does not say: the Comgo Z1's bed, mm.
const DEFAULT_TRAVEL: f64 = 400.0;
/// How long a newly opened port gets to answer at all.
const CONNECT_LIMIT: Duration = Duration::from_secs(10);
const LOG_LINES: usize = 400;

const STATUS_QUERY: u8 = b'?';
const FEED_HOLD: u8 = b'!';
const CYCLE_START: u8 = b'~';
const SOFT_RESET: u8 = 0x18;
const JOG_CANCEL: u8 = 0x85;

enum Command {
    Line(String),
    Run { kind: JobKind, lines: Vec<String> },
    Pause,
    Resume,
    Stop,
    JogCancel,
    Shutdown,
}

/// What the rest of the program can read at any moment without waiting for an event.
struct Shared {
    snapshot: Snapshot,
    connected: bool,
    settings: HashMap<u32, f64>,
    /// Where the head came to rest after it last found its home corner.
    home: Option<(f64, f64)>,
    /// Travel typed in by a person, used in place of what the board reports.
    travel: Option<(f64, f64)>,
    log: VecDeque<String>,
}

/// The engraver link. Dropping it closes the connection.
pub struct Controller {
    commands: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl Controller {
    /// Start talking over `transport`. `on_event` is called from the background thread.
    pub fn start(transport: Box<dyn Transport>, on_event: impl Fn(Event) + Send + 'static) -> Self {
        let (commands, inbox) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared {
            snapshot: Snapshot {
                state: MachineState::Connecting,
                x: 0.0,
                y: 0.0,
                job: None,
                needs_home: false,
                bed: None,
                laser_on: false,
                area: None,
            },
            connected: false,
            settings: HashMap::new(),
            home: None,
            travel: None,
            log: VecDeque::new(),
        }));
        let worker = Worker {
            wire: transport,
            inbox,
            emit: Box::new(on_event),
            shared: shared.clone(),
            incoming: Vec::new(),
            unanswered: VecDeque::new(),
            used: 0,
            manual: VecDeque::new(),
            job: None,
            state: MachineState::Connecting,
            hold_complete: false,
            position: (0.0, 0.0),
            connected: false,
            opened: Instant::now(),
            last_heard: Instant::now(),
            last_poll: Instant::now() - POLL_EVERY,
            nudged: false,
            halting: None,
            home: None,
            awaiting_home: false,
            laser_power: 0.0,
        };
        let thread = std::thread::Builder::new()
            .name("engraver-link".into())
            .spawn(move || worker.run())
            .expect("could not start the engraver thread");
        Self {
            commands,
            shared,
            thread: Some(thread),
        }
    }

    fn send(&self, command: Command) {
        // If the worker has already ended there is nobody to tell; that is fine.
        let _ = self.commands.send(command);
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap().snapshot.clone()
    }

    pub fn is_connected(&self) -> bool {
        self.shared.lock().unwrap().connected
    }

    /// A controller setting read at connection, e.g. `22` for "homing enabled".
    pub fn setting(&self, number: u32) -> Option<f64> {
        self.shared.lock().unwrap().settings.get(&number).copied()
    }

    /// The area the head can reach, known once the engraver has found its home corner.
    pub fn bed(&self) -> Option<Bed> {
        let shared = self.shared.lock().unwrap();
        bed_from(shared.home?, &shared.settings, shared.travel)
    }

    /// How far the head can travel, as typed or as the engraver reports.
    pub fn area(&self) -> Option<Area> {
        let shared = self.shared.lock().unwrap();
        area_from(&shared.settings, shared.travel)
    }

    /// Use a typed travel (width, depth) in place of what the engraver reports, or go
    /// back to what it reports with `None`. Shown from the next status report on.
    pub fn set_travel(&self, travel: Option<(f64, f64)>) {
        self.shared.lock().unwrap().travel = travel;
    }

    /// The recent raw conversation, for the hidden troubleshooting view.
    pub fn log(&self) -> Vec<String> {
        self.shared.lock().unwrap().log.iter().cloned().collect()
    }

    /// Run a program. Any program already running is replaced.
    pub fn run(&self, kind: JobKind, lines: Vec<String>) {
        self.send(Command::Run { kind, lines });
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.send(Command::Resume);
    }

    /// Stop everything now and turn the laser off.
    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// Nudge the head by a distance in millimetres.
    pub fn jog(&self, dx: f64, dy: f64, feed_mm_min: f64) {
        self.send(Command::Line(format!("$J=G91G21X{dx:.2}Y{dy:.2}F{feed_mm_min:.0}")));
    }

    /// Move the head to a spot given in the machine's own coordinates.
    pub fn jog_to(&self, x: f64, y: f64, feed_mm_min: f64) {
        self.send(Command::Line(format!("$J=G53G90G21X{x:.2}Y{y:.2}F{feed_mm_min:.0}")));
    }

    /// Light the laser at `power` (the controller's S units) while the head is still or
    /// being nudged, or put it out with `None`. Grbl's laser mode only lights the beam
    /// in a cutting motion mode, so that mode is chosen first; no move is made.
    pub fn standing_dot(&self, power: Option<f64>) {
        match power {
            Some(power) => {
                self.send(Command::Line("G1 F1000".into()));
                self.send(Command::Line(format!("M3 S{power:.0}")));
            }
            None => self.send(Command::Line("M5".into())),
        }
    }

    pub fn jog_cancel(&self) {
        self.send(Command::JogCancel);
    }

    /// Send the head to find its home corner.
    pub fn home(&self) {
        self.send(Command::Line("$H".into()));
    }

    /// Clear the safety lock without moving.
    pub fn unlock(&self) {
        self.send(Command::Line("$X".into()));
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Sent {
    bytes: usize,
    from_job: bool,
    homing: bool,
}

struct Job {
    kind: JobKind,
    lines: Vec<String>,
    next: usize,
    accepted: usize,
    started: Instant,
}

struct Halting {
    since: Instant,
    reset_sent: bool,
}

/// Why the worker loop ended.
enum End {
    Shutdown,
    Lost(&'static str),
}

struct Worker {
    wire: Box<dyn Transport>,
    inbox: Receiver<Command>,
    emit: Box<dyn Fn(Event) + Send>,
    shared: Arc<Mutex<Shared>>,
    incoming: Vec<u8>,
    /// Lines sent and not yet answered, oldest first.
    unanswered: VecDeque<Sent>,
    /// Bytes those lines occupy in the board's receive buffer.
    used: usize,
    /// One-off commands (jog, unlock, home). They go ahead of program lines.
    manual: VecDeque<String>,
    job: Option<Job>,
    state: MachineState,
    hold_complete: bool,
    position: (f64, f64),
    connected: bool,
    opened: Instant,
    last_heard: Instant,
    last_poll: Instant,
    nudged: bool,
    /// Set while we bring the machine to a stop and reset it.
    halting: Option<Halting>,
    /// Where the head rested after finding its home corner, while that is still true.
    home: Option<(f64, f64)>,
    /// A homing cycle has just succeeded and the next report at rest gives its position.
    awaiting_home: bool,
    /// The laser power the board last reported, in its own units.
    laser_power: f64,
}

/// The bed, from where the head rests after homing and the board's settings.
fn bed_from(home: (f64, f64), settings: &HashMap<u32, f64>, typed: Option<(f64, f64)>) -> Option<Bed> {
    let setting = |number: u32| settings.get(&number).copied();
    // Bit 0 of `$23` is the x axis and bit 1 the y axis; a set bit means that axis
    // moves toward smaller numbers to find its switch.
    let mask = setting(23).unwrap_or(0.0) as u32;
    Some(Bed::from_home(
        home,
        (mask & 1 != 0, mask & 2 != 0),
        typed.unwrap_or((setting(130).unwrap_or(DEFAULT_TRAVEL), setting(131).unwrap_or(DEFAULT_TRAVEL))),
        setting(27).unwrap_or(0.0),
    ))
}

/// The travel in use: what was typed, else what the board reports. `None` until one
/// of the two is known.
fn area_from(settings: &HashMap<u32, f64>, typed: Option<(f64, f64)>) -> Option<Area> {
    let reported = match (settings.get(&130), settings.get(&131)) {
        (Some(&x), Some(&y)) if x > 0.0 && y > 0.0 => Some((x, y)),
        _ => None,
    };
    let (width_mm, depth_mm) = typed.or(reported)?;
    Some(Area {
        width_mm,
        depth_mm,
        reported,
        typed: typed.is_some(),
    })
}

impl Worker {
    fn run(mut self) {
        let end = loop {
            match self.step() {
                Ok(true) => {}
                Ok(false) => break End::Shutdown,
                Err(reason) => break End::Lost(reason),
            }
        };
        // Whatever happens, try to leave the laser off.
        let _ = self.wire.write(&[FEED_HOLD, SOFT_RESET]);
        if let End::Lost(message) = end {
            if let Some(job) = self.job.take() {
                (self.emit)(Event::JobFailed {
                    kind: job.kind,
                    message: message.into(),
                });
            }
            self.shared.lock().unwrap().connected = false;
            (self.emit)(Event::Disconnected {
                message: message.into(),
            });
        }
    }

    /// One turn of the loop. `Ok(false)` means we were asked to shut down.
    fn step(&mut self) -> Result<bool, &'static str> {
        loop {
            match self.inbox.try_recv() {
                Ok(Command::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => {
                    // Never leave the laser lit behind us, however dimly.
                    if self.job.is_none() {
                        let _ = self.wire.write(b"M5\n");
                    }
                    return Ok(false);
                }
                Ok(command) => self.obey(command).map_err(|_| messages::DISCONNECTED)?,
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        self.listen().map_err(|_| messages::DISCONNECTED)?;
        self.watch_for_silence()?;
        self.feed().map_err(|_| messages::DISCONNECTED)?;
        self.poll().map_err(|_| messages::DISCONNECTED)?;
        self.finish_halting().map_err(|_| messages::DISCONNECTED)?;
        Ok(true)
    }

    fn obey(&mut self, command: Command) -> io::Result<()> {
        match command {
            Command::Line(line) => {
                // Hand commands would fight a running program for the head.
                if self.job.is_none() && self.halting.is_none() {
                    self.manual.push_back(line);
                }
            }
            Command::Run { kind, lines } => {
                if self.halting.is_none() && self.state != MachineState::Alarm {
                    self.job = Some(Job {
                        kind,
                        lines,
                        next: 0,
                        accepted: 0,
                        started: Instant::now(),
                    });
                } else {
                    (self.emit)(Event::JobFailed {
                        kind,
                        message: messages::error(9),
                    });
                }
            }
            Command::Pause => {
                if self.job.is_some() {
                    self.wire.write(&[FEED_HOLD])?;
                }
            }
            Command::Resume => self.wire.write(&[CYCLE_START])?,
            Command::Stop => {
                if let Some(job) = self.job.take() {
                    (self.emit)(Event::JobStopped { kind: job.kind });
                    self.halt()?;
                } else if self.state == MachineState::Jog {
                    self.manual.clear();
                    self.wire.write(&[JOG_CANCEL])?;
                } else if self.state != MachineState::Idle {
                    self.halt()?;
                }
            }
            Command::JogCancel => {
                self.manual.retain(|line| !line.starts_with("$J="));
                self.wire.write(&[JOG_CANCEL])?;
            }
            Command::Shutdown => {}
        }
        Ok(())
    }

    /// Bring the head to a controlled stop, then reset the board so the laser is off and
    /// nothing queued can run. Holding first lets the board keep track of its position.
    fn halt(&mut self) -> io::Result<()> {
        self.job = None;
        self.manual.clear();
        self.unanswered.clear();
        self.used = 0;
        self.wire.write(&[FEED_HOLD])?;
        self.halting = Some(Halting {
            since: Instant::now(),
            reset_sent: false,
        });
        Ok(())
    }

    fn finish_halting(&mut self) -> io::Result<()> {
        let Some(halting) = &mut self.halting else {
            return Ok(());
        };
        let waited = halting.since.elapsed();
        if !halting.reset_sent {
            let stopped = (self.state == MachineState::Hold && self.hold_complete)
                || (self.state == MachineState::Idle && waited > Duration::from_millis(300));
            if stopped || waited > Duration::from_millis(1500) {
                halting.reset_sent = true;
                halting.since = Instant::now();
                self.wire.write(&[SOFT_RESET])?;
            }
        } else if waited > Duration::from_secs(3) {
            // The board never greeted us after the reset; carry on regardless.
            self.halting = None;
        }
        Ok(())
    }

    fn listen(&mut self) -> io::Result<()> {
        let mut buf = [0u8; 512];
        let count = self.wire.read(&mut buf)?;
        if count == 0 {
            return Ok(());
        }
        self.last_heard = Instant::now();
        self.incoming.extend_from_slice(&buf[..count]);
        while let Some(end) = self.incoming.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = self.incoming.drain(..=end).collect();
            let line = String::from_utf8_lossy(&raw).trim().to_owned();
            if !line.is_empty() {
                self.hear(&line)?;
            }
        }
        Ok(())
    }

    fn hear(&mut self, line: &str) -> io::Result<()> {
        if line.starts_with('<') && line.ends_with('>') {
            self.hear_status(&line[1..line.len() - 1]);
        } else if line == "ok" {
            self.hear_answer(None)?;
        } else if let Some(code) = line.strip_prefix("error:") {
            self.remember(line);
            self.hear_answer(Some(code.trim().parse().unwrap_or(0)))?;
        } else if let Some(code) = line.strip_prefix("ALARM:") {
            self.remember(line);
            self.hear_alarm(code.trim().parse().unwrap_or(0));
        } else if line.starts_with("Grbl ") {
            self.remember(line);
            self.hear_welcome(line);
        } else {
            self.remember(line);
            if let Some((number, value)) = line.strip_prefix('$').and_then(|s| s.split_once('='))
                && let (Ok(number), Ok(value)) = (number.parse::<u32>(), value.trim().parse())
            {
                self.shared.lock().unwrap().settings.insert(number, value);
                // Whether the engraver can home decides what the screen asks for.
                if number == 22 || number == 131 {
                    self.publish();
                }
            }
        }
        Ok(())
    }

    fn remember(&mut self, line: &str) {
        let mut shared = self.shared.lock().unwrap();
        if shared.log.len() == LOG_LINES {
            shared.log.pop_front();
        }
        shared.log.push_back(line.to_owned());
    }

    fn mark_connected(&mut self, version: &str) {
        if self.connected {
            return;
        }
        self.connected = true;
        self.shared.lock().unwrap().connected = true;
        (self.emit)(Event::Connected {
            version: version.to_owned(),
        });
        // Ask for the board's settings so we know, for one, whether it can home.
        self.manual.push_back("$$".into());
    }

    /// `ok`, or `error:n`, for the oldest unanswered line.
    fn hear_answer(&mut self, error: Option<u32>) -> io::Result<()> {
        let Some(sent) = self.unanswered.pop_front() else {
            return Ok(());
        };
        self.used -= sent.bytes;
        match (sent.from_job, error) {
            (true, None) => {
                if let Some(job) = &mut self.job {
                    job.accepted += 1;
                }
            }
            (true, Some(code)) => {
                if let Some(job) = self.job.take() {
                    (self.emit)(Event::JobFailed {
                        kind: job.kind,
                        message: messages::error(code),
                    });
                    self.halt()?;
                }
            }
            (false, Some(code)) => (self.emit)(Event::Problem {
                message: if sent.homing {
                    messages::alarm(9)
                } else {
                    messages::error(code)
                },
            }),
            // The corner has been found; the next report at rest says where it is.
            (false, None) if sent.homing => self.awaiting_home = true,
            (false, None) => {}
        }
        Ok(())
    }

    /// The board no longer knows where the head is, so neither do we.
    fn forget_home(&mut self) {
        self.home = None;
        self.awaiting_home = false;
        self.shared.lock().unwrap().home = None;
    }

    fn hear_alarm(&mut self, code: u32) {
        self.state = MachineState::Alarm;
        self.forget_home();
        self.unanswered.clear();
        self.used = 0;
        self.manual.clear();
        // An alarm that follows our own stop is expected and not worth reporting.
        if self.halting.is_some() {
            self.publish();
            return;
        }
        let message = messages::alarm(code);
        match self.job.take() {
            Some(job) => (self.emit)(Event::JobFailed {
                kind: job.kind,
                message,
            }),
            None => (self.emit)(Event::Problem { message }),
        }
        self.publish();
    }

    /// The board's greeting: it has just started or been reset, so it remembers nothing
    /// we sent before.
    fn hear_welcome(&mut self, line: &str) {
        self.unanswered.clear();
        self.used = 0;
        let version = line.split(" [").next().unwrap_or(line);
        if !self.connected {
            self.mark_connected(version);
        } else if self.halting.take().is_some() {
            // Our own reset. A board with homing enabled locks itself after one; the head
            // was brought to rest first, so its position is still good and unlocking is safe.
            self.manual.clear();
            self.manual.push_back("$X".into());
        } else {
            // The board restarted by itself and has lost track of the head.
            self.manual.clear();
            self.forget_home();
            if let Some(job) = self.job.take() {
                (self.emit)(Event::JobFailed {
                    kind: job.kind,
                    message: messages::UNEXPECTED_RESTART.into(),
                });
            }
        }
    }

    /// The inside of a `<...>` status report.
    fn hear_status(&mut self, report: &str) {
        let mut fields = report.split('|');
        let word = fields.next().unwrap_or_default();
        let Some(state) = MachineState::parse(word) else {
            return;
        };
        self.state = state;
        self.hold_complete = word == "Hold:0" || word == "Hold";

        let mut machine = None;
        let mut work = None;
        let mut offset = (0.0, 0.0);
        for field in fields {
            if let Some(value) = field.strip_prefix("MPos:") {
                machine = parse_xy(value);
            } else if let Some(value) = field.strip_prefix("WPos:") {
                work = parse_xy(value);
            } else if let Some(value) = field.strip_prefix("WCO:") {
                offset = parse_xy(value).unwrap_or(offset);
            } else if let Some(value) = field.strip_prefix("FS:") {
                // Feed rate, then laser power.
                self.laser_power = parse_xy(value).map_or(0.0, |(_, power)| power);
            }
        }
        if let Some(position) = machine.or(work.map(|(x, y)| (x + offset.0, y + offset.1))) {
            self.position = position;
        }
        if self.awaiting_home && self.state == MachineState::Idle {
            self.awaiting_home = false;
            self.home = Some(self.position);
            self.shared.lock().unwrap().home = self.home;
        }

        self.mark_connected("Grbl");

        // Idle with every line accepted means the last move has finished: a report that
        // follows the final `ok` on the wire was written after it.
        let finished = self.state == MachineState::Idle
            && self.unanswered.iter().all(|sent| !sent.from_job)
            && self.job.as_ref().is_some_and(|job| job.accepted == job.lines.len());
        if finished {
            let job = self.job.take().expect("checked above");
            self.publish();
            (self.emit)(Event::JobFinished { kind: job.kind });
        } else {
            self.publish();
        }
    }

    fn publish(&mut self) {
        let (can_home, bed, area) = {
            let shared = self.shared.lock().unwrap();
            (
                shared.settings.get(&22).is_some_and(|&v| v != 0.0),
                self.home.and_then(|home| bed_from(home, &shared.settings, shared.travel)),
                area_from(&shared.settings, shared.travel),
            )
        };
        let snapshot = Snapshot {
            bed,
            area,
            // Power is only real while the head is moving through a burn.
            laser_on: self.laser_power > 0.0 && self.state == MachineState::Run,
            needs_home: can_home && self.home.is_none(),
            state: self.state,
            x: self.position.0,
            y: self.position.1,
            job: self.job.as_ref().map(|job| JobProgress {
                kind: job.kind,
                done: job.accepted,
                total: job.lines.len(),
                elapsed_secs: job.started.elapsed().as_secs_f64(),
                paused: self.state == MachineState::Hold,
            }),
        };
        self.shared.lock().unwrap().snapshot = snapshot.clone();
        (self.emit)(Event::Status(snapshot));
    }

    fn watch_for_silence(&mut self) -> Result<(), &'static str> {
        if self.connected {
            // A homing cycle legitimately ignores us until it is done.
            let homing = self.unanswered.iter().any(|sent| sent.homing);
            if !homing && self.last_heard.elapsed() > SILENCE_LIMIT {
                return Err(messages::DISCONNECTED);
            }
            return Ok(());
        }
        let waited = self.opened.elapsed();
        if waited > CONNECT_LIMIT {
            return Err(messages::NO_ANSWER);
        }
        // Some boards restart when the port opens and greet us; one that was already
        // running stays quiet, so ask it to reset once.
        if !self.nudged && waited > Duration::from_millis(2500) {
            self.nudged = true;
            self.wire.write(&[SOFT_RESET]).map_err(|_| messages::DISCONNECTED)?;
        }
        Ok(())
    }

    /// Send as many waiting lines as the board has room for.
    fn feed(&mut self) -> io::Result<()> {
        if !self.connected || self.halting.is_some() {
            return Ok(());
        }
        loop {
            let (line, from_job) = match (self.manual.front(), &self.job) {
                (Some(line), _) => (line.clone(), false),
                (None, Some(job)) if job.next < job.lines.len() => (job.lines[job.next].clone(), true),
                _ => return Ok(()),
            };
            let bytes = line.len() + 1;
            if self.used + bytes > RX_LIMIT && self.used > 0 {
                return Ok(());
            }
            self.wire.write(line.as_bytes())?;
            self.wire.write(b"\n")?;
            self.used += bytes;
            self.unanswered.push_back(Sent {
                bytes,
                from_job,
                homing: line == "$H",
            });
            if from_job {
                if let Some(job) = &mut self.job {
                    job.next += 1;
                }
            } else {
                self.remember(&format!("> {line}"));
                self.manual.pop_front();
                if line == "$H" {
                    // The board answers nothing until it has found the corner, so say
                    // what it is doing ourselves.
                    self.state = MachineState::Home;
                    self.publish();
                }
            }
        }
    }

    fn poll(&mut self) -> io::Result<()> {
        if self.last_poll.elapsed() >= POLL_EVERY {
            self.last_poll = Instant::now();
            self.wire.write(&[STATUS_QUERY])?;
        }
        Ok(())
    }
}

fn parse_xy(text: &str) -> Option<(f64, f64)> {
    let mut parts = text.split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    Some((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::simulator::{SimControl, Simulator};

    struct Rig {
        controller: Controller,
        sim: SimControl,
        events: Receiver<Event>,
    }

    fn rig(speedup: f64, homing_lock: bool) -> Rig {
        let (transport, sim) = Simulator::new(speedup, homing_lock);
        let (tx, events) = mpsc::channel();
        let controller = Controller::start(Box::new(transport), move |event| {
            let _ = tx.send(event);
        });
        let rig = Rig { controller, sim, events };
        rig.wait_for("connection", |e| matches!(e, Event::Connected { .. }));
        rig
    }

    impl Rig {
        /// Block until an event matches, failing the test if none does in time.
        fn wait_for(&self, what: &str, wanted: impl Fn(&Event) -> bool) -> Event {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.events.recv_timeout(left) {
                    Ok(event) if wanted(&event) => return event,
                    Ok(_) => {}
                    Err(_) => panic!("timed out waiting for {what}"),
                }
            }
        }

        fn wait_for_state(&self, state: MachineState) {
            self.wait_for("machine state", |e| matches!(e, Event::Status(s) if s.state == state));
        }
    }

    /// A zig-zag of `rows` engraved lines, 50 mm wide.
    fn zigzag(rows: usize) -> Vec<String> {
        let mut lines = vec!["G90".to_string(), "M4 S0".into(), "G1 F3000".into()];
        for row in 0..rows {
            let x = if row % 2 == 0 { 50 } else { 0 };
            lines.push(format!("G0 Y{:.1}", row as f64 * 0.1));
            lines.push(format!("G1 X{x} S800"));
        }
        lines.push("M5".into());
        lines.push("G0 X0 Y0".into());
        lines
    }

    #[test]
    fn runs_a_whole_job_without_overfilling_the_buffer() {
        let rig = rig(1e6, false);
        rig.controller.run(JobKind::Burn, zigzag(400));
        rig.wait_for("job to finish", |e| matches!(e, Event::JobFinished { kind: JobKind::Burn }));
        assert!(!rig.sim.overflowed());
        assert_eq!(rig.sim.burn_distance(), 400.0 * 50.0);
        assert_eq!(rig.sim.position(), [0.0, 0.0]);
    }

    #[test]
    fn reports_progress_while_running() {
        let rig = rig(200.0, false);
        rig.controller.run(JobKind::Burn, zigzag(200));
        let event = rig.wait_for("progress", |e| {
            matches!(e, Event::Status(s) if s.job.as_ref().is_some_and(|j| j.done > 20 && j.done < j.total))
        });
        let Event::Status(snapshot) = event else { unreachable!() };
        assert_eq!(snapshot.job.unwrap().total, 405);
        rig.wait_for("job to finish", |e| matches!(e, Event::JobFinished { .. }));
    }

    #[test]
    fn pause_holds_the_head_and_resume_finishes_the_job() {
        let rig = rig(50.0, false);
        rig.controller.run(JobKind::Burn, zigzag(60));
        rig.wait_for_state(MachineState::Run);
        rig.controller.pause();
        rig.wait_for("pause", |e| matches!(e, Event::Status(s) if s.job.as_ref().is_some_and(|j| j.paused)));
        let held = rig.sim.position();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(rig.sim.position(), held);
        rig.controller.resume();
        rig.wait_for("job to finish", |e| matches!(e, Event::JobFinished { .. }));
        assert_eq!(rig.sim.burn_distance(), 60.0 * 50.0);
    }

    #[test]
    fn stop_ends_the_job_and_leaves_the_machine_ready() {
        let rig = rig(50.0, false);
        rig.controller.run(JobKind::Burn, zigzag(200));
        rig.wait_for_state(MachineState::Run);
        rig.controller.stop();
        rig.wait_for("stop", |e| matches!(e, Event::JobStopped { kind: JobKind::Burn }));
        rig.wait_for_state(MachineState::Idle);
        let burned = rig.sim.burn_distance();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!rig.sim.is_moving());
        assert_eq!(rig.sim.burn_distance(), burned);
        assert!(burned < 200.0 * 50.0);
        // The machine takes a new job straight away.
        rig.controller.run(JobKind::Frame, vec!["G0 X1".into()]);
        rig.wait_for("next job", |e| matches!(e, Event::JobFinished { kind: JobKind::Frame }));
    }

    #[test]
    fn stop_unlocks_a_machine_that_locks_itself_on_reset() {
        let rig = rig(50.0, true);
        rig.controller.unlock();
        rig.wait_for_state(MachineState::Idle);
        rig.controller.run(JobKind::Burn, zigzag(200));
        rig.wait_for_state(MachineState::Run);
        rig.controller.stop();
        rig.wait_for("stop", |e| matches!(e, Event::JobStopped { .. }));
        rig.wait_for_state(MachineState::Idle);
    }

    #[test]
    fn a_rejected_line_fails_the_job_in_plain_words() {
        let rig = rig(50.0, false);
        let mut lines = zigzag(20);
        lines.insert(10, "G5 X1".into());
        rig.controller.run(JobKind::Burn, lines);
        let event = rig.wait_for("failure", |e| matches!(e, Event::JobFailed { .. }));
        let Event::JobFailed { message, .. } = event else { unreachable!() };
        assert!(message.contains("did not understand"), "{message}");
        rig.wait_for_state(MachineState::Idle);
        assert!(!rig.sim.is_moving());
    }

    #[test]
    fn an_alarm_fails_the_job_and_explains_itself() {
        let rig = rig(50.0, false);
        rig.controller.run(JobKind::Burn, zigzag(200));
        rig.wait_for_state(MachineState::Run);
        rig.sim.trip_alarm(1);
        let event = rig.wait_for("failure", |e| matches!(e, Event::JobFailed { .. }));
        let Event::JobFailed { message, .. } = event else { unreachable!() };
        assert!(message.contains("past the edge"), "{message}");
        rig.wait_for_state(MachineState::Alarm);
        rig.controller.unlock();
        rig.wait_for_state(MachineState::Idle);
    }

    #[test]
    fn a_pulled_cable_fails_the_job_and_reports_the_disconnect() {
        let rig = rig(50.0, false);
        rig.controller.run(JobKind::Burn, zigzag(200));
        rig.wait_for_state(MachineState::Run);
        rig.sim.unplug();
        rig.wait_for("failure", |e| matches!(e, Event::JobFailed { .. }));
        rig.wait_for("disconnect", |e| matches!(e, Event::Disconnected { .. }));
        assert!(!rig.controller.is_connected());
    }

    #[test]
    fn a_locked_machine_refuses_a_job_until_unlocked() {
        let rig = rig(1e6, true);
        rig.wait_for_state(MachineState::Alarm);
        rig.controller.run(JobKind::Burn, zigzag(5));
        rig.wait_for("refusal", |e| matches!(e, Event::JobFailed { .. }));
        rig.controller.home();
        rig.wait_for_state(MachineState::Idle);
        rig.controller.run(JobKind::Burn, zigzag(5));
        rig.wait_for("job to finish", |e| matches!(e, Event::JobFinished { .. }));
    }

    #[test]
    fn jogging_moves_the_head_and_can_be_cancelled() {
        let rig = rig(1e6, false);
        rig.wait_for_state(MachineState::Idle);
        rig.controller.jog(10.0, -5.0, 3000.0);
        rig.wait_for("jog", |e| matches!(e, Event::Status(s) if s.x == 10.0 && s.y == -5.0));

        let slow = super::tests::rig(1.0, false);
        slow.wait_for_state(MachineState::Idle);
        slow.controller.jog(300.0, 0.0, 600.0);
        slow.wait_for_state(MachineState::Jog);
        slow.controller.jog_cancel();
        slow.wait_for_state(MachineState::Idle);
        assert!(slow.sim.position()[0] < 300.0);
    }

    #[test]
    fn the_head_can_be_sent_back_to_a_remembered_spot() {
        let rig = rig(1e6, false);
        rig.wait_for_state(MachineState::Idle);
        rig.controller.jog(40.0, 25.0, 3000.0);
        rig.wait_for("jog", |e| matches!(e, Event::Status(s) if s.x == 40.0 && s.y == 25.0));
        // A job that sets its own origin and is stopped partway leaves the head elsewhere.
        rig.controller.run(JobKind::Burn, vec!["G92 X0 Y0".into(), "G0 X-7 Y3".into()]);
        rig.wait_for("job to finish", |e| matches!(e, Event::JobFinished { .. }));
        rig.controller.jog_to(40.0, 25.0, 3000.0);
        rig.wait_for("return", |e| matches!(e, Event::Status(s) if s.x == 40.0 && s.y == 25.0 && s.state == MachineState::Idle));
    }

    #[test]
    fn homing_tells_us_where_the_bed_is() {
        let rig = rig(1e6, true);
        rig.wait_for("the lock", |e| matches!(e, Event::Status(s) if s.state == MachineState::Alarm && s.needs_home));
        assert_eq!(rig.controller.bed(), None);
        rig.controller.home();
        rig.wait_for("homing to be reported", |e| matches!(e, Event::Status(s) if s.state == MachineState::Home));
        rig.wait_for("the corner", |e| matches!(e, Event::Status(s) if s.state == MachineState::Idle && !s.needs_home));
        assert_eq!(
            rig.controller.bed(),
            Some(Bed {
                min_x: 0.0,
                max_x: 400.0,
                min_y: 0.0,
                max_y: 400.0
            })
        );
    }

    #[test]
    fn an_alarm_forgets_where_the_bed_is() {
        let rig = rig(1e6, true);
        rig.controller.home();
        rig.wait_for("the corner", |e| matches!(e, Event::Status(s) if s.state == MachineState::Idle && !s.needs_home));
        rig.sim.trip_alarm(1);
        rig.wait_for("the alarm", |e| matches!(e, Event::Status(s) if s.state == MachineState::Alarm && s.needs_home));
        assert_eq!(rig.controller.bed(), None);
    }

    #[test]
    fn a_typed_working_area_replaces_what_the_engraver_reports() {
        let settings: HashMap<u32, f64> = [(130, 400.0), (131, 400.0), (27, 1.0), (23, 3.0)].into();
        let reported = area_from(&settings, None).unwrap();
        assert_eq!((reported.width_mm, reported.depth_mm, reported.typed), (400.0, 400.0, false));
        let typed = area_from(&settings, Some((300.0, 200.0))).unwrap();
        assert_eq!((typed.width_mm, typed.depth_mm, typed.typed), (300.0, 200.0, true));
        assert_eq!(typed.reported, Some((400.0, 400.0)));
        let bed = bed_from((0.0, 0.0), &settings, Some((300.0, 200.0))).unwrap();
        assert_eq!((bed.width(), bed.height()), (299.0, 199.0));
        // Nothing is known before the engraver has listed its settings.
        assert!(area_from(&HashMap::new(), None).is_none());
    }

    #[test]
    fn stopping_a_job_keeps_the_bed() {
        let rig = rig(100.0, true);
        rig.controller.home();
        rig.wait_for("the corner", |e| matches!(e, Event::Status(s) if s.state == MachineState::Idle && !s.needs_home));
        let bed = rig.controller.bed();
        assert!(bed.is_some());
        rig.controller.run(JobKind::Burn, zigzag(200));
        rig.wait_for("progress", |e| matches!(e, Event::Status(s) if s.job.as_ref().is_some_and(|j| j.done > 5)));
        rig.controller.stop();
        rig.wait_for("the stop", |e| matches!(e, Event::JobStopped { .. }));
        rig.wait_for("ready again", |e| matches!(e, Event::Status(s) if s.state == MachineState::Idle && s.job.is_none()));
        assert_eq!(rig.controller.bed(), bed);
        assert!(!rig.controller.snapshot().needs_home);
    }

    #[test]
    fn a_board_that_cannot_home_never_asks_to() {
        let rig = rig(1e6, false);
        rig.wait_for_state(MachineState::Idle);
        rig.wait_for("settings", |_| rig.controller.setting(22).is_some());
        assert!(!rig.controller.snapshot().needs_home);
        assert_eq!(rig.controller.bed(), None);
    }

    #[test]
    fn says_when_the_laser_is_burning() {
        let rig = rig(20.0, false);
        rig.wait_for_state(MachineState::Idle);
        assert!(!rig.controller.snapshot().laser_on);
        rig.controller.run(JobKind::Burn, zigzag(100));
        rig.wait_for("the laser to light", |e| matches!(e, Event::Status(s) if s.laser_on));
        rig.wait_for("the end", |e| matches!(e, Event::JobFinished { .. }));
        rig.wait_for("the laser to go out", |e| matches!(e, Event::Status(s) if !s.laser_on && s.state == MachineState::Idle));
    }

    #[test]
    fn the_bed_is_reported_with_the_position() {
        let rig = rig(1e6, true);
        rig.controller.home();
        let event = rig.wait_for("the corner", |e| matches!(e, Event::Status(s) if s.bed.is_some()));
        let Event::Status(snapshot) = event else { unreachable!() };
        assert_eq!(snapshot.bed, rig.controller.bed());
    }

    #[test]
    fn reads_the_boards_settings_on_connection() {
        let rig = rig(1e6, true);
        rig.wait_for_state(MachineState::Alarm);
        let deadline = Instant::now() + Duration::from_secs(5);
        while rig.controller.setting(22).is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(rig.controller.setting(22), Some(1.0));
        assert_eq!(rig.controller.setting(130), Some(400.0));
    }
}
