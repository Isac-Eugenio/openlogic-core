use alloc::vec::Vec;

use crate::ir::{CmpOp, Instr, IrProgram, RungCode};
use crate::model::{
    Binding, DataType, Element, LadderElementKind, Operand, Program, TagId, TagWire, TargetError,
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
}

/// Compila o modelo editável para o IR. Por ora, rungs em série (AND).
/// Ramos paralelos (OR) e blocos de comparação entram nas próximas iterações.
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

    let mut rungs = Vec::with_capacity(program.rungs.len());
    for rung in &program.rungs {
        if rung.elements.is_empty() {
            return Err(CompileError::EmptyRung);
        }
        let mut code = Vec::with_capacity(rung.elements.len() * 2);
        for element in &rung.elements {
            emit_element(element, program, &mut code)?;
        }
        rungs.push(RungCode { id: rung.id, code });
    }

    let ir = IrProgram { target, tags, rungs };

    // Limite alinhado ao buffer de fio do protocolo.
    if postcard::to_allocvec(&ir)
        .map_or(true, |bytes| bytes.len() > logic_protocol::MAX_IR_BYTES)
    {
        return Err(CompileError::ProgramTooLarge);
    }

    Ok(ir)
}

fn emit_element(
    element: &Element,
    program: &Program,
    code: &mut Vec<Instr>,
) -> Result<(), CompileError> {
    match element.kind {
        LadderElementKind::NormalOpen => code.push(Instr::LoadBool(bool_tag(element, program)?)),
        LadderElementKind::NormalClosed => code.push(Instr::LoadNot(bool_tag(element, program)?)),
        LadderElementKind::Coil => code.push(Instr::StoreBool(bool_tag(element, program)?)),
        LadderElementKind::SetBool => code.push(Instr::SetBool(bool_tag(element, program)?)),
        LadderElementKind::ResetBool => code.push(Instr::ResetBool(bool_tag(element, program)?)),
        LadderElementKind::Equal => code.push(compare_instr(element, program, CmpOp::Eq)?),
        LadderElementKind::NotEqual => code.push(compare_instr(element, program, CmpOp::Ne)?),
    }
    Ok(())
}

fn bool_tag(element: &Element, program: &Program) -> Result<TagId, CompileError> {
    let Some(Operand::Tag(tag_id)) = element.operand else {
        return Err(CompileError::MissingOperand);
    };
    let tag = program
        .tag(tag_id)
        .ok_or(CompileError::UnknownTag(tag_id))?;
    if tag.data_type != DataType::Bool {
        return Err(CompileError::TypeMismatch {
            tag: tag_id,
            expected: DataType::Bool,
        });
    }
    Ok(tag_id)
}

fn compare_instr(element: &Element, program: &Program, op: CmpOp) -> Result<Instr, CompileError> {
    let lhs = element.operand.ok_or(CompileError::MissingOperand)?;
    let rhs = element.rhs.ok_or(CompileError::MissingOperand)?;
    let lhs_type = operand_type(lhs, program)?;
    let rhs_type = operand_type(rhs, program)?;
    if lhs_type != rhs_type {
        return Err(CompileError::CompareTypeMismatch {
            lhs: lhs_type,
            rhs: rhs_type,
        });
    }
    Ok(Instr::LoadCompare { lhs, rhs, op })
}

fn operand_type(operand: Operand, program: &Program) -> Result<DataType, CompileError> {
    match operand {
        Operand::Tag(id) => program
            .tag(id)
            .map(|tag| tag.data_type)
            .ok_or(CompileError::UnknownTag(id)),
        Operand::Literal(value) => Ok(value.data_type()),
    }
}

fn heapless_name(name: &str) -> Result<heapless::String<32>, CompileError> {
    heapless::String::try_from(name).map_err(|_| CompileError::ProgramTooLarge)
}
