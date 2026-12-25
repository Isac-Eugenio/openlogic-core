//! Transporte serial para o host (feature `desktop`).

use serialport::SerialPort;

use crate::Transport;

pub struct SerialTransport {
    port: Box<dyn SerialPort>,
}

impl SerialTransport {
    pub fn new(port: Box<dyn SerialPort>) -> Self {
        Self { port }
    }

    pub fn open(path: &str, baud_rate: u32) -> Result<Self, serialport::Error> {
        let port = serialport::new(path, baud_rate)
            .timeout(std::time::Duration::from_millis(10))
            .open()?;
        Ok(Self::new(port))
    }
}

impl Transport for SerialTransport {
    type Error = std::io::Error;

    fn send(&mut self, byte: u8) -> Result<(), Self::Error> {
        self.port.write_all(&[byte])
    }

    fn recv(&mut self) -> Result<Option<u8>, Self::Error> {
        let mut buf = [0u8; 1];
        match self.port.read(&mut buf) {
            Ok(0) => Ok(None),
            Ok(_) => Ok(Some(buf[0])),
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => Ok(None),
            Err(err) => Err(err),
        }
    }
}
