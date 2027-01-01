//! Índices dos pinos dos temporizadores IEC 61131-3 em `Element.args`.
//!
//! `TON`, `TOF` e `TP` compartilham a mesma pinagem:
//! `args = [IN, PT, Q, ET]`.

pub const TIMER_IN: usize = 0;
pub const TIMER_PT: usize = 1;
pub const TIMER_Q: usize = 2;
pub const TIMER_ET: usize = 3;
pub const TIMER_ARGS: usize = 4;
