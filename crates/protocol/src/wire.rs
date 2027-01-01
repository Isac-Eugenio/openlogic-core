//! Primitivas compartilhadas do domínio, serializáveis com postcard.
//!
//! Regras: nunca `usize`/`isize` (variam entre 64-bit e 32-bit), nunca `f64`
//! (sem suporte nativo em muitos alvos ESP32), e campos de texto com limite fixo
//! via `heapless::String` para caber em buffers estáticos no firmware.

use serde::{Deserialize, Serialize};

pub type TagId = u32;
pub type RungId = u32;
pub type FunctionId = u32;

/// Quantidade máxima de parâmetros/argumentos de uma chamada de função.
pub const MAX_FUNCTION_ARGS: usize = 8;

/// Quantidade máxima de operandos de um elemento (ex.: entradas de AND/OR/NAND...).
pub const MAX_ELEMENT_ARGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Language {
    Ladder = 0,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum LadderElementKind {
    NormalOpen = 0,
    NormalClosed = 1,
    Coil = 2,
    Equal = 3,
    NotEqual = 4,
    SetBool = 5,
    ResetBool = 6,
    /// Chamada de função do projeto (ação de rung, condicionada ao fluxo de energia).
    Function = 7,
    /// Encerra a função atual, opcionalmente retornando um valor.
    Return = 8,
    /// Operador lógico booleano n-ário (`args`, ou `operand` + `rhs` legado).
    And = 9,
    Or = 10,
    Xor = 11,
    /// Operador lógico booleano unário (`operand`).
    Not = 12,
    Nand = 13,
    Nor = 14,
    Xnor = 15,
    /// Comparações ordenadas (analógicas/numéricas): lhs > rhs.
    Greater = 16,
    /// lhs >= rhs.
    GreaterEqual = 17,
    /// lhs < rhs.
    Less = 18,
    /// lhs <= rhs.
    LessEqual = 19,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum DataType {
    Bool = 0,
    Int = 1,
    Real = 2,
    Time = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Real(f32),
    Time(u32),
}

impl Value {
    pub const fn data_type(&self) -> DataType {
        match self {
            Value::Bool(_) => DataType::Bool,
            Value::Int(_) => DataType::Int,
            Value::Real(_) => DataType::Real,
            Value::Time(_) => DataType::Time,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PinDirection {
    Input = 0,
    Output = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PinPull {
    None = 0,
    Up = 1,
    Down = 2,
}

/// Configuração de pino: `pin` é obrigatório; direção e pull têm defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpioConfig {
    pub pin: u8,
    pub direction: PinDirection,
    pub pull: PinPull,
}

impl Default for GpioConfig {
    fn default() -> Self {
        Self {
            pin: 0,
            direction: PinDirection::Input,
            pull: PinPull::None,
        }
    }
}

impl GpioConfig {
    pub const fn default() -> Self {
        Self {
            pin: 0,
            direction: PinDirection::Input,
            pull: PinPull::None,
        }
    }

    pub const fn new(pin: u8) -> Self {
        Self {
            pin,
            direction: PinDirection::Input,
            pull: PinPull::None,
        }
    }

    pub const fn with_direction(mut self, direction: PinDirection) -> Self {
        self.direction = direction;
        self
    }

    pub const fn with_pull(mut self, pull: PinPull) -> Self {
        self.pull = pull;
        self
    }

    /// Pull resistors só fazem sentido em entradas.
    pub fn is_valid(&self) -> bool {
        !(matches!(self.direction, PinDirection::Output)
            && !matches!(self.pull, PinPull::None))
    }
}

/// Ligação física de uma tag (o `setup` gerado nasce daqui).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    Gpio(GpioConfig),
    // depois: Adc(u8), Pwm(u8)...
}

/// Variável/tag: o dado do CLP, não um elemento do diagrama.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TagWire {
    pub id: TagId,
    pub name: heapless::String<32>,
    pub data_type: DataType,
    pub value: Value,
    pub binding: Option<Binding>,
}

/// Elemento do diagrama. Terminais são sempre BOOL; o analógico entra por `operand`.
/// `rhs` é o segundo operando de comparações (`Equal`/`NotEqual`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementWire {
    pub kind: LadderElementKind,
    pub rung: RungId,
    pub col: u16,
    pub row: u16,
    pub operand: Option<OperandWire>,
    pub rhs: Option<OperandWire>,
    /// Função chamada quando `kind == Function`.
    pub function: Option<FunctionId>,
    /// Argumentos de chamada ou entradas de operadores booleanos n-ários.
    pub args: heapless::Vec<OperandWire, MAX_ELEMENT_ARGS>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum OperandWire {
    Tag(TagId),
    Literal(Value),
}
