use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::{
    DataType, FunctionId, RungId, TagId, TagWire, TargetSetup, Value, MAX_ELEMENT_ARGS,
    MAX_FUNCTION_ARGS,
};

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

/// Operações analógicas de ação (executadas quando o rung está energizado).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum MathOp {
    Move = 0,
    Add = 1,
    Sub = 2,
    Mul = 3,
    Div = 4,
    Mod = 5,
}

/// Contador IEC 61131-3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CounterKind {
    Ctu = 0,
    Ctd = 1,
    Ctud = 2,
}

/// Temporizador IEC 61131-3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum TimerKind {
    Ton = 0,
    Tof = 1,
    Tp = 2,
}

/// Referência de variável no IR: tag global ou slot local do frame atual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VarRef {
    Global(TagId),
    Local(u16),
}

/// Operando do IR: variável (global/local) ou literal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum IrOperand {
    Var(VarRef),
    Literal(Value),
}

/// Instruções de máquina de pilha booleana.
/// O scan avalia cada rung deixando no máximo um valor na pilha.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Instr {
    LoadBool(VarRef),
    LoadNot(VarRef),
    LoadConst(bool),
    LoadCompare {
        lhs: IrOperand,
        rhs: IrOperand,
        op: CmpOp,
    },
    And,
    Or,
    Xor,
    Not,
    /// Duplica o topo da pilha (permite várias ações compartilharem o mesmo power flow).
    Dup,
    StoreBool(VarRef),
    /// Se o topo da pilha for `true`, força a tag a `true`; senão mantém o estado.
    SetBool(VarRef),
    /// Se o topo da pilha for `true`, restaura a variável ao valor inicial
    /// (tag global: valor do programa; local/parâmetro: valor do início da chamada);
    /// senão mantém o estado.
    ResetBool(VarRef),
    /// Ação analógica: se o topo da pilha for `true`, calcula `op` sobre `args`
    /// (1 operando para `Move`, 2 para as demais) e grava em `dest`.
    Math {
        op: MathOp,
        args: heapless::Vec<IrOperand, MAX_ELEMENT_ARGS>,
        dest: VarRef,
    },
    /// Contador IEC: se o topo da pilha for `true`, executa o bloco com detecção
    /// de borda de subida persistida por `state`.
    Counter {
        kind: CounterKind,
        state: u16,
        cu: Option<IrOperand>,
        cd: Option<IrOperand>,
        r: Option<IrOperand>,
        ld: Option<IrOperand>,
        pv: IrOperand,
        q: Option<VarRef>,
        qu: Option<VarRef>,
        qd: Option<VarRef>,
        cv: VarRef,
    },
    /// Temporizador IEC: se o topo da pilha for `true`, executa o bloco usando
    /// `dt_ms` (intervalo desde o scan anterior) e estado persistente por `state`.
    Timer {
        kind: TimerKind,
        state: u16,
        input: IrOperand,
        pt: IrOperand,
        q: VarRef,
        et: VarRef,
    },
    /// Ação de rung: se o topo da pilha for `true`, chama a função. `dest` recebe
    /// o retorno quando a função retorna `Some(value)`; se retornar `None`, fica inalterado.
    Call {
        function: FunctionId,
        args: heapless::Vec<IrOperand, MAX_FUNCTION_ARGS>,
        dest: Option<VarRef>,
        /// Slot local de instância dentro do código chamador; cada ponto de
        /// chamada possui estado persistente próprio (timers/contadores).
        instance_slot: u16,
    },
    /// Ação de rung: se o topo da pilha for `true`, encerra a função retornando
    /// o valor do operando (ou `None`, quando não há operando).
    Return(Option<IrOperand>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RungCode {
    pub id: RungId,
    pub code: Vec<Instr>,
}

/// Função compilada. Slots `0..param_types.len()` são parâmetros; os demais são
/// locais inicializados com `locals[i]` a cada chamada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionCode {
    pub id: FunctionId,
    pub name: heapless::String<32>,
    pub return_type: Option<DataType>,
    pub param_types: Vec<DataType>,
    pub locals: Vec<Value>,
    pub rungs: Vec<RungCode>,
}

/// Programa pronto para executar ou gerar código: autocontido (tags + funções + código).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrProgram {
    pub target: TargetSetup,
    pub tags: Vec<TagWire>,
    pub functions: Vec<FunctionCode>,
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

