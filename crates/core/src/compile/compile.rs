use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::ir::{
    CmpOp, CounterKind, FunctionCode, Instr, IrOperand, IrProgram, MathOp, RungCode, TimerKind,
    VarRef,
};
use crate::model::{
    Binding, DataType, Element, Function, FunctionId, LadderElementKind, Operand, Program, Rung,
    TagId, TagWire, TargetError, Value, MAX_ELEMENT_ARGS, MAX_FUNCTION_ARGS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileError {
    InvalidTarget(TargetError),
    EmptyRung,
    MissingOperand,
    UnknownTag(TagId),
    TypeMismatch { tag: TagId, expected: DataType },
    CompareTypeMismatch { lhs: DataType, rhs: DataType },
    OrderedCompareNotAllowed { data_type: DataType },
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
    MathArgumentCount { expected: usize, got: usize },
    MathTypeMismatch { index: usize, expected: DataType, got: DataType },
    MathDestinationMustBeVariable,
    MathUnsupportedType { data_type: DataType },
    CounterArgumentCount { expected: usize, got: usize },
    CounterTypeMismatch { pin: usize, expected: DataType, got: DataType },
    CounterOutputMustBeVariable { pin: usize },
    CounterUnsupportedValueType { pin: usize, data_type: DataType },
    TooManyCounters,
    TimerArgumentCount { expected: usize, got: usize },
    TimerTypeMismatch { pin: usize, expected: DataType, got: DataType },
    TimerOutputMustBeVariable { pin: usize },
    TooManyTimers,
    TooManyInstances,
    ReturnOutsideFunction,
    CallCycle,
    DuplicateCell { row: u16, col: u16 },
    SkippedLane { row: u16 },
    UnclosedBranch { row: u16 },
    MergeWithoutBranch { row: u16, col: u16 },
    BranchElementAfterMerge { row: u16, col: u16 },
    ExpressionTooDeep,
}

/// Compila o modelo editável para o IR. Em cada rung, condições em série viram
/// `AND` no power flow e ramos em paralelo (pistas `row > 0` fechadas por um
/// `OR` estrutural, sem operandos) viram `OR`.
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
        next_counter_state: 0,
        next_timer_state: 0,
        next_call_slot: 0,
    };
    for function in &program.functions {
        compiler.edges.insert(function.id, Vec::new());
    }

    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        compiler.reset_instance_slots();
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

    compiler.reset_instance_slots();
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
        if matches!(op, CmpOp::Gt | CmpOp::Ge | CmpOp::Lt | CmpOp::Le)
            && !lhs_type.is_ordered()
        {
            return Err(CompileError::OrderedCompareNotAllowed {
                data_type: lhs_type,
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
    next_counter_state: u16,
    next_timer_state: u16,
    next_call_slot: u16,
}

impl<'a> Compiler<'a> {
    fn reset_instance_slots(&mut self) {
        self.next_counter_state = 0;
        self.next_timer_state = 0;
        self.next_call_slot = 0;
    }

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
            let code = if uses_parallel_layout(rung) {
                self.compile_parallel_rung(rung, scope, current_function, return_type)?
            } else {
                self.compile_linear_rung(rung, scope, current_function, return_type)?
            };
            out.push(RungCode { id: rung.id, code });
        }
        Ok(out)
    }

    /// Caminho legado: rung sem pistas e sem OR estrutural. Preserva a ordem
    /// do `Vec` e o comportamento anterior (inclusive rungs sem layout).
    fn compile_linear_rung(
        &mut self,
        rung: &Rung,
        scope: &Scope,
        current_function: Option<FunctionId>,
        return_type: Option<DataType>,
    ) -> Result<Vec<Instr>, CompileError> {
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
        Ok(code)
    }

    /// Caminho com layout de pistas (`row`): condições em série viram AND,
    /// ramos paralelos fechados por um OR estrutural viram OR. Ações só podem
    /// ficar na pista principal e depois de todas as condições/merges.
    fn compile_parallel_rung(
        &mut self,
        rung: &Rung,
        scope: &Scope,
        current_function: Option<FunctionId>,
        return_type: Option<DataType>,
    ) -> Result<Vec<Instr>, CompileError> {
        let mut cells: Vec<&Element> = rung.elements.iter().collect();
        cells.sort_by_key(|element| (element.col, element.row));
        for pair in cells.windows(2) {
            if pair[0].col == pair[1].col && pair[0].row == pair[1].row {
                return Err(CompileError::DuplicateCell {
                    row: pair[0].row,
                    col: pair[0].col,
                });
            }
        }

        let mut lanes: BTreeMap<u16, Lane> = BTreeMap::new();
        lanes.insert(
            0,
            Lane {
                power: PowerExpr::Const(true),
                open: true,
                has_condition: false,
            },
        );
        let mut actions: Vec<Action> = Vec::new();

        let mut start = 0;
        while start < cells.len() {
            let col = cells[start].col;
            let mut end = start + 1;
            while end < cells.len() && cells[end].col == col {
                end += 1;
            }
            let group = &cells[start..end];

            // 1) Junções: OR estrutural na pista pai consome o ramo de baixo.
            let mut merges: Vec<&Element> = group
                .iter()
                .copied()
                .filter(|element| is_structural_or(element))
                .collect();
            merges.sort_by_key(|element| core::cmp::Reverse(element.row));
            for merge in merges {
                let branch_row = merge.row.checked_add(1).ok_or(CompileError::SkippedLane {
                    row: merge.row,
                })?;
                if group.iter().any(|element| element.row == branch_row) {
                    return Err(CompileError::BranchElementAfterMerge {
                        row: branch_row,
                        col,
                    });
                }
                let parent_open = lanes
                    .get(&merge.row)
                    .map(|lane| lane.open)
                    .unwrap_or(false);
                if !parent_open {
                    return Err(CompileError::MergeWithoutBranch {
                        row: merge.row,
                        col,
                    });
                }
                let Some(branch) = lanes.get(&branch_row).filter(|lane| lane.open) else {
                    return Err(CompileError::MergeWithoutBranch {
                        row: merge.row,
                        col,
                    });
                };
                if !branch.has_condition {
                    return Err(CompileError::UnclosedBranch { row: branch_row });
                }
                if let Some((&deeper_row, _)) = lanes
                    .range((branch_row + 1)..)
                    .find(|(_, lane)| lane.open)
                {
                    return Err(CompileError::UnclosedBranch { row: deeper_row });
                }
                let parent_power = lanes
                    .get(&merge.row)
                    .map(|lane| lane.power.clone())
                    .expect("pista pai existe");
                let branch_power = branch.power.clone();
                lanes
                    .get_mut(&merge.row)
                    .expect("pista pai existe")
                    .power = or_power(parent_power, branch_power);
                let branch = lanes.get_mut(&branch_row).expect("ramo existe");
                branch.open = false;
                branch.has_condition = false;
                branch.power = PowerExpr::Const(true);
            }

            // 2) Aberturas de ramo: split no fio à esquerda da coluna, antes
            //    de avaliar qualquer condição desta coluna.
            let mut open_rows: Vec<u16> = group
                .iter()
                .filter(|element| element.row > 0 && !is_structural_or(element))
                .map(|element| element.row)
                .collect();
            open_rows.sort_unstable();
            open_rows.dedup();
            for row in open_rows {
                let already_open = lanes.get(&row).map(|lane| lane.open).unwrap_or(false);
                if already_open {
                    continue;
                }
                let parent_row = row - 1;
                let Some(parent) = lanes.get(&parent_row).filter(|lane| lane.open) else {
                    return Err(CompileError::SkippedLane { row });
                };
                let power = parent.power.clone();
                lanes.insert(
                    row,
                    Lane {
                        power,
                        open: true,
                        has_condition: false,
                    },
                );
            }

            // 3) Avalia elementos da coluna (pista 0 primeiro, depois ramos).
            for element in group.iter().copied() {
                if is_structural_or(element) {
                    continue;
                }
                if is_condition(element.kind) {
                    let lane = lanes
                        .get_mut(&element.row)
                        .filter(|lane| lane.open)
                        .ok_or(CompileError::SkippedLane { row: element.row })?;
                    let condition = PowerExpr::Condition(element.clone());
                    lane.power = and_power(lane.power.clone(), condition);
                    lane.has_condition = true;
                } else if is_action(element.kind) {
                    let power = lanes
                        .get(&element.row)
                        .filter(|lane| lane.open)
                        .map(|lane| lane.power.clone())
                        .ok_or(CompileError::SkippedLane { row: element.row })?;
                    actions.push(Action {
                        element: element.clone(),
                        power,
                    });
                } else {
                    return Err(CompileError::MissingOperand);
                }
            }

            start = end;
        }

        if let Some((&row, _)) = lanes.iter().find(|(row, lane)| **row > 0 && lane.open) {
            return Err(CompileError::UnclosedBranch { row });
        }

        let final_power = lanes
            .get(&0)
            .map(|lane| lane.power.clone())
            .expect("pista principal existe");

        let mut code = Vec::with_capacity(rung.elements.len() * 2 + actions.len());
        let mut index = 0;
        while index < actions.len() {
            let power = actions[index].power.clone();
            let mut end = index + 1;
            while end < actions.len() && actions[end].power == power {
                end += 1;
            }
            check_power_depth(&power, usize::from(end - index > 1))?;
            self.emit_power(&mut code, &power, scope)?;
            for action_index in index..end {
                if action_index + 1 < end {
                    code.push(Instr::Dup);
                }
                let action = self.compile_action(
                    &actions[action_index].element,
                    scope,
                    current_function,
                    return_type,
                )?;
                code.push(action);
            }
            index = end;
        }

        // Condições/merges finais depois da última ação (ou rung sem ações)
        // ainda precisam ser avaliados/validados, como no caminho linear.
        let trailing_power = actions
            .last()
            .map(|action| action.power != final_power)
            .unwrap_or(true);
        if trailing_power {
            check_power_depth(&final_power, 0)?;
            self.emit_power(&mut code, &final_power, scope)?;
        }
        Ok(code)
    }

    fn emit_power(
        &mut self,
        code: &mut Vec<Instr>,
        expr: &PowerExpr,
        scope: &Scope,
    ) -> Result<(), CompileError> {
        match expr {
            PowerExpr::Const(value) => code.push(Instr::LoadConst(*value)),
            PowerExpr::Condition(element) => self.compile_condition(code, element, scope)?,
            PowerExpr::And(left, right) => {
                self.emit_power(code, left, scope)?;
                self.emit_power(code, right, scope)?;
                code.push(Instr::And);
            }
            PowerExpr::Or(left, right) => {
                self.emit_power(code, left, scope)?;
                self.emit_power(code, right, scope)?;
                code.push(Instr::Or);
            }
        }
        Ok(())
    }

    fn compile_condition(
        &mut self,
        code: &mut Vec<Instr>,
        element: &Element,
        scope: &Scope,
    ) -> Result<(), CompileError> {
        match element.kind {
            LadderElementKind::NormalOpen => match element.operand {
                Some(Operand::Tag(_)) => {
                    code.push(Instr::LoadBool(scope.bool_var(element, self.program)?));
                }
                Some(Operand::Literal(Value::Bool(value))) => code.push(Instr::LoadConst(value)),
                Some(Operand::Literal(other)) => {
                    return Err(CompileError::ExpectedBool {
                        got: other.data_type(),
                    });
                }
                None => return Err(CompileError::MissingOperand),
            },
            LadderElementKind::NormalClosed => match element.operand {
                Some(Operand::Tag(_)) => {
                    code.push(Instr::LoadNot(scope.bool_var(element, self.program)?));
                }
                Some(Operand::Literal(Value::Bool(value))) => {
                    code.push(Instr::LoadConst(!value));
                }
                Some(Operand::Literal(other)) => {
                    return Err(CompileError::ExpectedBool {
                        got: other.data_type(),
                    });
                }
                None => return Err(CompileError::MissingOperand),
            },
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
            LadderElementKind::Move
            | LadderElementKind::Add
            | LadderElementKind::Sub
            | LadderElementKind::Mul
            | LadderElementKind::Div
            | LadderElementKind::Mod => {
                self.compile_math(element, scope, math_op(element.kind))
            }
            LadderElementKind::Ctu => {
                self.compile_counter(element, scope, CounterKind::Ctu)
            }
            LadderElementKind::Ctd => {
                self.compile_counter(element, scope, CounterKind::Ctd)
            }
            LadderElementKind::Ctud => {
                self.compile_counter(element, scope, CounterKind::Ctud)
            }
            LadderElementKind::Ton => {
                self.compile_timer(element, scope, TimerKind::Ton)
            }
            LadderElementKind::Tof => {
                self.compile_timer(element, scope, TimerKind::Tof)
            }
            LadderElementKind::Tp => {
                self.compile_timer(element, scope, TimerKind::Tp)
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

    fn compile_math(
        &mut self,
        element: &Element,
        scope: &Scope,
        op: Option<MathOp>,
    ) -> Result<Instr, CompileError> {
        let op = op.ok_or(CompileError::MissingOperand)?;
        let dest_operand = element.operand.ok_or(CompileError::MissingOperand)?;
        let (dest_ir, dest_type) = scope.resolve_operand(dest_operand, self.program)?;
        let IrOperand::Var(dest) = dest_ir else {
            return Err(CompileError::MathDestinationMustBeVariable);
        };
        let expected_count = match op {
            MathOp::Move => 1,
            MathOp::Add | MathOp::Sub | MathOp::Mul | MathOp::Div | MathOp::Mod => 2,
        };
        if element.args.len() != expected_count {
            return Err(CompileError::MathArgumentCount {
                expected: expected_count,
                got: element.args.len(),
            });
        }
        if op != MathOp::Move && !dest_type.supports_arithmetic() {
            return Err(CompileError::MathUnsupportedType {
                data_type: dest_type,
            });
        }
        let mut args: heapless::Vec<IrOperand, MAX_ELEMENT_ARGS> = heapless::Vec::new();
        for (index, arg) in element.args.iter().enumerate() {
            let (arg_ir, arg_type) = scope.resolve_operand(*arg, self.program)?;
            if arg_type != dest_type {
                return Err(CompileError::MathTypeMismatch {
                    index,
                    expected: dest_type,
                    got: arg_type,
                });
            }
            let _ = args.push(arg_ir);
        }
        Ok(Instr::Math { op, args, dest })
    }

    fn compile_counter(
        &mut self,
        element: &Element,
        scope: &Scope,
        kind: CounterKind,
    ) -> Result<Instr, CompileError> {
        let expected = match kind {
            CounterKind::Ctu | CounterKind::Ctd => 5,
            CounterKind::Ctud => 8,
        };
        if element.args.len() != expected {
            return Err(CompileError::CounterArgumentCount {
                expected,
                got: element.args.len(),
            });
        }
        let args = element.args.clone();
        let (cu_idx, cd_idx, r_idx, ld_idx, pv_idx, q_idx, qu_idx, qd_idx, cv_idx) = match kind {
            CounterKind::Ctu => (Some(0), None, Some(1), None, 2, Some(3), None, None, 4),
            CounterKind::Ctd => (None, Some(0), None, Some(1), 2, Some(3), None, None, 4),
            CounterKind::Ctud => (
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                4,
                None,
                Some(5),
                Some(6),
                7,
            ),
        };

        let cu = match cu_idx {
            Some(index) => Some(counter_bool_input(scope, self.program, args[index], index)?),
            None => None,
        };
        let cd = match cd_idx {
            Some(index) => Some(counter_bool_input(scope, self.program, args[index], index)?),
            None => None,
        };
        let r = match r_idx {
            Some(index) => Some(counter_bool_input(scope, self.program, args[index], index)?),
            None => None,
        };
        let ld = match ld_idx {
            Some(index) => Some(counter_bool_input(scope, self.program, args[index], index)?),
            None => None,
        };

        let (pv, pv_type) = scope.resolve_operand(args[pv_idx], self.program)?;
        if pv_type.integer_range().is_none() {
            return Err(CompileError::CounterUnsupportedValueType {
                pin: pv_idx,
                data_type: pv_type,
            });
        }
        let (cv, cv_type) = counter_output_var(scope, self.program, args[cv_idx], cv_idx)?;
        if cv_type != pv_type {
            return Err(CompileError::CounterTypeMismatch {
                pin: cv_idx,
                expected: pv_type,
                got: cv_type,
            });
        }
        let q = match q_idx {
            Some(index) => Some(counter_output_bool(scope, self.program, args[index], index)?),
            None => None,
        };
        let qu = match qu_idx {
            Some(index) => Some(counter_output_bool(scope, self.program, args[index], index)?),
            None => None,
        };
        let qd = match qd_idx {
            Some(index) => Some(counter_output_bool(scope, self.program, args[index], index)?),
            None => None,
        };

        let state = self.next_counter_state;
        self.next_counter_state = self
            .next_counter_state
            .checked_add(1)
            .ok_or(CompileError::TooManyCounters)?;

        Ok(Instr::Counter {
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
        })
    }

    fn compile_timer(
        &mut self,
        element: &Element,
        scope: &Scope,
        kind: TimerKind,
    ) -> Result<Instr, CompileError> {
        if element.args.len() != 4 {
            return Err(CompileError::TimerArgumentCount {
                expected: 4,
                got: element.args.len(),
            });
        }
        let args = element.args.clone();
        let (input, input_type) = scope.resolve_operand(args[0], self.program)?;
        if input_type != DataType::Bool {
            return Err(CompileError::TimerTypeMismatch {
                pin: 0,
                expected: DataType::Bool,
                got: input_type,
            });
        }
        let (pt, pt_type) = scope.resolve_operand(args[1], self.program)?;
        if pt_type != DataType::Time {
            return Err(CompileError::TimerTypeMismatch {
                pin: 1,
                expected: DataType::Time,
                got: pt_type,
            });
        }
        let (q, q_type) = timer_output_var(scope, self.program, args[2], 2)?;
        if q_type != DataType::Bool {
            return Err(CompileError::TimerTypeMismatch {
                pin: 2,
                expected: DataType::Bool,
                got: q_type,
            });
        }
        let (et, et_type) = timer_output_var(scope, self.program, args[3], 3)?;
        if et_type != DataType::Time {
            return Err(CompileError::TimerTypeMismatch {
                pin: 3,
                expected: DataType::Time,
                got: et_type,
            });
        }
        let state = self.next_timer_state;
        self.next_timer_state = self
            .next_timer_state
            .checked_add(1)
            .ok_or(CompileError::TooManyTimers)?;
        Ok(Instr::Timer {
            kind,
            state,
            input,
            pt,
            q,
            et,
        })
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

        let instance_slot = self.next_call_slot;
        self.next_call_slot = self
            .next_call_slot
            .checked_add(1)
            .ok_or(CompileError::TooManyInstances)?;

        Ok(Instr::Call {
            function: function_id,
            args,
            dest,
            instance_slot,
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

fn timer_output_var(
    scope: &Scope,
    program: &Program,
    operand: Operand,
    pin: usize,
) -> Result<(VarRef, DataType), CompileError> {
    let (ir, data_type) = scope.resolve_operand(operand, program)?;
    let IrOperand::Var(var) = ir else {
        return Err(CompileError::TimerOutputMustBeVariable { pin });
    };
    Ok((var, data_type))
}

fn counter_bool_input(
    scope: &Scope,
    program: &Program,
    operand: Operand,
    pin: usize,
) -> Result<IrOperand, CompileError> {
    let (ir, data_type) = scope.resolve_operand(operand, program)?;
    if data_type != DataType::Bool {
        return Err(CompileError::CounterTypeMismatch {
            pin,
            expected: DataType::Bool,
            got: data_type,
        });
    }
    Ok(ir)
}

fn counter_output_var(
    scope: &Scope,
    program: &Program,
    operand: Operand,
    pin: usize,
) -> Result<(VarRef, DataType), CompileError> {
    let (ir, data_type) = scope.resolve_operand(operand, program)?;
    let IrOperand::Var(var) = ir else {
        return Err(CompileError::CounterOutputMustBeVariable { pin });
    };
    Ok((var, data_type))
}

fn counter_output_bool(
    scope: &Scope,
    program: &Program,
    operand: Operand,
    pin: usize,
) -> Result<VarRef, CompileError> {
    let (var, data_type) = counter_output_var(scope, program, operand, pin)?;
    if data_type != DataType::Bool {
        return Err(CompileError::CounterTypeMismatch {
            pin,
            expected: DataType::Bool,
            got: data_type,
        });
    }
    Ok(var)
}

/// `OR` sem operandos em uma rung com layout de pistas é a junção estrutural
/// de dois ramos paralelos. Com operandos/args continua sendo a porta OR.
fn is_structural_or(element: &Element) -> bool {
    element.kind == LadderElementKind::Or
        && element.args.is_empty()
        && element.operand.is_none()
        && element.rhs.is_none()
}

fn uses_parallel_layout(rung: &Rung) -> bool {
    rung.elements
        .iter()
        .any(|element| element.row != 0 || is_structural_or(element))
}

struct Lane {
    power: PowerExpr,
    open: bool,
    has_condition: bool,
}

struct Action {
    element: Element,
    power: PowerExpr,
}

#[derive(Debug, Clone, PartialEq)]
enum PowerExpr {
    Const(bool),
    Condition(Element),
    And(Box<PowerExpr>, Box<PowerExpr>),
    Or(Box<PowerExpr>, Box<PowerExpr>),
}

fn and_power(left: PowerExpr, right: PowerExpr) -> PowerExpr {
    match left {
        PowerExpr::Const(true) => right,
        left => PowerExpr::And(Box::new(left), Box::new(right)),
    }
}

fn or_power(left: PowerExpr, right: PowerExpr) -> PowerExpr {
    PowerExpr::Or(Box::new(left), Box::new(right))
}

fn check_power_depth(expr: &PowerExpr, extra_stack: usize) -> Result<(), CompileError> {
    if power_depth(expr) + extra_stack > 8 {
        Err(CompileError::ExpressionTooDeep)
    } else {
        Ok(())
    }
}

fn power_depth(expr: &PowerExpr) -> usize {
    match expr {
        // Folhas boolean gates n-árias podem usar até 2 posições extras de pilha.
        PowerExpr::Const(_) | PowerExpr::Condition(_) => 2,
        PowerExpr::And(left, right) | PowerExpr::Or(left, right) => {
            power_depth(left).max(1 + power_depth(right))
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
            | LadderElementKind::Move
            | LadderElementKind::Add
            | LadderElementKind::Sub
            | LadderElementKind::Mul
            | LadderElementKind::Div
            | LadderElementKind::Mod
            | LadderElementKind::Ctu
            | LadderElementKind::Ctd
            | LadderElementKind::Ctud
            | LadderElementKind::Ton
            | LadderElementKind::Tof
            | LadderElementKind::Tp
            | LadderElementKind::Function
            | LadderElementKind::Return
    )
}

fn math_op(kind: LadderElementKind) -> Option<MathOp> {
    match kind {
        LadderElementKind::Move => Some(MathOp::Move),
        LadderElementKind::Add => Some(MathOp::Add),
        LadderElementKind::Sub => Some(MathOp::Sub),
        LadderElementKind::Mul => Some(MathOp::Mul),
        LadderElementKind::Div => Some(MathOp::Div),
        LadderElementKind::Mod => Some(MathOp::Mod),
        _ => None,
    }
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
