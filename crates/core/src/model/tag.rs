use alloc::string::String;

use serde::{Deserialize, Serialize};

use crate::model::{Binding, DataType, GpioConfig, TagId, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagError {
    TypeMismatch { expected: DataType, got: DataType },
}

/// Variável/tag do CLP: dado tipado com identidade estável e binding opcional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    pub id: TagId,
    pub name: String,
    pub data_type: DataType,
    pub value: Value,
    pub binding: Option<Binding>,
}

impl Tag {
    pub fn new(id: TagId, name: impl Into<String>, value: Value) -> Self {
        Self {
            id,
            name: name.into(),
            data_type: value.data_type(),
            value,
            binding: None,
        }
    }

    pub fn with_binding(mut self, binding: Binding) -> Self {
        self.binding = Some(binding);
        self
    }

    pub fn gpio(id: TagId, name: impl Into<String>, config: GpioConfig) -> Self {
        Self::new(id, name, Value::Bool(false))
            .with_binding(Binding::Gpio(config))
    }

    pub fn set_value(&mut self, value: Value) -> Result<(), TagError> {
        if value.data_type() != self.data_type {
            return Err(TagError::TypeMismatch {
                expected: self.data_type,
                got: value.data_type(),
            });
        }
        self.value = value;
        Ok(())
    }
}
