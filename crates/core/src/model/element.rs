use serde::{Deserialize, Serialize};

use crate::model::{LadderElementKind, Operand, RungId};

/// Um item colocado na grade do diagrama.
/// Terminais são booleanos; valores analógicos chegam como `Operand`.
/// `rhs` é o segundo operando de `Equal`/`NotEqual`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub kind: LadderElementKind,
    pub rung: RungId,
    pub col: u16,
    pub row: u16,
    pub operand: Option<Operand>,
    pub rhs: Option<Operand>,
}

impl Element {
    pub const fn new(
        kind: LadderElementKind,
        rung: RungId,
        col: u16,
        row: u16,
        operand: Option<Operand>,
    ) -> Self {
        Self {
            kind,
            rung,
            col,
            row,
            operand,
            rhs: None,
        }
    }

    pub const fn with_rhs(mut self, rhs: Operand) -> Self {
        self.rhs = Some(rhs);
        self
    }
}
