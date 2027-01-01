//! Catálogo de tipos do CLP: metadados dos escalares + descritores compostos.
//!
//! `DataType` (em `openlogic-protocol`) identifica os tipos escalares usados em
//! tags, operandos e no IR. Este módulo complementa o catálogo com estruturas
//! usadas em CLPs (ARRAY, STRUCT/UDT, ENUM e STRING) e validações de tamanho.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::DataType;

/// Profundidade máxima de aninhamento de tipos compostos.
pub const MAX_TYPE_DEPTH: usize = 8;
/// Tamanho máximo de um tipo composto em bytes (proteção para memória do CLP).
pub const MAX_TYPE_BYTES: u32 = 4096;
/// Tamanho máximo de um tipo composto em bits.
pub const MAX_TYPE_BITS: u32 = MAX_TYPE_BYTES * 8;
/// Quantidade máxima de elementos de um ARRAY (índices 0..length-1).
pub const MAX_ARRAY_LENGTH: u16 = u16::MAX;
/// Quantidade máxima de campos de um STRUCT/UDT.
pub const MAX_STRUCT_FIELDS: usize = 64;
/// Quantidade máxima de variantes de um ENUM.
pub const MAX_ENUM_VARIANTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructField {
    pub name: String,
    pub data_type: PlcType,
}

impl StructField {
    pub fn new(name: impl Into<String>, data_type: impl Into<PlcType>) -> Self {
        Self {
            name: name.into(),
            data_type: data_type.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumVariant {
    pub name: String,
    pub value: i64,
}

impl EnumVariant {
    pub fn new(name: impl Into<String>, value: i64) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }
}

/// Descritor recursivo de tipo do CLP.
///
/// A memória é considerada **empacotada** para fins de dimensionamento:
/// `bit_width` é a soma exata dos bits e `byte_size` arredonda para cima.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlcType {
    Scalar(DataType),
    Array {
        element: Box<PlcType>,
        length: u16,
    },
    Struct {
        name: String,
        fields: Vec<StructField>,
    },
    Enum {
        name: String,
        base: DataType,
        variants: Vec<EnumVariant>,
    },
    /// STRING de tamanho fixo (`max_len` caracteres ASCII + terminador zero).
    Text {
        max_len: u16,
    },
}

impl From<DataType> for PlcType {
    fn from(value: DataType) -> Self {
        Self::Scalar(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError {
    EmptyArray,
    ArrayTooLong { length: usize, max: usize },
    EmptyStruct,
    EmptyTypeName,
    EmptyFieldName,
    TooManyFields { count: usize, max: usize },
    DuplicateField(String),
    EmptyEnum,
    EmptyEnumVariantName,
    TooManyVariants { count: usize, max: usize },
    DuplicateEnumVariant(String),
    DuplicateEnumValue(i64),
    EnumBaseNotInteger(DataType),
    EnumValueOutOfRange { value: i64, base: DataType },
    EmptyText,
    TextTooLong { length: usize, max: usize },
    TooDeep { depth: usize, max: usize },
    TooLarge { bits: u32, max_bits: u32 },
    ArithmeticOverflow,
}

impl PlcType {
    pub fn scalar(data_type: DataType) -> Self {
        Self::Scalar(data_type)
    }

    pub fn array(element: impl Into<PlcType>, length: u16) -> Self {
        Self::Array {
            element: Box::new(element.into()),
            length,
        }
    }

    pub fn structure(name: impl Into<String>, fields: Vec<StructField>) -> Self {
        Self::Struct {
            name: name.into(),
            fields,
        }
    }

    pub fn enumeration(
        name: impl Into<String>,
        base: DataType,
        variants: Vec<EnumVariant>,
    ) -> Self {
        Self::Enum {
            name: name.into(),
            base,
            variants,
        }
    }

    pub fn text(max_len: u16) -> Self {
        Self::Text { max_len }
    }

    pub fn is_scalar(&self) -> bool {
        matches!(self, Self::Scalar(_))
    }

    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array { .. })
    }

    pub fn is_struct(&self) -> bool {
        matches!(self, Self::Struct { .. })
    }

    pub fn is_enum(&self) -> bool {
        matches!(self, Self::Enum { .. })
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text { .. })
    }

    pub fn scalar_data_type(&self) -> Option<DataType> {
        match self {
            Self::Scalar(data_type) => Some(*data_type),
            _ => None,
        }
    }

    /// Valida a árvore de tipos e retorna a quantidade exata de bits.
    pub fn bit_width(&self) -> Result<u32, TypeError> {
        let bits = self.raw_bits(0)?;
        if bits > MAX_TYPE_BITS {
            return Err(TypeError::TooLarge {
                bits,
                max_bits: MAX_TYPE_BITS,
            });
        }
        Ok(bits)
    }

    /// Quantidade de bytes necessária (bits arredondados para cima).
    pub fn byte_size(&self) -> Result<u32, TypeError> {
        let bits = self.bit_width()?;
        Ok(bits.div_ceil(8))
    }

    /// Valida o descritor sem alocar.
    pub fn validate(&self) -> Result<(), TypeError> {
        self.bit_width().map(|_| ())
    }

    /// Nome IEC/legível do tipo (ex.: `ARRAY[0..9] OF INT`).
    pub fn type_name(&self) -> String {
        match self {
            Self::Scalar(data_type) => data_type.name().to_string(),
            Self::Array { element, length } => {
                let last = length.saturating_sub(1);
                format!("ARRAY[0..{}] OF {}", last, element.type_name())
            }
            Self::Struct { name, .. } => name.clone(),
            Self::Enum { name, .. } => name.clone(),
            Self::Text { max_len } => format!("STRING[{}]", max_len),
        }
    }

    fn raw_bits(&self, depth: usize) -> Result<u32, TypeError> {
        if depth > MAX_TYPE_DEPTH {
            return Err(TypeError::TooDeep {
                depth,
                max: MAX_TYPE_DEPTH,
            });
        }
        match self {
            Self::Scalar(data_type) => Ok(data_type.bits() as u32),
            Self::Array { element, length } => {
                if *length == 0 {
                    return Err(TypeError::EmptyArray);
                }
                if *length > MAX_ARRAY_LENGTH {
                    return Err(TypeError::ArrayTooLong {
                        length: *length as usize,
                        max: MAX_ARRAY_LENGTH as usize,
                    });
                }
                let element_bits = element.raw_bits(depth + 1)?;
                let bits = element_bits
                    .checked_mul(*length as u32)
                    .ok_or(TypeError::ArithmeticOverflow)?;
                if bits > MAX_TYPE_BITS {
                    return Err(TypeError::TooLarge {
                        bits,
                        max_bits: MAX_TYPE_BITS,
                    });
                }
                Ok(bits)
            }
            Self::Struct { name, fields } => {
                if name.trim().is_empty() {
                    return Err(TypeError::EmptyTypeName);
                }
                if fields.is_empty() {
                    return Err(TypeError::EmptyStruct);
                }
                if fields.len() > MAX_STRUCT_FIELDS {
                    return Err(TypeError::TooManyFields {
                        count: fields.len(),
                        max: MAX_STRUCT_FIELDS,
                    });
                }
                let mut total: u32 = 0;
                for (index, field) in fields.iter().enumerate() {
                    if field.name.trim().is_empty() {
                        return Err(TypeError::EmptyFieldName);
                    }
                    if fields[..index]
                        .iter()
                        .any(|other| other.name.eq_ignore_ascii_case(&field.name))
                    {
                        return Err(TypeError::DuplicateField(field.name.clone()));
                    }
                    let field_bits = field.data_type.raw_bits(depth + 1)?;
                    total = total
                        .checked_add(field_bits)
                        .ok_or(TypeError::ArithmeticOverflow)?;
                    if total > MAX_TYPE_BITS {
                        return Err(TypeError::TooLarge {
                            bits: total,
                            max_bits: MAX_TYPE_BITS,
                        });
                    }
                }
                Ok(total)
            }
            Self::Enum {
                name,
                base,
                variants,
            } => {
                if name.trim().is_empty() {
                    return Err(TypeError::EmptyTypeName);
                }
                if variants.is_empty() {
                    return Err(TypeError::EmptyEnum);
                }
                if variants.len() > MAX_ENUM_VARIANTS {
                    return Err(TypeError::TooManyVariants {
                        count: variants.len(),
                        max: MAX_ENUM_VARIANTS,
                    });
                }
                let Some((min, max)) = base.integer_range() else {
                    return Err(TypeError::EnumBaseNotInteger(*base));
                };
                for (index, variant) in variants.iter().enumerate() {
                    if variant.name.trim().is_empty() {
                        return Err(TypeError::EmptyEnumVariantName);
                    }
                    if variants[..index]
                        .iter()
                        .any(|other| other.name.eq_ignore_ascii_case(&variant.name))
                    {
                        return Err(TypeError::DuplicateEnumVariant(variant.name.clone()));
                    }
                    if variants[..index]
                        .iter()
                        .any(|other| other.value == variant.value)
                    {
                        return Err(TypeError::DuplicateEnumValue(variant.value));
                    }
                    let value = variant.value as i128;
                    if value < min || value > max {
                        return Err(TypeError::EnumValueOutOfRange {
                            value: variant.value,
                            base: *base,
                        });
                    }
                }
                Ok(base.bits() as u32)
            }
            Self::Text { max_len } => {
                if *max_len == 0 {
                    return Err(TypeError::EmptyText);
                }
                let bits = ((*max_len as u32) + 1)
                    .checked_mul(8)
                    .ok_or(TypeError::ArithmeticOverflow)?;
                if bits > MAX_TYPE_BITS {
                    let max_allowed = ((MAX_TYPE_BITS / 8).saturating_sub(1)) as usize;
                    return Err(TypeError::TextTooLong {
                        length: *max_len as usize,
                        max: max_allowed,
                    });
                }
                Ok(bits)
            }
        }
    }
}
