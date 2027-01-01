//! Interpretador de scan cíclico sobre o IR.
//! Não possui valores: lê e escreve através de `TagBackend` (globais) e de um
//! frame temporário para parâmetros/locais das funções.

use alloc::vec::Vec;

use crate::ir::{CmpOp, Instr, IrOperand, IrProgram, MathOp, VarRef};
use crate::model::{
    DataType, FunctionId, TagId, Value, DECIMAL_SCALE, MAX_ELEMENT_ARGS, MAX_FUNCTION_ARGS,
};
use crate::runtime::{TagBackend, TagError};

/// Profundidade máxima de chamadas de função (sem recursão; proteção extra).
pub const MAX_CALL_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmError {
    StackUnderflow,
    StackOverflow,
    UnknownTag(TagId),
    TypeMismatch,
    UnknownFunction(FunctionId),
    CallDepthExceeded,
    LocalOutsideFunction,
    ReturnOutsideFunction,
    DivideByZero,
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

#[derive(Debug, Clone, Copy)]
struct Frame {
    base: usize,
    slots: usize,
}

enum Outcome {
    Normal,
    Returned(Option<Value>),
}

#[derive(Debug, Clone)]
pub struct Vm {
    ir: IrProgram,
    scan: u32,
    running: bool,
    frames: Vec<Frame>,
    locals: Vec<Value>,
    initials: Vec<Value>,
}

impl Vm {
    pub fn new(ir: IrProgram) -> Self {
        let max_slots = ir
            .functions
            .iter()
            .map(|function| function.param_types.len() + function.locals.len())
            .max()
            .unwrap_or(0);
        let capacity = max_slots.saturating_mul(MAX_CALL_DEPTH);
        Self {
            ir,
            scan: 0,
            running: false,
            frames: Vec::with_capacity(MAX_CALL_DEPTH),
            locals: Vec::with_capacity(capacity),
            initials: Vec::with_capacity(capacity),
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

    /// Avalia todos os rungs da main em ordem, sem mexer no seqlock
    /// (usado por `ScanCycle`, que envolve o ciclo inteiro).
    pub fn eval_rungs<B: TagBackend>(&mut self, tags: &B) -> Result<(), VmError> {
        let mut machine = Machine {
            ir: &self.ir,
            frames: &mut self.frames,
            locals: &mut self.locals,
            initials: &mut self.initials,
        };
        match machine.eval_program(tags)? {
            Outcome::Normal => {}
            Outcome::Returned(_) => return Err(VmError::ReturnOutsideFunction),
        }
        self.scan = self.scan.wrapping_add(1);
        Ok(())
    }
}

struct Machine<'a> {
    ir: &'a IrProgram,
    frames: &'a mut Vec<Frame>,
    locals: &'a mut Vec<Value>,
    initials: &'a mut Vec<Value>,
}

impl<'a> Machine<'a> {
    fn eval_program<B: TagBackend>(&mut self, tags: &B) -> Result<Outcome, VmError> {
        let ir = self.ir;
        for rung in &ir.rungs {
            match self.eval_rung_code(&rung.code, tags)? {
                Outcome::Normal => {}
                returned => return Ok(returned),
            }
        }
        Ok(Outcome::Normal)
    }

    fn eval_rung_code<B: TagBackend>(
        &mut self,
        code: &[Instr],
        tags: &B,
    ) -> Result<Outcome, VmError> {
        let mut stack: heapless::Vec<bool, 8> = heapless::Vec::new();
        for instr in code {
            match instr {
                Instr::LoadBool(var) => push(&mut stack, self.bool_of(*var, tags)?)?,
                Instr::LoadNot(var) => push(&mut stack, !self.bool_of(*var, tags)?)?,
                Instr::LoadConst(value) => push(&mut stack, *value)?,
                Instr::LoadCompare { lhs, rhs, op } => {
                    let result = self.compare(*lhs, *rhs, *op, tags)?;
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
                Instr::Xor => {
                    let b = stack.pop().ok_or(VmError::StackUnderflow)?;
                    let a = stack.pop().ok_or(VmError::StackUnderflow)?;
                    push(&mut stack, a ^ b)?;
                }
                Instr::Not => {
                    let value = stack.pop().ok_or(VmError::StackUnderflow)?;
                    push(&mut stack, !value)?;
                }
                Instr::Dup => {
                    let top = *stack.last().ok_or(VmError::StackUnderflow)?;
                    push(&mut stack, top)?;
                }
                Instr::StoreBool(var) => {
                    let value = stack.pop().ok_or(VmError::StackUnderflow)?;
                    self.set_var(*var, Value::Bool(value), tags)?;
                }
                Instr::SetBool(var) => {
                    if stack.pop().ok_or(VmError::StackUnderflow)? {
                        self.set_var(*var, Value::Bool(true), tags)?;
                    }
                }
                Instr::ResetBool(var) => {
                    if stack.pop().ok_or(VmError::StackUnderflow)? {
                        let initial = self.initial_of(*var, tags)?;
                        if !matches!(initial, Value::Bool(_)) {
                            return Err(VmError::TypeMismatch);
                        }
                        self.set_var(*var, initial, tags)?;
                    }
                }
                Instr::Math { op, args, dest } => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        let mut values: heapless::Vec<Value, MAX_ELEMENT_ARGS> =
                            heapless::Vec::new();
                        for arg in args {
                            values
                                .push(self.resolve_operand(*arg, tags)?)
                                .map_err(|_| VmError::StackOverflow)?;
                        }
                        let result = eval_math(*op, &values)?;
                        self.set_var(*dest, result, tags)?;
                    }
                }
                Instr::Call {
                    function,
                    args,
                    dest,
                } => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        let mut values: heapless::Vec<Value, MAX_FUNCTION_ARGS> = heapless::Vec::new();
                        for arg in args {
                            let value = self.resolve_operand(*arg, tags)?;
                            values.push(value).map_err(|_| VmError::StackOverflow)?;
                        }
                        let returned = self.call_function(*function, &values, tags)?;
                        if let (Some(dest), Some(value)) = (*dest, returned) {
                            self.set_var(dest, value, tags)?;
                        }
                    }
                }
                Instr::Return(value) => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        if self.frames.is_empty() {
                            return Err(VmError::ReturnOutsideFunction);
                        }
                        let returned = match *value {
                            Some(operand) => Some(self.resolve_operand(operand, tags)?),
                            None => None,
                        };
                        return Ok(Outcome::Returned(returned));
                    }
                }
            }
        }
        Ok(Outcome::Normal)
    }

    fn call_function<B: TagBackend>(
        &mut self,
        function_id: FunctionId,
        args: &[Value],
        tags: &B,
    ) -> Result<Option<Value>, VmError> {
        let ir = self.ir;
        let function_index = ir
            .functions
            .iter()
            .position(|function| function.id == function_id)
            .ok_or(VmError::UnknownFunction(function_id))?;
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(VmError::CallDepthExceeded);
        }
        let function = &ir.functions[function_index];
        if args.len() != function.param_types.len() {
            return Err(VmError::TypeMismatch);
        }

        let base = self.locals.len();
        let slots = function.param_types.len() + function.locals.len();
        for &value in args {
            self.locals.push(value);
            self.initials.push(value);
        }
        for &value in &function.locals {
            self.locals.push(value);
            self.initials.push(value);
        }
        self.frames.push(Frame { base, slots });

        let mut outcome = Outcome::Normal;
        for rung in &function.rungs {
            match self.eval_rung_code(&rung.code, tags) {
                Ok(Outcome::Normal) => {}
                Ok(returned) => {
                    outcome = returned;
                    break;
                }
                Err(err) => {
                    self.cleanup_frame(base);
                    return Err(err);
                }
            }
        }
        self.cleanup_frame(base);
        Ok(match outcome {
            Outcome::Normal => None,
            Outcome::Returned(value) => value,
        })
    }

    fn cleanup_frame(&mut self, base: usize) {
        self.locals.truncate(base);
        self.initials.truncate(base);
        self.frames.pop();
    }

    fn current_frame(&self) -> Result<Frame, VmError> {
        self.frames
            .last()
            .copied()
            .ok_or(VmError::LocalOutsideFunction)
    }

    fn local_index(&self, slot: u16) -> Result<usize, VmError> {
        let frame = self.current_frame()?;
        if slot as usize >= frame.slots {
            return Err(VmError::LocalOutsideFunction);
        }
        Ok(frame.base + slot as usize)
    }

    fn read_local(&self, slot: u16) -> Result<Value, VmError> {
        let index = self.local_index(slot)?;
        self.locals
            .get(index)
            .copied()
            .ok_or(VmError::LocalOutsideFunction)
    }

    fn write_local(&mut self, slot: u16, value: Value) -> Result<(), VmError> {
        let index = self.local_index(slot)?;
        let target = self
            .locals
            .get_mut(index)
            .ok_or(VmError::LocalOutsideFunction)?;
        *target = value;
        Ok(())
    }

    fn initial_local(&self, slot: u16) -> Result<Value, VmError> {
        let index = self.local_index(slot)?;
        self.initials
            .get(index)
            .copied()
            .ok_or(VmError::LocalOutsideFunction)
    }

    fn get_var<B: TagBackend>(&self, var: VarRef, tags: &B) -> Result<Value, VmError> {
        match var {
            VarRef::Global(id) => tags.get(id).ok_or(VmError::UnknownTag(id)),
            VarRef::Local(slot) => self.read_local(slot),
        }
    }

    fn set_var<B: TagBackend>(
        &mut self,
        var: VarRef,
        value: Value,
        tags: &B,
    ) -> Result<(), VmError> {
        match var {
            VarRef::Global(id) => tags.set(id, value).map_err(VmError::from),
            VarRef::Local(slot) => self.write_local(slot, value),
        }
    }

    fn initial_of<B: TagBackend>(&self, var: VarRef, tags: &B) -> Result<Value, VmError> {
        match var {
            VarRef::Global(id) => tags.initial(id).ok_or(VmError::UnknownTag(id)),
            VarRef::Local(slot) => self.initial_local(slot),
        }
    }

    fn bool_of<B: TagBackend>(&self, var: VarRef, tags: &B) -> Result<bool, VmError> {
        match self.get_var(var, tags)? {
            Value::Bool(value) => Ok(value),
            _ => Err(VmError::TypeMismatch),
        }
    }

    fn resolve_operand<B: TagBackend>(
        &self,
        operand: IrOperand,
        tags: &B,
    ) -> Result<Value, VmError> {
        match operand {
            IrOperand::Literal(value) => Ok(value),
            IrOperand::Var(var) => self.get_var(var, tags),
        }
    }

    fn compare<B: TagBackend>(
        &self,
        lhs: IrOperand,
        rhs: IrOperand,
        op: CmpOp,
        tags: &B,
    ) -> Result<bool, VmError> {
        let a = self.resolve_operand(lhs, tags)?;
        let b = self.resolve_operand(rhs, tags)?;
        compare_values(a, b, op)
    }
}

fn value_as_signed(value: Value) -> i128 {
    match value {
        Value::SInt(v) => v as i128,
        Value::Int(v) => v as i128,
        Value::DInt(v) => v as i128,
        Value::LInt(v) => v as i128,
        _ => 0,
    }
}

fn value_as_unsigned(value: Value) -> u128 {
    match value {
        Value::Byte(v) | Value::USInt(v) => v as u128,
        Value::Word(v) | Value::UInt(v) => v as u128,
        Value::DWord(v) | Value::UDInt(v) => v as u128,
        Value::LWord(v) | Value::ULInt(v) => v as u128,
        _ => 0,
    }
}

fn value_as_decimal(value: Value) -> i128 {
    match value {
        Value::Decimal(v) => v as i128,
        _ => 0,
    }
}

fn signed_math(op: MathOp, a: i128, b: i128) -> Result<i128, VmError> {
    match op {
        MathOp::Move => Ok(a),
        MathOp::Add => Ok(a + b),
        MathOp::Sub => Ok(a - b),
        MathOp::Mul => Ok(a * b),
        MathOp::Div => {
            if b == 0 {
                Err(VmError::DivideByZero)
            } else {
                Ok(a / b)
            }
        }
        MathOp::Mod => {
            if b == 0 {
                Err(VmError::DivideByZero)
            } else {
                Ok(a % b)
            }
        }
    }
}

fn unsigned_math(op: MathOp, a: u128, b: u128) -> Result<u128, VmError> {
    match op {
        MathOp::Move => Ok(a),
        MathOp::Add => Ok(a.wrapping_add(b)),
        MathOp::Sub => Ok(a.wrapping_sub(b)),
        MathOp::Mul => Ok(a.wrapping_mul(b)),
        MathOp::Div => {
            if b == 0 {
                Err(VmError::DivideByZero)
            } else {
                Ok(a / b)
            }
        }
        MathOp::Mod => {
            if b == 0 {
                Err(VmError::DivideByZero)
            } else {
                Ok(a % b)
            }
        }
    }
}

fn eval_math(op: MathOp, values: &[Value]) -> Result<Value, VmError> {
    let Some(&first) = values.first() else {
        return Err(VmError::TypeMismatch);
    };
    let data_type = first.data_type();
    if values.iter().any(|value| value.data_type() != data_type) {
        return Err(VmError::TypeMismatch);
    }
    if op == MathOp::Move {
        if values.len() != 1 {
            return Err(VmError::TypeMismatch);
        }
        return Ok(first);
    }
    if values.len() != 2 || !data_type.supports_arithmetic() {
        return Err(VmError::TypeMismatch);
    }
    let second = values[1];
    match data_type {
        DataType::SInt | DataType::Int | DataType::DInt | DataType::LInt => {
            let result = signed_math(op, value_as_signed(first), value_as_signed(second))?;
            Ok(Value::from_bits(data_type, result as u64))
        }
        DataType::Byte
        | DataType::Word
        | DataType::DWord
        | DataType::LWord
        | DataType::USInt
        | DataType::UInt
        | DataType::UDInt
        | DataType::ULInt => {
            let result = unsigned_math(op, value_as_unsigned(first), value_as_unsigned(second))?;
            Ok(Value::from_bits(data_type, result as u64))
        }
        DataType::Real => {
            let (Value::Real(a), Value::Real(b)) = (first, second) else {
                return Err(VmError::TypeMismatch);
            };
            if matches!(op, MathOp::Div | MathOp::Mod) && b == 0.0 {
                return Err(VmError::DivideByZero);
            }
            let result = match op {
                MathOp::Add => a + b,
                MathOp::Sub => a - b,
                MathOp::Mul => a * b,
                MathOp::Div => a / b,
                MathOp::Mod => a % b,
                MathOp::Move => unreachable!(),
            };
            Ok(Value::Real(result))
        }
        DataType::Double => {
            let (Value::Double(a), Value::Double(b)) = (first, second) else {
                return Err(VmError::TypeMismatch);
            };
            if matches!(op, MathOp::Div | MathOp::Mod) && b == 0.0 {
                return Err(VmError::DivideByZero);
            }
            let result = match op {
                MathOp::Add => a + b,
                MathOp::Sub => a - b,
                MathOp::Mul => a * b,
                MathOp::Div => a / b,
                MathOp::Mod => a % b,
                MathOp::Move => unreachable!(),
            };
            Ok(Value::Double(result))
        }
        DataType::Decimal => {
            let a = value_as_decimal(first);
            let b = value_as_decimal(second);
            let result = match op {
                MathOp::Add => a + b,
                MathOp::Sub => a - b,
                MathOp::Mul => (a * b) / DECIMAL_SCALE as i128,
                MathOp::Div => {
                    if b == 0 {
                        return Err(VmError::DivideByZero);
                    }
                    (a * DECIMAL_SCALE as i128) / b
                }
                MathOp::Mod => {
                    if b == 0 {
                        return Err(VmError::DivideByZero);
                    }
                    a % b
                }
                MathOp::Move => unreachable!(),
            };
            Ok(Value::from_bits(data_type, result as u64))
        }
        DataType::Bool | DataType::Time => Err(VmError::TypeMismatch),
    }
}

fn compare_values(a: Value, b: Value, op: CmpOp) -> Result<bool, VmError> {
    if a.data_type() != b.data_type() {
        return Err(VmError::TypeMismatch);
    }
    match op {
        CmpOp::Eq => return Ok(a == b),
        CmpOp::Ne => return Ok(a != b),
        _ => {}
    }
    macro_rules! ordered {
        ($a:expr, $b:expr) => {
            Ok(match op {
                CmpOp::Gt => $a > $b,
                CmpOp::Ge => $a >= $b,
                CmpOp::Lt => $a < $b,
                CmpOp::Le => $a <= $b,
                CmpOp::Eq | CmpOp::Ne => unreachable!(),
            })
        };
    }
    match (a, b) {
        (Value::Bool(_), _) => Err(VmError::TypeMismatch),
        (Value::Byte(a), Value::Byte(b)) => ordered!(a, b),
        (Value::Word(a), Value::Word(b)) => ordered!(a, b),
        (Value::DWord(a), Value::DWord(b)) => ordered!(a, b),
        (Value::LWord(a), Value::LWord(b)) => ordered!(a, b),
        (Value::SInt(a), Value::SInt(b)) => ordered!(a, b),
        (Value::Int(a), Value::Int(b)) => ordered!(a, b),
        (Value::DInt(a), Value::DInt(b)) => ordered!(a, b),
        (Value::LInt(a), Value::LInt(b)) => ordered!(a, b),
        (Value::USInt(a), Value::USInt(b)) => ordered!(a, b),
        (Value::UInt(a), Value::UInt(b)) => ordered!(a, b),
        (Value::UDInt(a), Value::UDInt(b)) => ordered!(a, b),
        (Value::ULInt(a), Value::ULInt(b)) => ordered!(a, b),
        (Value::Real(a), Value::Real(b)) => ordered!(a, b),
        (Value::Double(a), Value::Double(b)) => ordered!(a, b),
        (Value::Decimal(a), Value::Decimal(b)) => ordered!(a, b),
        (Value::Time(a), Value::Time(b)) => ordered!(a, b),
        _ => Err(VmError::TypeMismatch),
    }
}
