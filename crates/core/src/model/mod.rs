//! Modelo editável do programa (domínio), sem geometria de pixels.
//!
//! Os sprites/máscaras de 96x96 ficam na IDE, não aqui: o core só conhece
//! a semântica dos elementos e dos tags.

pub use openlogic_protocol::target::{EspChip, EspOption, TargetError, TargetSetup};
pub use openlogic_protocol::wire::{
    Binding, DECIMAL_FRACTION_DIGITS, DECIMAL_SCALE, DataType, FunctionId, GpioConfig, Language,
    LadderElementKind, MAX_ELEMENT_ARGS, MAX_FUNCTION_ARGS, OperandWire as Operand,
    PinDirection, PinPull, RungId, TagId, TagWire, TypeCategory, TypeInfo, Value,
};

pub mod counters;
pub mod element;
pub mod error;
pub mod function;
pub mod language;
pub mod program;
pub mod tag;
pub mod timers;
pub mod types;

pub use element::Element;
pub use error::ModelError;
pub use function::{Function, Local, Param};
pub use program::{Program, Rung};
pub use tag::{Tag, TagError};
pub use types::{
    EnumVariant, MAX_ARRAY_LENGTH, MAX_ENUM_VARIANTS, MAX_STRUCT_FIELDS, MAX_TYPE_BITS,
    MAX_TYPE_BYTES, MAX_TYPE_DEPTH, PlcType, StructField, TypeError,
};
