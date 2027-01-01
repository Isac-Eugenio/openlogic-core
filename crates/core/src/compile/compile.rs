use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::ir::{CmpOp, FunctionCode, Instr, IrOperand, IrProgram, RungCode, VarRef};
use crate::model::{
    Binding, DataType, Element, Function, FunctionId, LadderElementKind, Operand, Program, Rung,
    TagId, TagWire, TargetError, Value, MAX_FUNCTION_ARGS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileError {
    InvalidTarget(TargetError),
    EmptyRung,
    MissingOperand,
    UnknownTag(TagId),
    TypeMismatch { tag: TagId, expected: DataType },
    CompareTypeMismatch { lhs: DataType, rhs: DataType },
    InvalidGpio(TagId),
    ProgramTooLarge,
    ExpectedBool { got: DataType },
    DuplicateFunction(FunctionId),
    DuplicateSymbol(TagId),
    TooManyParameters(FunctionId),
    TooManyLocals,
    MissingFunction,
    UnknownFunction(FunctionId),
    ArgumentCountMismatch { expected: usize, got: usize },
    ArgumentTypeMismatch { index: usize, expected: DataType, got: DataType },
    UnexpectedReturnValue,
    MissingReturnValue,
    ReturnTypeMismatch { expected: DataType, got: DataType },
    CallDestinationTypeMismatch { expected: DataType, got: DataType },
    CallDestinationMustBeVariable,
    ReturnOutsideFunction,
    CallCycle,
}

/// Compila o modelo editável para o IR. Rungs em série viram AND no power flow;
/// ramos paralelos (OR) entram nas próximas iterações.
pub fn compile(program: &Program) -> Result<IrProgram, CompileError> {
    let target = program
        .target
        .normalized()
        .map_err(CompileError::InvalidTarget)?;

    let mut tags = Vec::with_capacity(program.tags.len());
    for tag in &program.tags {
        let name = heapless_name(&tag.name)?;
        if let Some(Binding::Gpio(cfg)) = tag.binding {
            if !cfg.is_valid() {
                return Err(CompileError::InvalidGpio(tag.id));
            }
        }
        tags.push(TagWire {
            id: tag.id,
            name,
            data_type: tag.data_type,
            value: tag.value,
            binding: tag.binding,
        });
    }

    let mut function_map: BTreeMap<FunctionId, usize> = BTreeMap::new();
    for (index, function) in program.functions.iter().enumerate() {
        if function_map.insert(function.id, index).is_some() {
            return Err(CompileError::DuplicateFunction(function.id));
        }
    }

    let mut compiler = Compiler {
        program,
        function_map,
        edges: BTreeMap::new(),
    };
    for function in &program.functions {
        compiler.edges.insert(function.id, Vec::new());
    }

    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        let scope = Scope::new(program, Some(function))?;
        let name = heapless_name(&function.name)?;
        let param_types = function.params.iter().map(|param| param.data_type).collect();
        let locals = function.locals.iter().map(|local| local.value).collect();
        let rungs = compiler.compile_rungs(
            &function.rungs,
            &scope,
            Some(function.id),
            function.return_type,
        )?;
        functions.push(FunctionCode {
            id: function.id,
            name,
            return_type: function.return_type,
            param_types,
            locals,
            rungs,
        });
    }

    let main_scope = Scope::new(program, None)?;
    let rungs = compiler.compile_rungs(&program.rungs, &main_scope, None, None)?;

    detect_cycles(&compiler.edges)?;

    let ir = IrProgram {
        target,
        tags,
        functions,
        rungs,
    };

    // Limite alinhado ao buffer de fio do protocolo.
    if postcard::to_allocvec(&ir)
        .map_or(true, |bytes| bytes.len() > openlogic_protocol::MAX_IR_BYTES)
    {
        return Err(CompileError::ProgramTooLarge);
    }

    Ok(ir)
}

struct Scope {
    /// Id do modelo (tag/parâmetro/local) -> slot no frame da função.
    vars: BTreeMap<TagId, u16>,
    slot_types: Vec<DataType>,
}

impl Scope {
    fn new(program: &Program, function: Option<&Function>) -> Result<Self, CompileError> {
        let mut vars = BTreeMap::new();
        let mut slot_types = Vec::new();

        if let Some(function) = function {
            if function.params.len() > MAX_FUNCTION_ARGS {
                return Err(CompileError::TooManyParameters(function.id));
            }
            for (index, param) in function.params.iter().enumerate() {
                if program.tag(param.id).is_some() || vars.insert(param.id, index as u16).is_some()
                {
                    return Err(CompileError::DuplicateSymbol(param.id));
                }
                slot_types.push(param.data_type);
            }
            for (index, local) in function.locals.iter().enumerate() {
                let slot = function.params.len() + index;
                if slot > u16::MAX as usize {
                    return Err(CompileError::TooManyLocals);
                }
                if program.tag(local.id).is_some() || vars.insert(local.id, slot as u16).is_some() {
                    return Err(CompileError::DuplicateSymbol(local.id));
                }
                slot_types.push(local.data_type());
            }
        }

        Ok(Self { vars, slot_types })
    }

    fn resolve_operand(
        &self,
        operand: Operand,
        program: &Program,
    ) -> Result<(IrOperand, DataType), CompileError> {
        match operand {
            Operand::Tag(id) => {
                if let Some(&slot) = self.vars.get(&id) {
                    let data_type = self.slot_types[slot as usize];
                    Ok((IrOperand::Var(VarRef::Local(slot)), data_type))
                } else {
                    let tag = program.tag(id).ok_or(CompileError::UnknownTag(id))?;
                    Ok((IrOperand::Var(VarRef::Global(id)), tag.data_type))
                }
            }
            Operand::Literal(value) => Ok((IrOperand::Literal(value), value.data_type())),
        }
    }

    fn bool_var(&self, element: &Element, program: &Program) -> Result<VarRef, CompileError> {
        let Some(Operand::Tag(tag_id)) = element.operand else {
            return Err(CompileError::MissingOperand);
        };
        let (operand, data_type) = self.resolve_operand(Operand::Tag(tag_id), program)?;
        if data_type != DataType::Bool {
            return Err(CompileError::TypeMismatch {
                tag: tag_id,
                expected: DataType::Bool,
            });
        }
        let IrOperand::Var(var) = operand else {
            return Err(CompileError::MissingOperand);
        };
        Ok(var)
    }

    fn bool_operand(
        &self,
        operand: Operand,
        program: &Program,
    ) -> Result<IrOperand, CompileError> {
        let (ir, data_type) = self.resolve_operand(operand, program)?;
        if data_type != DataType::Bool {
            return match operand {
                Operand::Tag(tag) => Err(CompileError::TypeMismatch {
                    tag,
                    expected: DataType::Bool,
                }),
                Operand::Literal(_) => Err(CompileError::ExpectedBool { got: data_type }),
            };
        }
        Ok(ir)
    }

    fn compare(
        &self,
        element: &Element,
        program: &Program,
        op: CmpOp,
    ) -> Result<Instr, CompileError> {
        let lhs = element.operand.ok_or(CompileError::MissingOperand)?;
        let rhs = element.rhs.ok_or(CompileError::MissingOperand)?;
        let (lhs_ir, lhs_type) = self.resolve_operand(lhs, program)?;
        let (rhs_ir, rhs_type) = self.resolve_operand(rhs, program)?;
        if lhs_type != rhs_type {
            return Err(CompileError::CompareTypeMismatch {
                lhs: lhs_type,
                rhs: rhs_type,
            });
        }
        Ok(Instr::LoadCompare {
            lhs: lhs_ir,
            rhs: rhs_ir,
            op,
        })
    }
}

struct Compiler<'a> {
    program: &'a Program,
    function_map: BTreeMap<FunctionId, usize>,
    edges: BTreeMap<FunctionId, Vec<FunctionId>>,
}

impl<'a> Compiler<'a> {
    fn compile_rungs(
        &mut self,
        rungs: &[Rung],
        scope: &Scope,
        current_function: Option<FunctionId>,
        return_type: Option<DataType>,
    ) -> Result<Vec<RungCode>, CompileError> {
        let mut out = Vec::with_capacity(rungs.len());
        for rung in rungs {
            if rung.elements.is_empty() {
                return Err(CompileError::EmptyRung);
            }
            let mut code = Vec::with_capacity(rung.elements.len() * 2);
            let mut has_power = false;

            for (index, element) in rung.elements.iter().enumerate() {
                if is_condition(element.kind) {
                    self.compile_condition(&mut code, element, scope)?;
                    if has_power {
                        code.push(Instr::And);
                    }
                    has_power = true;
                } else {
                    let later_action = rung.elements[index + 1..]
                        .iter()
                        .any(|next| is_action(next.kind));
                    if has_power && later_action {
                        code.push(Instr::Dup);
                    }
                    let action = self.compile_action(
                        element,
                        scope,
                        current_function,
                        return_type,
                    )?;
                    code.push(action);
                    if has_power && !later_action {
                        has_power = false;
                    }
                }
            }

            out.push(RungCode { id: rung.id, code });
        }
        Ok(out)
    }

    fn compile_condition(
        &mut self,
        code: &mut Vec<Instr>,
        element: &Element,
        scope: &Scope,
    ) -> Result<(), CompileError> {
        match element.kind {
            LadderElementKind::NormalOpen => {
                code.push(Instr::LoadBool(scope.bool_var(element, self.program)?));
            }
            LadderElementKind::NormalClosed => {
                code.push(Instr::LoadNot(scope.bool_var(element, self.program)?));
            }
            LadderElementKind::Equal => {
                code.push(scope.compare(element, self.program, CmpOp::Eq)?);
            }
            LadderElementKind::NotEqual => {
                code.push(scope.compare(element, self.program, CmpOp::Ne)?);
            }
            LadderElementKind::Greater => {
                code.push(scope.compare(element, self.program, CmpOp::Gt)?);
            }
            LadderElementKind::GreaterEqual => {
                code.push(scope.compare(element, self.program, CmpOp::Ge)?);
            }
            LadderElementKind::Less => {
                code.push(scope.compare(element, self.program, CmpOp::Lt)?);
            }
            LadderElementKind::LessEqual => {
                code.push(scope.compare(element, self.program, CmpOp::Le)?);
            }
            LadderElementKind::And
            | LadderElementKind::Or
            | LadderElementKind::Xor
            | LadderElementKind::Nand
            | LadderElementKind::Nor
            | LadderElementKind::Xnor => {
                self.compile_boolean_gate(code, element, scope)?;
            }
            LadderElementKind::Not => {
                let operand = element.operand.ok_or(CompileError::MissingOperand)?;
                let operand = scope.bool_operand(operand, self.program)?;
                push_bool_operand(code, operand);
                code.push(Instr::Not);
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn compile_boolean_gate(
        &mut self,
        code: &mut Vec<Instr>,
        element: &Element,
        scope: &Scope,
    ) -> Result<(), CompileError> {
        // Formato novo: `args` com n entradas. Formato legado: `operand` + `rhs`.
        let inputs: Vec<Operand> = if !element.args.is_empty() {
            element.args.iter().copied().collect()
        } else {
            let mut legacy = Vec::new();
            if let Some(operand) = element.operand {
                legacy.push(operand);
            }
            if let Some(rhs) = element.rhs {
                legacy.push(rhs);
            }
            legacy
        };
        if inputs.len() < 2 {
            return Err(CompileError::MissingOperand);
        }

        let mut resolved = Vec::with_capacity(inputs.len());
        for input in inputs {
            resolved.push(scope.bool_operand(input, self.program)?);
        }

        push_bool_operand(code, resolved[0]);
        for operand in resolved.iter().skip(1) {
            push_bool_operand(code, *operand);
            code.push(binary_boolean_instr(element.kind));
        }
        if matches!(
            element.kind,
            LadderElementKind::Nand | LadderElementKind::Nor | LadderElementKind::Xnor
        ) {
            code.push(Instr::Not);
        }
        Ok(())
    }

    fn compile_action(
        &mut self,
        element: &Element,
        scope: &Scope,
        current_function: Option<FunctionId>,
        return_type: Option<DataType>,
    ) -> Result<Instr, CompileError> {
        match element.kind {
            LadderElementKind::Coil => {
                Ok(Instr::StoreBool(scope.bool_var(element, self.program)?))
            }
            LadderElementKind::SetBool => {
                Ok(Instr::SetBool(scope.bool_var(element, self.program)?))
            }
            LadderElementKind::ResetBool => {
                Ok(Instr::ResetBool(scope.bool_var(element, self.program)?))
            }
            LadderElementKind::Function => {
                self.compile_call(element, scope, current_function)
            }
            LadderElementKind::Return => {
                self.compile_return(element, scope, current_function, return_type)
            }
            _ => Err(CompileError::MissingOperand),
        }
    }

    fn compile_call(
        &mut self,
        element: &Element,
        scope: &Scope,
        current_function: Option<FunctionId>,
    ) -> Result<Instr, CompileError> {
        let function_id = element.function.ok_or(CompileError::MissingFunction)?;
        let program = self.program;
        let target_index = *self
            .function_map
            .get(&function_id)
            .ok_or(CompileError::UnknownFunction(function_id))?;
        let target = &program.functions[target_index];

        if element.args.len() != target.params.len() {
            return Err(CompileError::ArgumentCountMismatch {
                expected: target.params.len(),
                got: element.args.len(),
            });
        }
        let mut args: heapless::Vec<IrOperand, MAX_FUNCTION_ARGS> = heapless::Vec::new();
        for (index, arg) in element.args.iter().enumerate() {
            let (arg_ir, arg_type) = scope.resolve_operand(*arg, program)?;
            let expected = target.params[index].data_type;
            if arg_type != expected {
                return Err(CompileError::ArgumentTypeMismatch {
                    index,
                    expected,
                    got: arg_type,
                });
            }
            let _ = args.push(arg_ir);
        }

        let dest = match (target.return_type, element.operand) {
            (Some(expected), Some(operand)) => {
                let (dest_ir, dest_type) = scope.resolve_operand(operand, program)?;
                let IrOperand::Var(var) = dest_ir else {
                    return Err(CompileError::CallDestinationMustBeVariable);
                };
                if dest_type != expected {
                    return Err(CompileError::CallDestinationTypeMismatch {
                        expected,
                        got: dest_type,
                    });
                }
                Some(var)
            }
            (Some(_), None) => None,
            (None, Some(_)) => return Err(CompileError::UnexpectedReturnValue),
            (None, None) => None,
        };

        if let Some(current) = current_function {
            if let Some(edges) = self.edges.get_mut(&current) {
                edges.push(function_id);
            }
        }

        Ok(Instr::Call {
            function: function_id,
            args,
            dest,
        })
    }

    fn compile_return(
        &mut self,
        element: &Element,
        scope: &Scope,
        current_function: Option<FunctionId>,
        return_type: Option<DataType>,
    ) -> Result<Instr, CompileError> {
        if current_function.is_none() {
            return Err(CompileError::ReturnOutsideFunction);
        }
        match (return_type, element.operand) {
            (Some(expected), Some(operand)) => {
                let (value_ir, value_type) = scope.resolve_operand(operand, self.program)?;
                if value_type != expected {
                    return Err(CompileError::ReturnTypeMismatch {
                        expected,
                        got: value_type,
                    });
                }
                Ok(Instr::Return(Some(value_ir)))
            }
            (Some(_), None) => Err(CompileError::MissingReturnValue),
            (None, Some(_)) => Err(CompileError::UnexpectedReturnValue),
            (None, None) => Ok(Instr::Return(None)),
        }
    }
}

fn is_condition(kind: LadderElementKind) -> bool {
    matches!(
        kind,
        LadderElementKind::NormalOpen
            | LadderElementKind::NormalClosed
            | LadderElementKind::Equal
            | LadderElementKind::NotEqual
            | LadderElementKind::Greater
            | LadderElementKind::GreaterEqual
            | LadderElementKind::Less
            | LadderElementKind::LessEqual
            | LadderElementKind::And
            | LadderElementKind::Or
            | LadderElementKind::Xor
            | LadderElementKind::Not
            | LadderElementKind::Nand
            | LadderElementKind::Nor
            | LadderElementKind::Xnor
    )
}

fn binary_boolean_instr(kind: LadderElementKind) -> Instr {
    match kind {
        LadderElementKind::And | LadderElementKind::Nand => Instr::And,
        LadderElementKind::Or | LadderElementKind::Nor => Instr::Or,
        LadderElementKind::Xor | LadderElementKind::Xnor => Instr::Xor,
        _ => unreachable!("operador booleano esperado"),
    }
}

fn push_bool_operand(code: &mut Vec<Instr>, operand: IrOperand) {
    match operand {
        IrOperand::Var(var) => code.push(Instr::LoadBool(var)),
        IrOperand::Literal(Value::Bool(value)) => code.push(Instr::LoadConst(value)),
        IrOperand::Literal(_) => unreachable!("bool_operand garante tipo Bool"),
    }
}

fn is_action(kind: LadderElementKind) -> bool {
    matches!(
        kind,
        LadderElementKind::Coil
            | LadderElementKind::SetBool
            | LadderElementKind::ResetBool
            | LadderElementKind::Function
            | LadderElementKind::Return
    )
}

fn detect_cycles(edges: &BTreeMap<FunctionId, Vec<FunctionId>>) -> Result<(), CompileError> {
    let mut state: BTreeMap<FunctionId, u8> = BTreeMap::new();
    for &id in edges.keys() {
        if state.get(&id).copied().unwrap_or(0) == 0 && visits_cycle(id, edges, &mut state) {
            return Err(CompileError::CallCycle);
        }
    }
    Ok(())
}

fn visits_cycle(
    id: FunctionId,
    edges: &BTreeMap<FunctionId, Vec<FunctionId>>,
    state: &mut BTreeMap<FunctionId, u8>,
) -> bool {
    state.insert(id, 1);
    if let Some(nexts) = edges.get(&id) {
        for &next in nexts {
            match state.get(&next).copied().unwrap_or(0) {
                1 => return true,
                0 => {
                    if visits_cycle(next, edges, state) {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    state.insert(id, 2);
    false
}

fn heapless_name(name: &str) -> Result<heapless::String<32>, CompileError> {
    heapless::String::try_from(name).map_err(|_| CompileError::ProgramTooLarge)
}
