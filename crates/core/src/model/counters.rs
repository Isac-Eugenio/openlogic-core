//! Índices dos pinos dos contadores IEC 61131-3 em `Element.args`.
//!
//! Todos os pinos são passados em sequência em `Element.args`; os pinos de
//! saída (`Q`, `QU`, `QD`, `CV`) precisam ser variáveis (`Operand::Tag`).

/// `CTU`: `args = [CU, R, PV, Q, CV]`.
pub const CTU_CU: usize = 0;
pub const CTU_R: usize = 1;
pub const CTU_PV: usize = 2;
pub const CTU_Q: usize = 3;
pub const CTU_CV: usize = 4;
pub const CTU_ARGS: usize = 5;

/// `CTD`: `args = [CD, LD, PV, Q, CV]`.
pub const CTD_CD: usize = 0;
pub const CTD_LD: usize = 1;
pub const CTD_PV: usize = 2;
pub const CTD_Q: usize = 3;
pub const CTD_CV: usize = 4;
pub const CTD_ARGS: usize = 5;

/// `CTUD`: `args = [CU, CD, R, LD, PV, QU, QD, CV]`.
pub const CTUD_CU: usize = 0;
pub const CTUD_CD: usize = 1;
pub const CTUD_R: usize = 2;
pub const CTUD_LD: usize = 3;
pub const CTUD_PV: usize = 4;
pub const CTUD_QU: usize = 5;
pub const CTUD_QD: usize = 6;
pub const CTUD_CV: usize = 7;
pub const CTUD_ARGS: usize = 8;
