//! Fronteira de I/O do core: recebe e envia bytes, sem saber o que são.

pub mod mock;
#[cfg(feature = "desktop")]
pub mod esp_generate;
#[cfg(feature = "desktop")]
pub mod serial;

/// Leitura/escrita byte a byte, suficiente para UART/USB-CDC e fácil de testar.
pub trait Transport {
    type Error;

    fn send(&mut self, byte: u8) -> Result<(), Self::Error>;
    fn send_all(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
        for byte in bytes {
            self.send(*byte)?;
        }
        Ok(())
    }
    /// `None` quando não há byte disponível agora (não bloqueante).
    fn recv(&mut self) -> Result<Option<u8>, Self::Error>;
}
