//! Mensagens trocadas entre IDE e core/firmware.

use heapless::Vec;
use serde::{Deserialize, Serialize};

use crate::version::PROTOCOL_VERSION;
use crate::wire::{TagId, TagWire, Value};

pub const MAX_TAGS: usize = 128;
pub const MAX_IR_BYTES: usize = 768;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u8,
    pub payload: Payload,
}

impl Envelope {
    pub fn new(payload: Payload) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            payload,
        }
    }

    pub fn is_supported_version(&self) -> bool {
        self.version == PROTOCOL_VERSION
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Payload {
    Request(Request),
    Response(Response),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Ping,
    /// Programa compilado para IR (postcard puro, sem COBS interno).
    LoadIr { bytes: Vec<u8, MAX_IR_BYTES> },
    SetTag { id: TagId, value: Value },
    Run,
    Stop,
    Poll,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Response {
    Pong { version: u8 },
    Ack,
    Snapshot {
        scan: u32,
        tags: Vec<TagWire, MAX_TAGS>,
    },
    Error(ErrorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ErrorKind {
    BadVersion,
    BadFrame,
    BadProgram,
    UnknownTag,
    TypeMismatch,
    Busy,
    Io,
}
