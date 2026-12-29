//! The wire between Photon Finish and a Grbl controller.

use std::io;
use std::time::Duration;

/// The serial speeds a Comgo Z1 may talk at, the likeliest first. The manual gives
/// 115200, but boards with newer firmware answer only at a faster one: an engraver
/// greeting itself as "COMGO V2.1" was found at 921600, and owners report 230400 too.
/// Nobody should have to choose, so each is tried in turn.
pub const SPEEDS: [u32; 4] = [115_200, 921_600, 230_400, 57_600];
/// How long to wait for a reply at each speed.
const ANSWER_WAIT: Duration = Duration::from_millis(500);

/// USB vendor id of the WCH CH340 serial chip on the Comgo Z1 board.
const CH340_VENDOR: u16 = 0x1A86;

/// A byte stream to a controller. `read` returns `Ok(0)` when nothing arrived in time.
pub trait Transport: Send {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>;
}

/// A USB serial port.
pub struct SerialTransport {
    port: Box<dyn serialport::SerialPort>,
}

impl SerialTransport {
    /// Open the port at whichever speed the engraver answers at. One that answers at
    /// none (it may be restarting, which some boards do when the port opens) is opened
    /// at the manual's speed, where its greeting will be heard if it comes.
    pub fn open(path: &str) -> io::Result<Self> {
        for speed in SPEEDS {
            let mut wire = Self::open_at(path, speed)?;
            if wire.answers() {
                return Ok(wire);
            }
        }
        Self::open_at(path, SPEEDS[0])
    }

    fn open_at(path: &str, speed: u32) -> io::Result<Self> {
        let port = serialport::new(path, speed)
            .timeout(Duration::from_millis(10))
            .open()
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self { port })
    }

    /// Ask where the laser head is, which moves nothing, and see whether a report
    /// comes back. At the wrong speed the engraver hears noise and says nothing, or
    /// what comes back is noise.
    fn answers(&mut self) -> bool {
        if Transport::write(self, b"?").is_err() {
            return false;
        }
        let asked = std::time::Instant::now();
        let mut heard = Vec::new();
        let mut buf = [0u8; 256];
        while asked.elapsed() < ANSWER_WAIT {
            match Transport::read(self, &mut buf) {
                Ok(n) => heard.extend_from_slice(&buf[..n]),
                Err(_) => return false,
            }
            if is_report(&heard) {
                return true;
            }
        }
        false
    }
}

/// True when the bytes hold a status report, such as `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`,
/// or the engraver's greeting.
fn is_report(heard: &[u8]) -> bool {
    let text = String::from_utf8_lossy(heard);
    text.contains("Grbl ")
        || text.lines().any(|line| {
            let line = line.trim();
            line.starts_with('<') && line.ends_with('>') && line.contains('|') && line.is_ascii()
        })
}

impl Transport for SerialTransport {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        io::Write::write_all(&mut self.port, bytes)
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match io::Read::read(&mut self.port, buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
            Err(e) => Err(e),
        }
    }
}

/// A serial port the engraver might be on.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PortInfo {
    pub path: String,
    /// True when the port is a CH340, the chip the Comgo Z1 uses.
    pub likely: bool,
}

/// Serial ports on this computer, the most likely engraver first.
pub fn list_ports() -> Vec<PortInfo> {
    let mut ports: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| is_candidate(&p.port_name))
        .map(|p| {
            let likely = match &p.port_type {
                serialport::SerialPortType::UsbPort(usb) => usb.vid == CH340_VENDOR,
                _ => false,
            } || p.port_name.contains("wchusbserial");
            PortInfo {
                path: p.port_name,
                likely,
            }
        })
        .collect();
    ports.sort_by_key(|p| !p.likely);
    ports
}

/// Leave out ports that are never an engraver, and macOS's duplicate `tty.` names.
fn is_candidate(name: &str) -> bool {
    let lower = name.to_lowercase();
    !(lower.contains("bluetooth")
        || lower.contains("debug-console")
        || lower.contains("wlan-debug")
        || lower.starts_with("/dev/tty."))
}

#[cfg(test)]
mod tests {
    use super::is_candidate;

    #[test]
    fn knows_an_answer_from_noise() {
        assert!(super::is_report(b"<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>\r\n"));
        assert!(super::is_report(b"\r\nGrbl 1.1f ['$' for help]\r\n"));
        assert!(super::is_report(b"ok\r\n<Alarm|MPos:1.000,2.000,0.000|FS:0,0>\r\n"));
        assert!(!super::is_report(b""));
        assert!(!super::is_report(b"<Idle|MPos:0.0"));
        assert!(!super::is_report(&[0xfe, 0x00, 0x3c, 0x80, 0xff, 0x3e, 0x0a]));
        assert!(!super::is_report(b"error:2\r\n"));
    }

    #[test]
    fn the_manuals_speed_is_tried_first() {
        assert_eq!(super::SPEEDS[0], 115_200);
        assert!(super::SPEEDS.contains(&921_600) && super::SPEEDS.contains(&230_400));
    }

    #[test]
    fn skips_ports_that_are_never_an_engraver() {
        assert!(!is_candidate("/dev/cu.Bluetooth-Incoming-Port"));
        assert!(!is_candidate("/dev/cu.debug-console"));
        assert!(!is_candidate("/dev/tty.wchusbserial1410"));
        assert!(is_candidate("/dev/cu.wchusbserial1410"));
        assert!(is_candidate("COM3"));
    }
}
