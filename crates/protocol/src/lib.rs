//! Protocolo de fio entre IDE, core e firmware.
//!
//! Tudo aqui é `no_std` e usa apenas inteiros de largura fixa: o mesmo bytes
//! deve ser decodificado tanto num host de 64 bits quanto no ESP32 de 32 bits.

#![no_std]

pub mod frame;
pub mod message;
pub mod target;
pub mod version;
pub mod wire;

pub use frame::{FrameDecoder, FrameEncoder, FrameError, MAX_ENCODED, MAX_PAYLOAD};
pub use message::{Envelope, ErrorKind, MAX_IR_BYTES, MAX_TAGS, Payload, Request, Response};
pub use target::{
    EspChip, EspOption, MODULES, TargetError, TargetSetup, chip_for_module,
};
pub use wire::{
    DECIMAL_FRACTION_DIGITS, DECIMAL_SCALE, DataType, FunctionId, MAX_ELEMENT_ARGS,
    MAX_FUNCTION_ARGS, RungId, TagId, TypeCategory, TypeInfo, Value,
};
pub use version::PROTOCOL_VERSION;
