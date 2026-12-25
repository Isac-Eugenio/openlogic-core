use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::{Operand, RungId, TagWire, TargetSetup};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CmpOp {
    Eq = 0,
    Ne = 1,
    Gt = 2,
    Ge = 3,
    Lt = 4,
    Le = 5,
}

/// Instruções de máquina de pilha booleana.
/// O scan avalia cada rung deixando no máximo um valor na pilha.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Instr {
    LoadBool(crate::model::TagId),
    LoadNot(crate::model::TagId),
    LoadCompare {
        lhs: Operand,
        rhs: Operand,
        op: CmpOp,
    },
    And,
    Or,
    StoreBool(crate::model::TagId),
    /// Se o topo da pilha for `true`, força a tag a `true`; senão mantém o estado.
    SetBool(crate::model::TagId),
    /// Se o topo da pilha for `true`, restaura a tag ao valor inicial do programa;
    /// senão mantém o estado.
    ResetBool(crate::model::TagId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RungCode {
    pub id: RungId,
    pub code: Vec<Instr>,
}

/// Programa pronto para executar ou gerar código: autocontido (tags + código).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrProgram {
    pub target: TargetSetup,
    pub tags: Vec<TagWire>,
    pub rungs: Vec<RungCode>,
}

impl IrProgram {
    pub fn to_bytes(&self) -> Result<Vec<u8>, postcard::Error> {
        postcard::to_allocvec(self)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, postcard::Error> {
        postcard::from_bytes(bytes)
    }
}
