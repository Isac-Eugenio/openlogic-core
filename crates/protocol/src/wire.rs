//! Primitivas compartilhadas do domínio, serializáveis com postcard.
//!
//! Regras: nunca `usize`/`isize` (variam entre 64-bit e 32-bit), tipos de largura
//! fixa (incluindo `Double`/`f64` de 64 bits para tipos analógicos, sujeito a
//! soft-float em alvos sem FPU de 64 bits) e campos de texto com limite fixo via
//! `heapless::String` para caber em buffers estáticos no firmware.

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
    /// Ação analógica: copia `args[0]` para o destino (`operand`).
    Move = 20,
    /// Ação analógica: soma `args[0] + args[1]` no destino.
    Add = 21,
    /// Ação analógica: subtrai `args[0] - args[1]` no destino.
    Sub = 22,
    /// Ação analógica: multiplica `args[0] * args[1]` no destino.
    Mul = 23,
    /// Ação analógica: divide `args[0] / args[1]` no destino.
    Div = 24,
    /// Ação analógica: resto de `args[0] % args[1]` no destino.
    Mod = 25,
    /// Contador crescente IEC 61131-3 (CU, R, PV -> Q, CV).
    Ctu = 26,
    /// Contador decrescente IEC 61131-3 (CD, LD, PV -> Q, CV).
    Ctd = 27,
    /// Contador crescente/decrescente IEC 61131-3 (CU, CD, R, LD, PV -> QU, QD, CV).
    Ctud = 28,
    /// Temporizador com atraso na energização (IN, PT -> Q, ET).
    Ton = 29,
    /// Temporizador com atraso na desenergização (IN, PT -> Q, ET).
    Tof = 30,
    /// Temporizador de pulso (IN, PT -> Q, ET).
    Tp = 31,
}

/// Casas decimais do tipo `Decimal` (inteiro escalado por 10^4).
pub const DECIMAL_FRACTION_DIGITS: u8 = 4;
/// Fator de escala do tipo `Decimal`: valor real = `raw / DECIMAL_SCALE`.
pub const DECIMAL_SCALE: i64 = 10_000;

/// Tipos escalares nativos do CLP.
///
/// A organização segue a convenção IEC 61131-3 com aliases usuais de mercado:
/// - bits/bit strings: `Bool`, `Byte`, `Word`, `DWord`, `LWord`;
/// - inteiros com sinal: `SInt` (8), `Int` (16), `DInt` (32), `LInt` (64, alias BigInt);
/// - inteiros sem sinal: `USInt` (8), `UInt` (16), `UDInt` (32), `ULInt` (64);
/// - ponto flutuante: `Real` (32 bits), `Double` (64 bits, alias LReal);
/// - decimal fixo: `Decimal` (64 bits, 4 casas decimais);
/// - tempo: `Time` (32 bits, duração em ms).
///
/// Estruturas compostas (ARRAY/STRUCT/ENUM/STRING) ficam no descritor
/// `openlogic_core::model::types::PlcType`, no crate `openlogic-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum DataType {
    Bool = 0,
    Byte = 1,
    Word = 2,
    DWord = 3,
    LWord = 4,
    SInt = 5,
    Int = 6,
    DInt = 7,
    LInt = 8,
    USInt = 9,
    UInt = 10,
    UDInt = 11,
    ULInt = 12,
    Real = 13,
    Double = 14,
    Decimal = 15,
    Time = 16,
    DateTime = 17,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeCategory {
    Bool,
    /// Byte, Word, DWord, LWord — sequências de bits com valor unsigned.
    BitString,
    SignedInteger,
    UnsignedInteger,
    Float,
    Decimal,
    Time,
    DateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeInfo {
    pub data_type: DataType,
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub bits: u8,
    pub bytes: u8,
    pub signed: bool,
    pub category: TypeCategory,
}

const fn type_info(
    data_type: DataType,
    name: &'static str,
    aliases: &'static [&'static str],
    bits: u8,
    signed: bool,
    category: TypeCategory,
) -> TypeInfo {
    let bytes = if bits <= 8 { 1 } else { (bits + 7) / 8 };
    TypeInfo {
        data_type,
        name,
        aliases,
        bits,
        bytes,
        signed,
        category,
    }
}

impl DataType {
    pub const ALL: &'static [DataType] = &[
        DataType::Bool,
        DataType::Byte,
        DataType::Word,
        DataType::DWord,
        DataType::LWord,
        DataType::SInt,
        DataType::Int,
        DataType::DInt,
        DataType::LInt,
        DataType::USInt,
        DataType::UInt,
        DataType::UDInt,
        DataType::ULInt,
        DataType::Real,
        DataType::Double,
        DataType::Decimal,
        DataType::Time,
        DataType::DateTime,
    ];

    pub const fn info(self) -> TypeInfo {
        match self {
            DataType::Bool => type_info(
                self, "BOOL", &["BIT"], 1, false, TypeCategory::Bool,
            ),
            DataType::Byte => type_info(
                self, "BYTE", &["BYT"], 8, false, TypeCategory::BitString,
            ),
            DataType::Word => type_info(
                self, "WORD", &["W"], 16, false, TypeCategory::BitString,
            ),
            DataType::DWord => type_info(
                self, "DWORD", &["DW"], 32, false, TypeCategory::BitString,
            ),
            DataType::LWord => type_info(
                self, "LWORD", &["LW"], 64, false, TypeCategory::BitString,
            ),
            DataType::SInt => type_info(
                self, "SINT", &["INT8"], 8, true, TypeCategory::SignedInteger,
            ),
            DataType::Int => type_info(
                self, "INT", &["INT16"], 16, true, TypeCategory::SignedInteger,
            ),
            DataType::DInt => type_info(
                self, "DINT", &["INT32"], 32, true, TypeCategory::SignedInteger,
            ),
            DataType::LInt => type_info(
                self, "LINT", &["BIGINT", "INT64"], 64, true, TypeCategory::SignedInteger,
            ),
            DataType::USInt => type_info(
                self, "USINT", &["UINT8"], 8, false, TypeCategory::UnsignedInteger,
            ),
            DataType::UInt => type_info(
                self, "UINT", &["UINT16"], 16, false, TypeCategory::UnsignedInteger,
            ),
            DataType::UDInt => type_info(
                self, "UDINT", &["UINT32"], 32, false, TypeCategory::UnsignedInteger,
            ),
            DataType::ULInt => type_info(
                self, "ULINT", &["UINT64"], 64, false, TypeCategory::UnsignedInteger,
            ),
            DataType::Real => type_info(
                self, "REAL", &["FLOAT", "FLOAT32"], 32, true, TypeCategory::Float,
            ),
            DataType::Double => type_info(
                self, "DOUBLE", &["LREAL", "FLOAT64"], 64, true, TypeCategory::Float,
            ),
            DataType::Decimal => type_info(
                self, "DECIMAL", &["DEC"], 64, true, TypeCategory::Decimal,
            ),
            DataType::Time => type_info(
                self, "TIME", &["DURATION"], 32, false, TypeCategory::Time,
            ),
            DataType::DateTime => type_info(
                self,
                "DATETIME",
                &["DT", "DATE_TIME", "TIMESTAMP"],
                64,
                true,
                TypeCategory::DateTime,
            ),
        }
    }

    pub const fn name(self) -> &'static str {
        self.info().name
    }

    pub const fn bits(self) -> u8 {
        self.info().bits
    }

    pub const fn byte_size(self) -> u8 {
        self.info().bytes
    }

    pub const fn category(self) -> TypeCategory {
        self.info().category
    }

    pub const fn is_signed(self) -> bool {
        self.info().signed
    }

    pub const fn is_bit_string(self) -> bool {
        matches!(self.category(), TypeCategory::BitString)
    }

    pub const fn is_integer(self) -> bool {
        matches!(
            self.category(),
            TypeCategory::SignedInteger | TypeCategory::UnsignedInteger
        )
    }

    pub const fn is_float(self) -> bool {
        matches!(self.category(), TypeCategory::Float)
    }

    pub const fn is_decimal(self) -> bool {
        matches!(self.category(), TypeCategory::Decimal)
    }

    pub const fn is_time(self) -> bool {
        matches!(self.category(), TypeCategory::Time)
    }

    pub const fn is_datetime(self) -> bool {
        matches!(self.category(), TypeCategory::DateTime)
    }

    /// Tipos aceitos em comparações ordenadas (`>`, `>=`, `<`, `<=`).
    pub const fn is_ordered(self) -> bool {
        !matches!(self.category(), TypeCategory::Bool)
    }

    /// Tipos com representação numérica/ordenável (inclui bits, tempo e decimal).
    pub const fn is_numeric(self) -> bool {
        !matches!(self.category(), TypeCategory::Bool)
    }

    /// Tipos que aceitam operações aritméticas (`ADD`, `SUB`, `MUL`, `DIV`, `MOD`).
    /// `Bool` e `Time` não participam de aritmética neste primeiro momento.
    pub const fn supports_arithmetic(self) -> bool {
        matches!(
            self.category(),
            TypeCategory::BitString
                | TypeCategory::SignedInteger
                | TypeCategory::UnsignedInteger
                | TypeCategory::Float
                | TypeCategory::Decimal
        )
    }

    /// Intervalo de inteiros aceito por tipos inteiros e bit strings.
    pub const fn integer_range(self) -> Option<(i128, i128)> {
        match self {
            DataType::Byte => Some((0, u8::MAX as i128)),
            DataType::Word => Some((0, u16::MAX as i128)),
            DataType::DWord => Some((0, u32::MAX as i128)),
            DataType::LWord => Some((0, u64::MAX as i128)),
            DataType::SInt => Some((i8::MIN as i128, i8::MAX as i128)),
            DataType::Int => Some((i16::MIN as i128, i16::MAX as i128)),
            DataType::DInt => Some((i32::MIN as i128, i32::MAX as i128)),
            DataType::LInt => Some((i64::MIN as i128, i64::MAX as i128)),
            DataType::USInt => Some((0, u8::MAX as i128)),
            DataType::UInt => Some((0, u16::MAX as i128)),
            DataType::UDInt => Some((0, u32::MAX as i128)),
            DataType::ULInt => Some((0, u64::MAX as i128)),
            _ => None,
        }
    }

    pub const fn default_value(self) -> Value {
        match self {
            DataType::Bool => Value::Bool(false),
            DataType::Byte => Value::Byte(0),
            DataType::Word => Value::Word(0),
            DataType::DWord => Value::DWord(0),
            DataType::LWord => Value::LWord(0),
            DataType::SInt => Value::SInt(0),
            DataType::Int => Value::Int(0),
            DataType::DInt => Value::DInt(0),
            DataType::LInt => Value::LInt(0),
            DataType::USInt => Value::USInt(0),
            DataType::UInt => Value::UInt(0),
            DataType::UDInt => Value::UDInt(0),
            DataType::ULInt => Value::ULInt(0),
            DataType::Real => Value::Real(0.0),
            DataType::Double => Value::Double(0.0),
            DataType::Decimal => Value::Decimal(0),
            DataType::Time => Value::Time(0),
            DataType::DateTime => Value::DateTime(0),
        }
    }

    /// Resolve o nome IEC ou um alias usual (`BIGINT`, `LREAL`, `INT32`, ...).
    pub fn from_name(raw: &str) -> Option<Self> {
        let text = raw.trim();
        for &data_type in Self::ALL {
            let info = data_type.info();
            if text.eq_ignore_ascii_case(info.name)
                || info.aliases.iter().any(|alias| text.eq_ignore_ascii_case(alias))
            {
                return Some(data_type);
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Bool(bool),
    Byte(u8),
    Word(u16),
    DWord(u32),
    LWord(u64),
    SInt(i8),
    Int(i16),
    DInt(i32),
    LInt(i64),
    USInt(u8),
    UInt(u16),
    UDInt(u32),
    ULInt(u64),
    Real(f32),
    Double(f64),
    /// Valor decimal com sinal, escalado por `DECIMAL_SCALE` (4 casas decimais).
    Decimal(i64),
    Time(u32),
    /// Data/hora UTC em milissegundos desde 1970-01-01T00:00:00Z.
    DateTime(i64),
}

impl Value {
    pub const fn data_type(&self) -> DataType {
        match self {
            Value::Bool(_) => DataType::Bool,
            Value::Byte(_) => DataType::Byte,
            Value::Word(_) => DataType::Word,
            Value::DWord(_) => DataType::DWord,
            Value::LWord(_) => DataType::LWord,
            Value::SInt(_) => DataType::SInt,
            Value::Int(_) => DataType::Int,
            Value::DInt(_) => DataType::DInt,
            Value::LInt(_) => DataType::LInt,
            Value::USInt(_) => DataType::USInt,
            Value::UInt(_) => DataType::UInt,
            Value::UDInt(_) => DataType::UDInt,
            Value::ULInt(_) => DataType::ULInt,
            Value::Real(_) => DataType::Real,
            Value::Double(_) => DataType::Double,
            Value::Decimal(_) => DataType::Decimal,
            Value::Time(_) => DataType::Time,
            Value::DateTime(_) => DataType::DateTime,
        }
    }

    /// Codifica o valor escalar em até 64 bits para armazenamento atômico/serial.
    /// Valores `Decimal` usam o inteiro escalado; `Real`/`Double` usam os bits IEEE.
    pub const fn to_bits(self) -> u64 {
        match self {
            Value::Bool(v) => v as u64,
            Value::Byte(v) | Value::USInt(v) => v as u64,
            Value::Word(v) | Value::UInt(v) => v as u64,
            Value::DWord(v) | Value::UDInt(v) => v as u64,
            Value::LWord(v) | Value::ULInt(v) => v,
            Value::SInt(v) => (v as u8) as u64,
            Value::Int(v) => (v as u16) as u64,
            Value::DInt(v) => (v as u32) as u64,
            Value::LInt(v) => v as u64,
            Value::Real(v) => v.to_bits() as u64,
            Value::Double(v) => v.to_bits(),
            Value::Decimal(v) => v as u64,
            Value::Time(v) => v as u64,
            Value::DateTime(v) => v as u64,
        }
    }

    /// Reconstrói um valor escalar a partir dos bits e do tipo declarado.
    pub const fn from_bits(data_type: DataType, bits: u64) -> Self {
        match data_type {
            DataType::Bool => Value::Bool(bits != 0),
            DataType::Byte => Value::Byte(bits as u8),
            DataType::Word => Value::Word(bits as u16),
            DataType::DWord => Value::DWord(bits as u32),
            DataType::LWord => Value::LWord(bits),
            DataType::SInt => Value::SInt((bits as u8) as i8),
            DataType::Int => Value::Int((bits as u16) as i16),
            DataType::DInt => Value::DInt((bits as u32) as i32),
            DataType::LInt => Value::LInt(bits as i64),
            DataType::USInt => Value::USInt(bits as u8),
            DataType::UInt => Value::UInt(bits as u16),
            DataType::UDInt => Value::UDInt(bits as u32),
            DataType::ULInt => Value::ULInt(bits),
            DataType::Real => Value::Real(f32::from_bits(bits as u32)),
            DataType::Double => Value::Double(f64::from_bits(bits)),
            DataType::Decimal => Value::Decimal(bits as i64),
            DataType::Time => Value::Time(bits as u32),
            DataType::DateTime => Value::DateTime(bits as i64),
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
