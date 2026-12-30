//! Modelo editável do programa (domínio), sem geometria de pixels.
//!
//! Os sprites/máscaras de 96x96 ficam na IDE, não aqui: o core só conhece
//! a semântica dos elementos e dos tags.

pub use openlogic_protocol::target::{EspChip, EspOption, TargetError, TargetSetup};
pub use openlogic_protocol::wire::{
    Binding, DataType, FunctionId, GpioConfig, Language, LadderElementKind, MAX_ELEMENT_ARGS,
    MAX_FUNCTION_ARGS, OperandWire as Operand, PinDirection, PinPull, RungId, TagId, TagWire,
    Value,
};

pub mod element;
pub mod error;
pub mod function;
pub mod language;
pub mod program;
pub mod tag;

pub use element::Element;
pub use error::ModelError;
pub use function::{Function, Local, Param};
pub use program::{Program, Rung};
pub use tag::{Tag, TagError};
