//! Modelo editável do programa (domínio), sem geometria de pixels.
//!
//! Os sprites/máscaras de 96x96 ficam na IDE, não aqui: o core só conhece
//! a semântica dos elementos e dos tags.

pub use logic_protocol::target::{EspChip, EspOption, TargetError, TargetSetup};
pub use logic_protocol::wire::{
    Binding, DataType, GpioConfig, Language, LadderElementKind, OperandWire as Operand,
    PinDirection, PinPull, RungId, TagId, TagWire, Value,
};

pub mod element;
pub mod language;
pub mod program;
pub mod tag;

pub use element::Element;
pub use program::{Program, Rung};
pub use tag::{Tag, TagError};
