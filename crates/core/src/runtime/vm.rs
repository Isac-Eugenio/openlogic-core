//! Interpretador de scan cíclico sobre o IR.
//! Não possui valores: lê e escreve através de `TagBackend` (globais) e de um
//! frame temporário para parâmetros/locais das funções.

use alloc::vec::Vec;

use crate::ir::{CmpOp, CounterKind, Instr, IrOperand, IrProgram, MathOp, TimerKind, VarRef};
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
    CounterStateOutOfRange,
    TimerStateOutOfRange,
    InstanceStateOutOfRange,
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

#[derive(Debug, Clone, Copy, Default)]
struct CounterState {
    cv: i128,
    prev_cu: bool,
    prev_cd: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct TimerState {
    elapsed_ms: u32,
    prev_in: bool,
    active: bool,
}

/// Estado persistente de uma instância de código (main ou chamada de função).
/// Código e estado ficam separados: cada ponto de chamada tem sua própria
/// instância, com contadores, temporizadores e sub-instâncias independentes.
#[derive(Debug, Clone, Default)]
struct InstanceState {
    counters: Vec<CounterState>,
    timers: Vec<TimerState>,
    children: Vec<Option<usize>>,
}

#[derive(Debug, Clone)]
pub struct Vm {
    ir: IrProgram,
    scan: u32,
    running: bool,
    frames: Vec<Frame>,
    locals: Vec<Value>,
    initials: Vec<Value>,
    instances: Vec<InstanceState>,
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
        let mut instances = Vec::new();
        instances.push(InstanceState::default());
        Self {
            ir,
            scan: 0,
            running: false,
            frames: Vec::with_capacity(MAX_CALL_DEPTH),
            locals: Vec::with_capacity(capacity),
            initials: Vec::with_capacity(capacity),
            instances,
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
        self.scan_cycle_with_dt(tags, 0)
    }

    /// Um ciclo completo informando o intervalo `dt_ms` desde o scan anterior.
    pub fn scan_cycle_with_dt<B: TagBackend>(
        &mut self,
        tags: &B,
        dt_ms: u32,
    ) -> Result<(), VmError> {
        tags.begin_scan();
        let result = self.eval_rungs_with_dt(tags, dt_ms);
        tags.end_scan();
        result
    }

    /// Avalia todos os rungs da main em ordem, sem mexer no seqlock
    /// (usado por `ScanCycle`, que envolve o ciclo inteiro).
    pub fn eval_rungs<B: TagBackend>(&mut self, tags: &B) -> Result<(), VmError> {
        self.eval_rungs_with_dt(tags, 0)
    }

    /// Igual a `eval_rungs`, avançando temporizadores em `dt_ms`.
    pub fn eval_rungs_with_dt<B: TagBackend>(
        &mut self,
        tags: &B,
        dt_ms: u32,
    ) -> Result<(), VmError> {
        let mut machine = Machine {
            ir: &self.ir,
            frames: &mut self.frames,
            locals: &mut self.locals,
            initials: &mut self.initials,
            instances: &mut self.instances,
            active_instance: 0,
            dt_ms,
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
    instances: &'a mut Vec<InstanceState>,
    active_instance: usize,
    dt_ms: u32,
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
                Instr::Counter {
                    kind,
                    state,
                    cu,
                    cd,
                    r,
                    ld,
                    pv,
                    q,
                    qu,
                    qd,
                    cv,
                } => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        let cu_value = self.counter_bool_operand(*cu, tags)?;
                        let cd_value = self.counter_bool_operand(*cd, tags)?;
                        let r_value = self.counter_bool_operand(*r, tags)?;
                        let ld_value = self.counter_bool_operand(*ld, tags)?;
                        let pv_value = self.resolve_operand(*pv, tags)?;
                        let data_type = pv_value.data_type();
                        let Some((min, max)) = data_type.integer_range() else {
                            return Err(VmError::TypeMismatch);
                        };
                        let pv_int = value_as_counter_integer(pv_value)?;
                        let slot = self.counter_state(*state)?;
                        let mut counter_value = slot.cv;
                        let q_value;
                        let qu_value;
                        let qd_value;
                        match kind {
                            CounterKind::Ctu => {
                                let rising = cu_value && !slot.prev_cu;
                                slot.prev_cu = cu_value;
                                if r_value {
                                    counter_value = 0;
                                } else if rising {
                                    counter_value = (counter_value + 1).min(max);
                                }
                                counter_value = counter_value.clamp(min, max);
                                q_value = Some(counter_value >= pv_int);
                                qu_value = None;
                                qd_value = None;
                            }
                            CounterKind::Ctd => {
                                let rising = cd_value && !slot.prev_cd;
                                slot.prev_cd = cd_value;
                                if ld_value {
                                    counter_value = pv_int;
                                } else if rising {
                                    counter_value = (counter_value - 1).max(min);
                                }
                                counter_value = counter_value.clamp(min, max);
                                q_value = Some(counter_value <= 0);
                                qu_value = None;
                                qd_value = None;
                            }
                            CounterKind::Ctud => {
                                let cu_rising = cu_value && !slot.prev_cu;
                                let cd_rising = cd_value && !slot.prev_cd;
                                slot.prev_cu = cu_value;
                                slot.prev_cd = cd_value;
                                if r_value {
                                    counter_value = 0;
                                } else if ld_value {
                                    counter_value = pv_int;
                                } else {
                                    if cu_rising {
                                        counter_value = (counter_value + 1).min(max);
                                    }
                                    if cd_rising {
                                        counter_value = (counter_value - 1).max(min);
                                    }
                                }
                                counter_value = counter_value.clamp(min, max);
                                q_value = None;
                                qu_value = Some(counter_value >= pv_int);
                                qd_value = Some(counter_value <= 0);
                            }
                        }
                        slot.cv = counter_value;
                        if let (Some(var), Some(value)) = (q, q_value) {
                            self.set_var(*var, Value::Bool(value), tags)?;
                        }
                        if let (Some(var), Some(value)) = (qu, qu_value) {
                            self.set_var(*var, Value::Bool(value), tags)?;
                        }
                        if let (Some(var), Some(value)) = (qd, qd_value) {
                            self.set_var(*var, Value::Bool(value), tags)?;
                        }
                        let cv_value = Value::from_bits(data_type, counter_value as u64);
                        self.set_var(*cv, cv_value, tags)?;
                    }
                }
                Instr::Timer {
                    kind,
                    state,
                    input,
                    pt,
                    q,
                    et,
                } => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        let input_value = match self.resolve_operand(*input, tags)? {
                            Value::Bool(value) => value,
                            _ => return Err(VmError::TypeMismatch),
                        };
                        let pt_ms = match self.resolve_operand(*pt, tags)? {
                            Value::Time(value) => value,
                            _ => return Err(VmError::TypeMismatch),
                        };
                        let dt_ms = self.dt_ms;
                        let slot = self.timer_state(*state)?;
                        let was_in = slot.prev_in;
                        let output_q;
                        let elapsed_out;
                        match kind {
                            TimerKind::Ton => {
                                if input_value {
                                    if !was_in {
                                        slot.elapsed_ms = 0;
                                    } else {
                                        slot.elapsed_ms =
                                            slot.elapsed_ms.saturating_add(dt_ms).min(pt_ms);
                                    }
                                    output_q = slot.elapsed_ms >= pt_ms;
                                } else {
                                    slot.elapsed_ms = 0;
                                    output_q = false;
                                }
                                slot.active = output_q;
                                elapsed_out = slot.elapsed_ms;
                            }
                            TimerKind::Tof => {
                                if input_value {
                                    slot.elapsed_ms = 0;
                                    slot.active = false;
                                    output_q = true;
                                } else if was_in {
                                    slot.elapsed_ms = 0;
                                    slot.active = pt_ms > 0;
                                    output_q = slot.active;
                                } else if slot.active {
                                    slot.elapsed_ms =
                                        slot.elapsed_ms.saturating_add(dt_ms).min(pt_ms);
                                    if slot.elapsed_ms >= pt_ms {
                                        slot.active = false;
                                    }
                                    output_q = slot.active;
                                } else {
                                    output_q = false;
                                }
                                elapsed_out = slot.elapsed_ms;
                            }
                            TimerKind::Tp => {
                                let was_active = slot.active;
                                let rising = input_value && !was_in;
                                if !slot.active && rising {
                                    slot.elapsed_ms = 0;
                                    slot.active = true;
                                } else if slot.active && was_active {
                                    slot.elapsed_ms =
                                        slot.elapsed_ms.saturating_add(dt_ms).min(pt_ms);
                                }
                                if slot.active && slot.elapsed_ms >= pt_ms {
                                    slot.active = false;
                                    if pt_ms > 0 {
                                        slot.elapsed_ms = pt_ms;
                                    }
                                }
                                output_q = slot.active;
                                elapsed_out = slot.elapsed_ms;
                            }
                        }
                        slot.prev_in = input_value;
                        self.set_var(*q, Value::Bool(output_q), tags)?;
                        self.set_var(*et, Value::Time(elapsed_out), tags)?;
                    }
                }
                Instr::Call {
                    function,
                    args,
                    dest,
                    instance_slot,
                } => {
                    let enabled = stack.pop().ok_or(VmError::StackUnderflow)?;
                    if enabled {
                        let mut values: heapless::Vec<Value, MAX_FUNCTION_ARGS> = heapless::Vec::new();
                        for arg in args {
                            let value = self.resolve_operand(*arg, tags)?;
                            values.push(value).map_err(|_| VmError::StackOverflow)?;
                        }
                        let instance = self.ensure_child_instance(*instance_slot)?;
                        let returned = self.call_function(*function, &values, tags, instance)?;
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

    fn counter_state(&mut self, state: u16) -> Result<&mut CounterState, VmError> {
        let index = state as usize;
        let active = self.active_instance;
        let instance = self
            .instances
            .get_mut(active)
            .ok_or(VmError::InstanceStateOutOfRange)?;
        if instance.counters.len() <= index {
            instance
                .counters
                .resize(index + 1, CounterState::default());
        }
        instance
            .counters
            .get_mut(index)
            .ok_or(VmError::CounterStateOutOfRange)
    }

    fn timer_state(&mut self, state: u16) -> Result<&mut TimerState, VmError> {
        let index = state as usize;
        let active = self.active_instance;
        let instance = self
            .instances
            .get_mut(active)
            .ok_or(VmError::InstanceStateOutOfRange)?;
        if instance.timers.len() <= index {
            instance.timers.resize(index + 1, TimerState::default());
        }
        instance
            .timers
            .get_mut(index)
            .ok_or(VmError::TimerStateOutOfRange)
    }

    fn ensure_child_instance(&mut self, slot: u16) -> Result<usize, VmError> {
        let parent = self.active_instance;
        let slot = slot as usize;
        let parent_instance = self
            .instances
            .get_mut(parent)
            .ok_or(VmError::InstanceStateOutOfRange)?;
        if parent_instance.children.len() <= slot {
            parent_instance.children.resize(slot + 1, None);
        }
        if let Some(index) = parent_instance.children[slot] {
            return Ok(index);
        }
        let index = self.instances.len();
        self.instances.push(InstanceState::default());
        let parent_instance = self
            .instances
            .get_mut(parent)
            .ok_or(VmError::InstanceStateOutOfRange)?;
        parent_instance.children[slot] = Some(index);
        Ok(index)
    }

    fn call_function<B: TagBackend>(
        &mut self,
        function_id: FunctionId,
        args: &[Value],
        tags: &B,
        instance: usize,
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
        let previous_instance = self.active_instance;
        self.active_instance = instance;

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
                    self.active_instance = previous_instance;
                    return Err(err);
                }
            }
        }
        self.cleanup_frame(base);
        self.active_instance = previous_instance;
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

    fn counter_bool_operand<B: TagBackend>(
        &self,
        operand: Option<IrOperand>,
        tags: &B,
    ) -> Result<bool, VmError> {
        match operand {
            None => Ok(false),
            Some(operand) => match self.resolve_operand(operand, tags)? {
                Value::Bool(value) => Ok(value),
                _ => Err(VmError::TypeMismatch),
            },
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

fn value_as_counter_integer(value: Value) -> Result<i128, VmError> {
    match value {
        Value::Byte(v) | Value::USInt(v) => Ok(v as i128),
        Value::Word(v) | Value::UInt(v) => Ok(v as i128),
        Value::DWord(v) | Value::UDInt(v) => Ok(v as i128),
        Value::LWord(v) | Value::ULInt(v) => Ok(v as i128),
        Value::SInt(v) => Ok(v as i128),
        Value::Int(v) => Ok(v as i128),
        Value::DInt(v) => Ok(v as i128),
        Value::LInt(v) => Ok(v as i128),
        _ => Err(VmError::TypeMismatch),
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
        DataType::Bool | DataType::Time | DataType::DateTime => Err(VmError::TypeMismatch),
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
        (Value::DateTime(a), Value::DateTime(b)) => ordered!(a, b),
        _ => Err(VmError::TypeMismatch),
    }
}
