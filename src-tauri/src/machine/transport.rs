//! The wire between Photon Finish and a Grbl controller.

use std::io;
use std::time::Duration;

/// The Comgo Z1's fixed serial speed (manual, Troubleshooting 2).
pub const BAUD: u32 = 115_200;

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
    pub fn open(path: &str) -> io::Result<Self> {
        let port = serialport::new(path, BAUD)
            .timeout(Duration::from_millis(10))
            .open()
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self { port })
    }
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
    fn skips_ports_that_are_never_an_engraver() {
        assert!(!is_candidate("/dev/cu.Bluetooth-Incoming-Port"));
        assert!(!is_candidate("/dev/cu.debug-console"));
        assert!(!is_candidate("/dev/tty.wchusbserial1410"));
        assert!(is_candidate("/dev/cu.wchusbserial1410"));
        assert!(is_candidate("COM3"));
    }
}
