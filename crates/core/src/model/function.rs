use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::{
    DataType, Element, FunctionId, ModelError, Rung, RungId, TagId, Value,
};

/// Parâmetro de uma função: recebe um valor por cópia no momento do `CALL`.
///
/// Não possui `Binding`: periféricos (GPIO etc.) são sempre tags globais.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub id: TagId,
    pub name: String,
    pub data_type: DataType,
}

impl Default for Param {
    fn default() -> Self {
        Self::new(0, "", DataType::Bool)
    }
}

impl Param {
    pub fn new(id: TagId, name: impl Into<String>, data_type: DataType) -> Self {
        Self {
            id,
            name: name.into(),
            data_type,
        }
    }

    pub fn id(&self) -> TagId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn data_type(&self) -> DataType {
        self.data_type
    }

    pub fn set_data_type(&mut self, data_type: DataType) {
        self.data_type = data_type;
    }
}

/// Variável local temporária: nasce com `value` a cada chamada da função
/// e desaparece ao retornar. Não pode ter binding de periférico.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Local {
    pub id: TagId,
    pub name: String,
    pub value: Value,
}

impl Default for Local {
    fn default() -> Self {
        Self::new(0, "", Value::Bool(false))
    }
}

impl Local {
    pub fn new(id: TagId, name: impl Into<String>, value: Value) -> Self {
        Self {
            id,
            name: name.into(),
            value,
        }
    }

    pub fn id(&self) -> TagId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn value(&self) -> Value {
        self.value
    }

    pub fn set_value(&mut self, value: Value) {
        self.value = value;
    }

    pub fn data_type(&self) -> DataType {
        self.value.data_type()
    }
}

/// Função do projeto: bloco ladder executado sob demanda por um `CALL`.
///
/// Locais e parâmetros são temporários por chamada (sem estado persistente).
/// `return_type == None` indica função sem valor de retorno; mesmo com tipo
/// declarado, se nenhum `RETURN` for atingido em runtime o retorno é `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub id: FunctionId,
    pub name: String,
    pub return_type: Option<DataType>,
    pub params: Vec<Param>,
    pub locals: Vec<Local>,
    pub rungs: Vec<Rung>,
}

impl Function {
    pub fn new(id: FunctionId, name: impl Into<String>, return_type: Option<DataType>) -> Self {
        Self {
            id,
            name: name.into(),
            return_type,
            params: Vec::new(),
            locals: Vec::new(),
            rungs: Vec::new(),
        }
    }

    pub fn with_params(mut self, params: Vec<Param>) -> Self {
        self.params = params;
        self
    }

    pub fn with_locals(mut self, locals: Vec<Local>) -> Self {
        self.locals = locals;
        self
    }

    pub fn with_rungs(mut self, rungs: Vec<Rung>) -> Self {
        self.rungs = rungs;
        self
    }

    pub fn id(&self) -> FunctionId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn return_type(&self) -> Option<DataType> {
        self.return_type
    }

    pub fn set_return_type(&mut self, return_type: Option<DataType>) {
        self.return_type = return_type;
    }

    pub fn is_void(&self) -> bool {
        self.return_type.is_none()
    }

    // ---- parâmetros ----

    pub fn params(&self) -> &[Param] {
        &self.params
    }

    pub fn param(&self, id: TagId) -> Option<&Param> {
        self.params.iter().find(|param| param.id == id)
    }

    pub fn param_mut(&mut self, id: TagId) -> Option<&mut Param> {
        self.params.iter_mut().find(|param| param.id == id)
    }

    pub fn param_by_name(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|param| param.name == name)
    }

    pub fn param_by_name_mut(&mut self, name: &str) -> Option<&mut Param> {
        self.params.iter_mut().find(|param| param.name == name)
    }

    pub fn add_param(&mut self, param: Param) -> Result<(), ModelError> {
        if self.param(param.id).is_some() || self.local(param.id).is_some() {
            return Err(ModelError::DuplicateSymbol(param.id));
        }
        self.params.push(param);
        Ok(())
    }

    pub fn edit_param<F: FnOnce(&mut Param)>(&mut self, id: TagId, edit: F) -> bool {
        match self.param_mut(id) {
            Some(param) => {
                edit(param);
                true
            }
            None => false,
        }
    }

    pub fn remove_param(&mut self, id: TagId) -> Option<Param> {
        let index = self.params.iter().position(|param| param.id == id)?;
        Some(self.params.remove(index))
    }

    pub fn delete_param(&mut self, id: TagId) -> Option<Param> {
        self.remove_param(id)
    }

    // ---- locais ----

    pub fn locals(&self) -> &[Local] {
        &self.locals
    }

    pub fn local(&self, id: TagId) -> Option<&Local> {
        self.locals.iter().find(|local| local.id == id)
    }

    pub fn local_mut(&mut self, id: TagId) -> Option<&mut Local> {
        self.locals.iter_mut().find(|local| local.id == id)
    }

    pub fn local_by_name(&self, name: &str) -> Option<&Local> {
        self.locals.iter().find(|local| local.name == name)
    }

    pub fn local_by_name_mut(&mut self, name: &str) -> Option<&mut Local> {
        self.locals.iter_mut().find(|local| local.name == name)
    }

    pub fn add_local(&mut self, local: Local) -> Result<(), ModelError> {
        if self.local(local.id).is_some() || self.param(local.id).is_some() {
            return Err(ModelError::DuplicateSymbol(local.id));
        }
        self.locals.push(local);
        Ok(())
    }

    pub fn edit_local<F: FnOnce(&mut Local)>(&mut self, id: TagId, edit: F) -> bool {
        match self.local_mut(id) {
            Some(local) => {
                edit(local);
                true
            }
            None => false,
        }
    }

    pub fn remove_local(&mut self, id: TagId) -> Option<Local> {
        let index = self.locals.iter().position(|local| local.id == id)?;
        Some(self.locals.remove(index))
    }

    pub fn delete_local(&mut self, id: TagId) -> Option<Local> {
        self.remove_local(id)
    }

    // ---- rungs ----

    pub fn rungs(&self) -> &[Rung] {
        &self.rungs
    }

    pub fn rung(&self, id: RungId) -> Option<&Rung> {
        self.rungs.iter().find(|rung| rung.id == id)
    }

    pub fn rung_mut(&mut self, id: RungId) -> Option<&mut Rung> {
        self.rungs.iter_mut().find(|rung| rung.id == id)
    }

    pub fn add_rung(&mut self, rung: Rung) -> Result<(), ModelError> {
        if self.rung(rung.id).is_some() {
            return Err(ModelError::DuplicateRung(rung.id));
        }
        self.rungs.push(rung);
        Ok(())
    }

    pub fn edit_rung<F: FnOnce(&mut Rung)>(&mut self, id: RungId, edit: F) -> bool {
        match self.rung_mut(id) {
            Some(rung) => {
                edit(rung);
                true
            }
            None => false,
        }
    }

    pub fn set_rung_elements(&mut self, id: RungId, elements: Vec<Element>) -> bool {
        match self.rung_mut(id) {
            Some(rung) => {
                rung.elements = elements;
                true
            }
            None => false,
        }
    }

    pub fn remove_rung(&mut self, id: RungId) -> Option<Rung> {
        let index = self.rungs.iter().position(|rung| rung.id == id)?;
        Some(self.rungs.remove(index))
    }

    pub fn delete_rung(&mut self, id: RungId) -> Option<Rung> {
        self.remove_rung(id)
    }
}
