use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::{
    Element, Function, FunctionId, ModelError, RungId, Tag, TagId, TargetSetup,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    pub id: RungId,
    pub elements: Vec<Element>,
}

impl Rung {
    pub fn new(id: RungId) -> Self {
        Self {
            id,
            elements: Vec::new(),
        }
    }

    pub fn with_elements(id: RungId, elements: Vec<Element>) -> Self {
        Self { id, elements }
    }

    pub fn id(&self) -> RungId {
        self.id
    }

    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    pub fn elements_mut(&mut self) -> &mut Vec<Element> {
        &mut self.elements
    }

    pub fn element(&self, index: usize) -> Option<&Element> {
        self.elements.get(index)
    }

    pub fn element_mut(&mut self, index: usize) -> Option<&mut Element> {
        self.elements.get_mut(index)
    }

    pub fn add_element(&mut self, element: Element) {
        self.elements.push(element);
    }

    pub fn set_elements(&mut self, elements: Vec<Element>) {
        self.elements = elements;
    }

    pub fn edit_element<F: FnOnce(&mut Element)>(&mut self, index: usize, edit: F) -> bool {
        match self.elements.get_mut(index) {
            Some(element) => {
                edit(element);
                true
            }
            None => false,
        }
    }

    pub fn remove_element(&mut self, index: usize) -> Option<Element> {
        if index >= self.elements.len() {
            return None;
        }
        Some(self.elements.remove(index))
    }

    pub fn delete_element(&mut self, index: usize) -> Option<Element> {
        self.remove_element(index)
    }

    pub fn clear(&mut self) {
        self.elements.clear();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// Alvo ESP32 e periféricos do `setup`, usados para gerar o projeto via `esp-generate`.
    pub target: TargetSetup,
    /// Tags globais; únicas que podem ter binding físico (GPIO etc.).
    pub tags: Vec<Tag>,
    /// Funções chamadas pela main ou por outras funções.
    #[serde(default)]
    pub functions: Vec<Function>,
    /// Rungs da main (scan cíclico).
    pub rungs: Vec<Rung>,
}

impl Program {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_target(target: TargetSetup) -> Self {
        Self {
            target,
            ..Self::default()
        }
    }

    pub fn target(&self) -> &TargetSetup {
        &self.target
    }

    pub fn target_mut(&mut self) -> &mut TargetSetup {
        &mut self.target
    }

    pub fn set_target(&mut self, target: TargetSetup) {
        self.target = target;
    }

    pub fn tags(&self) -> &[Tag] {
        &self.tags
    }

    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    pub fn rungs(&self) -> &[Rung] {
        &self.rungs
    }

    // ---- tags globais ----

    pub fn tag(&self, id: TagId) -> Option<&Tag> {
        self.tags.iter().find(|tag| tag.id == id)
    }

    pub fn tag_mut(&mut self, id: TagId) -> Option<&mut Tag> {
        self.tags.iter_mut().find(|tag| tag.id == id)
    }

    pub fn tag_by_name(&self, name: &str) -> Option<&Tag> {
        self.tags.iter().find(|tag| tag.name == name)
    }

    pub fn tag_by_name_mut(&mut self, name: &str) -> Option<&mut Tag> {
        self.tags.iter_mut().find(|tag| tag.name == name)
    }

    pub fn add_tag(&mut self, tag: Tag) -> Result<(), ModelError> {
        if self.tag(tag.id).is_some() {
            return Err(ModelError::DuplicateTag(tag.id));
        }
        self.tags.push(tag);
        Ok(())
    }

    pub fn edit_tag<F: FnOnce(&mut Tag)>(&mut self, id: TagId, edit: F) -> bool {
        match self.tag_mut(id) {
            Some(tag) => {
                edit(tag);
                true
            }
            None => false,
        }
    }

    pub fn remove_tag(&mut self, id: TagId) -> Option<Tag> {
        let index = self.tags.iter().position(|tag| tag.id == id)?;
        Some(self.tags.remove(index))
    }

    pub fn delete_tag(&mut self, id: TagId) -> Option<Tag> {
        self.remove_tag(id)
    }

    // ---- funções ----

    pub fn function(&self, id: FunctionId) -> Option<&Function> {
        self.functions.iter().find(|function| function.id == id)
    }

    pub fn function_mut(&mut self, id: FunctionId) -> Option<&mut Function> {
        self.functions.iter_mut().find(|function| function.id == id)
    }

    pub fn function_by_name(&self, name: &str) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.name == name)
    }

    pub fn function_by_name_mut(&mut self, name: &str) -> Option<&mut Function> {
        self.functions
            .iter_mut()
            .find(|function| function.name == name)
    }

    pub fn add_function(&mut self, function: Function) -> Result<(), ModelError> {
        if self.function(function.id).is_some() {
            return Err(ModelError::DuplicateFunction(function.id));
        }
        self.functions.push(function);
        Ok(())
    }

    pub fn edit_function<F: FnOnce(&mut Function)>(
        &mut self,
        id: FunctionId,
        edit: F,
    ) -> bool {
        match self.function_mut(id) {
            Some(function) => {
                edit(function);
                true
            }
            None => false,
        }
    }

    pub fn remove_function(&mut self, id: FunctionId) -> Option<Function> {
        let index = self
            .functions
            .iter()
            .position(|function| function.id == id)?;
        Some(self.functions.remove(index))
    }

    pub fn delete_function(&mut self, id: FunctionId) -> Option<Function> {
        self.remove_function(id)
    }

    // ---- rungs da main ----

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
