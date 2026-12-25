//! Interpretador de scan cíclico sobre o IR.
//! Não possui valores: lê e escreve através de `TagBackend`.

use crate::ir::{CmpOp, Instr, IrProgram};
use crate::model::{Operand, TagId, Value};
use crate::runtime::{TagBackend, TagError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmError {
    StackUnderflow,
    StackOverflow,
    UnknownTag(TagId),
    TypeMismatch,
}

impl From<TagError> for VmError {
    fn from(err: TagError) -> Self {
        match err {
            TagError::Unknown(id) => VmError::UnknownTag(id),
            TagError::TypeMismatch { .. } => VmError::TypeMismatch,
            TagError::Full => VmError::StackOverflow,
        }
    }
}

fn push(stack: &mut heapless::Vec<bool, 8>, value: bool) -> Result<(), VmError> {
    stack.push(value).map_err(|_| VmError::StackOverflow)
}

#[derive(Debug, Clone)]
pub struct Vm {
    ir: IrProgram,
    scan: u32,
    running: bool,
}

impl Vm {
    pub fn new(ir: IrProgram) -> Self {
        Self {
            ir,
            scan: 0,
            running: false,
        }
    }

    pub fn ir(&self) -> &IrProgram {
        &self.ir
    }

    pub fn scan_count(&self) -> u32 {
        self.scan
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn set_running(&mut self, running: bool) {
        self.running = running;
    }

    /// Um ciclo completo com publicação seqlock (begin/end).
    pub fn scan_cycle<B: TagBackend>(&mut self, tags: &B) -> Result<(), VmError> {
        tags.begin_scan();
        let result = self.eval_rungs(tags);
        tags.end_scan();
        result
    }

    /// Avalia todos os rungs em ordem, sem mexer no seqlock
    /// (usado por `ScanCycle`, que envolve o ciclo inteiro).
    pub fn eval_rungs<B: TagBackend>(&mut self, tags: &B) -> Result<(), VmError> {
        for rung in &self.ir.rungs {
            let mut stack: heapless::Vec<bool, 8> = heapless::Vec::new();
            for instr in &rung.code {
                match *instr {
                    Instr::LoadBool(id) => push(&mut stack, bool_of(tags, id)?)?,
                    Instr::LoadNot(id) => push(&mut stack, !bool_of(tags, id)?)?,
                    Instr::LoadCompare { lhs, rhs, op } => {
                        let result = compare(lhs, rhs, op, tags)?;
                        push(&mut stack, result)?;
                    }
                    Instr::And => {
                        let b = stack.pop().ok_or(VmError::StackUnderflow)?;
                        let a = stack.pop().ok_or(VmError::StackUnderflow)?;
                        push(&mut stack, a && b)?;
                    }
                    Instr::Or => {
                        let b = stack.pop().ok_or(VmError::StackUnderflow)?;
                        let a = stack.pop().ok_or(VmError::StackUnderflow)?;
                        push(&mut stack, a || b)?;
                    }
                    Instr::StoreBool(id) => {
                        let value = stack.pop().ok_or(VmError::StackUnderflow)?;
                        tags.set(id, Value::Bool(value))?;
                    }
                    Instr::SetBool(id) => {
                        if stack.pop().ok_or(VmError::StackUnderflow)? {
                            tags.set(id, Value::Bool(true))?;
                        }
                    }
                    Instr::ResetBool(id) => {
                        if stack.pop().ok_or(VmError::StackUnderflow)? {
                            let initial = tags.initial(id).ok_or(VmError::UnknownTag(id))?;
                            if !matches!(initial, Value::Bool(_)) {
                                return Err(VmError::TypeMismatch);
                            }
                            tags.set(id, initial)?;
                        }
                    }
                }
            }
        }
        self.scan = self.scan.wrapping_add(1);
        Ok(())
    }
}

fn bool_of<B: TagBackend>(tags: &B, id: TagId) -> Result<bool, VmError> {
    match tags.get(id).ok_or(VmError::UnknownTag(id))? {
        Value::Bool(b) => Ok(b),
        _ => Err(VmError::TypeMismatch),
    }
}

fn resolve<B: TagBackend>(operand: Operand, tags: &B) -> Result<Value, VmError> {
    match operand {
        Operand::Literal(value) => Ok(value),
        Operand::Tag(id) => tags.get(id).ok_or(VmError::UnknownTag(id)),
    }
}

fn compare<B: TagBackend>(
    lhs: Operand,
    rhs: Operand,
    op: CmpOp,
    tags: &B,
) -> Result<bool, VmError> {
    let a = resolve(lhs, tags)?;
    let b = resolve(rhs, tags)?;
    match (a, b) {
        (Value::Bool(a), Value::Bool(b)) => Ok(match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            _ => return Err(VmError::TypeMismatch),
        }),
        (Value::Int(a), Value::Int(b)) => Ok(match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
        }),
        (Value::Real(a), Value::Real(b)) => Ok(match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
        }),
        (Value::Time(a), Value::Time(b)) => Ok(match op {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
        }),
        _ => Err(VmError::TypeMismatch),
    }
}
