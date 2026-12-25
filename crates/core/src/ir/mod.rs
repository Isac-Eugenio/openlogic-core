//! Representação intermediária canônica: é o contrato entre o editor,
//! o interpretador e o gerador de código.

pub mod instr;

pub use instr::{CmpOp, Instr, IrProgram, RungCode};
