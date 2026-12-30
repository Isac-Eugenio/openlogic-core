use crate::model::{FunctionId, RungId, TagId};

/// Erro de manipulação do modelo (adição/edição estrutural).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelError {
    DuplicateTag(TagId),
    DuplicateRung(RungId),
    DuplicateFunction(FunctionId),
    /// ID de parâmetro/local já usado na mesma função (ou colidindo com parâmetro/local).
    DuplicateSymbol(TagId),
}
