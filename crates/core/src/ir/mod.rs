//! Representação intermediária canônica: é o contrato entre o editor,
//! o interpretador e o gerador de código.

pub mod instr;

pub use instr::{
    CmpOp, CounterKind, FunctionCode, Instr, IrOperand, IrProgram, MathOp, RungCode, TimerKind,
    VarRef,
};
