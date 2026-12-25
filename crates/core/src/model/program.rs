use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::model::{Element, RungId, Tag, TagId, TargetSetup};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    pub id: RungId,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// Alvo ESP32 e periféricos do `setup`, usados para gerar o projeto via `esp-generate`.
    pub target: TargetSetup,
    pub tags: Vec<Tag>,
    pub rungs: Vec<Rung>,
}

impl Program {
    pub fn tag(&self, id: TagId) -> Option<&Tag> {
        self.tags.iter().find(|tag| tag.id == id)
    }

    pub fn tag_mut(&mut self, id: TagId) -> Option<&mut Tag> {
        self.tags.iter_mut().find(|tag| tag.id == id)
    }
}
