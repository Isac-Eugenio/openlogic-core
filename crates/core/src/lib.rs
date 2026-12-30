//! Núcleo do OpenLogic Studio.
//!
//! `no_std + alloc`: sem UI, sem I/O e sem runtime assíncrono. Compila para o
//! desktop (testes, IDE local) e para o ESP32 (firmware que interpreta o IR).
//! A fronteira de bytes é `openlogic_protocol::Envelope`.

#![no_std]

extern crate alloc;

pub mod codegen;
pub mod compile;
pub mod ir;
pub mod model;
pub mod runtime;
pub mod service;

pub use service::{CoreService, Service};
