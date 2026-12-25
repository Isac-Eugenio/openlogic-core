//! Framing COBS sobre postcard: o byte `0x00` delimita mensagens e permite
//! ressincronizar a linha serial após ruído ou bytes perdidos.

use serde::{Serialize, de::DeserializeOwned};

use crate::message::Envelope;
use crate::version::PROTOCOL_VERSION;

/// Tamanho máximo de uma mensagem serializada (antes do COBS).
pub const MAX_PAYLOAD: usize = 1024;
/// Espaço máximo ocupado por uma mensagem COBS + terminador `0x00`.
pub const MAX_ENCODED: usize = MAX_PAYLOAD + MAX_PAYLOAD.div_ceil(254) + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    TooLarge,
    BadFrame,
    BadVersion,
}

pub struct FrameEncoder {
    buf: [u8; MAX_ENCODED],
}

impl FrameEncoder {
    pub const fn new() -> Self {
        Self { buf: [0; MAX_ENCODED] }
    }

    /// Serializa `value` em postcard + COBS, incluindo o terminador `0x00`.
    pub fn encode<T: Serialize>(&mut self, value: &T) -> Result<&[u8], FrameError> {
        let used = postcard::to_slice_cobs(value, &mut self.buf).map_err(|_| FrameError::TooLarge)?;
        Ok(used)
    }
}

impl Default for FrameEncoder {
    fn default() -> Self {
        Self::new()
    }
}

/// Decoder incremental: alimente byte a byte conforme chegam da serial.
pub struct FrameDecoder {
    buf: [u8; MAX_ENCODED],
    len: usize,
}

impl FrameDecoder {
    pub const fn new() -> Self {
        Self {
            buf: [0; MAX_ENCODED],
            len: 0,
        }
    }

    /// Retorna `Some(envelope)` quando o terminador `0x00` fecha um frame válido.
    pub fn push(&mut self, byte: u8) -> Result<Option<Envelope>, FrameError> {
        if byte == 0x00 {
            if self.len == 0 {
                return Ok(None); // sentinela extra / ruído entre frames
            }
            self.buf[self.len] = 0x00;
            self.len += 1;
            let slice = &mut self.buf[..self.len];
            self.len = 0;

            let env: Envelope = postcard::from_bytes_cobs(slice).map_err(|_| FrameError::BadFrame)?;
            if env.version != PROTOCOL_VERSION {
                return Err(FrameError::BadVersion);
            }
            Ok(Some(env))
        } else {
            if self.len >= MAX_ENCODED - 1 {
                self.len = 0;
                return Err(FrameError::TooLarge);
            }
            self.buf[self.len] = byte;
            self.len += 1;
            Ok(None)
        }
    }

    /// Variante genérica para decodificar frames que não sejam `Envelope`.
    pub fn decode<T: DeserializeOwned>(raw: &mut [u8]) -> Result<T, FrameError> {
        postcard::from_bytes_cobs(raw).map_err(|_| FrameError::BadFrame)
    }
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}
