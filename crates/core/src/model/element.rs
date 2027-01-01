use serde::{Deserialize, Serialize};

use crate::model::{
    FunctionId, LadderElementKind, Operand, RungId, MAX_ELEMENT_ARGS,
};

impl Default for Element {
    fn default() -> Self {
        Self::new(LadderElementKind::NormalOpen, 0, 0, 0, None)
    }
}

/// Um item colocado na grade do diagrama.
/// Terminais são booleanos; valores analógicos chegam como `Operand`.
/// `rhs` é o segundo operando de `Equal`/`NotEqual`/comparações ordenadas.
///
/// `row = 0` é a pista principal do rung; `row > 0` são ramos paralelos
/// abaixo dela. Um `OR` sem operandos (`LadderElementKind::Or` com
/// `args`/`operand`/`rhs` vazios) na pista pai é a junção (merge) que
/// combina o fluxo da pista pai com o da pista `row + 1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub kind: LadderElementKind,
    pub rung: RungId,
    pub col: u16,
    pub row: u16,
    pub operand: Option<Operand>,
    pub rhs: Option<Operand>,
    /// Id da função chamada quando `kind == Function`.
    pub function: Option<FunctionId>,
    /// Argumentos de chamada ou entradas de operadores booleanos n-ários.
    pub args: heapless::Vec<Operand, MAX_ELEMENT_ARGS>,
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
            function: None,
            args: heapless::Vec::new(),
        }
    }

    pub const fn with_kind(mut self, kind: LadderElementKind) -> Self {
        self.kind = kind;
        self
    }

    pub const fn with_rung(mut self, rung: RungId) -> Self {
        self.rung = rung;
        self
    }

    pub const fn with_position(mut self, col: u16, row: u16) -> Self {
        self.col = col;
        self.row = row;
        self
    }

    pub const fn with_operand(mut self, operand: Operand) -> Self {
        self.operand = Some(operand);
        self
    }

    pub const fn with_rhs(mut self, rhs: Operand) -> Self {
        self.rhs = Some(rhs);
        self
    }

    pub const fn with_function(mut self, function: FunctionId) -> Self {
        self.function = Some(function);
        self
    }

    pub fn with_args(mut self, args: &[Operand]) -> Self {
        self.args = heapless::Vec::from_slice(args).expect("argumentos demais");
        self
    }

    pub fn kind(&self) -> LadderElementKind {
        self.kind
    }

    pub fn set_kind(&mut self, kind: LadderElementKind) {
        self.kind = kind;
    }

    pub fn rung(&self) -> RungId {
        self.rung
    }

    pub fn position(&self) -> (u16, u16) {
        (self.col, self.row)
    }

    pub fn set_position(&mut self, col: u16, row: u16) {
        self.col = col;
        self.row = row;
    }

    pub fn operand(&self) -> Option<Operand> {
        self.operand
    }

    pub fn set_operand(&mut self, operand: Option<Operand>) {
        self.operand = operand;
    }

    pub fn rhs(&self) -> Option<Operand> {
        self.rhs
    }

    pub fn set_rhs(&mut self, rhs: Option<Operand>) {
        self.rhs = rhs;
    }

    pub fn function(&self) -> Option<FunctionId> {
        self.function
    }

    pub fn set_function(&mut self, function: Option<FunctionId>) {
        self.function = function;
    }

    pub fn args(&self) -> &[Operand] {
        &self.args
    }

    pub fn set_args(&mut self, args: heapless::Vec<Operand, MAX_ELEMENT_ARGS>) {
        self.args = args;
    }

    pub fn add_arg(&mut self, arg: Operand) -> Result<(), Operand> {
        self.args.push(arg)
    }

    pub fn clear_args(&mut self) {
        self.args.clear();
    }
}
