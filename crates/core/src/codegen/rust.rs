//! Geração de um único arquivo Rust a partir do IR:
//! `mod setup` (variáveis/bindings) + `mod main` (ciclo de scan).

use alloc::format;
use alloc::string::String;

use crate::ir::IrProgram;
use crate::model::{Binding, PinDirection, PinPull};

pub fn generate_rust(ir: &IrProgram) -> String {
    let mut out = String::from("// Gerado pelo openlogic-core a partir do IR.\n");
    out.push_str("// Não editar à mão: regenerate a partir do projeto.\n");
    out.push_str(&format!(
        "// Alvo: {}{}\n\n",
        ir.target.chip.as_str(),
        if ir.target.module.is_empty() {
            String::new()
        } else {
            format!(" ({})", ir.target.module.as_str())
        }
    ));

    out.push_str("pub mod setup {\n");
    out.push_str("    use openlogic_protocol::wire::{GpioConfig, PinDirection, PinPull};\n\n");
    out.push_str(&format!(
        "    pub const TAG_COUNT: usize = {};\n",
        ir.tags.len()
    ));
    out.push_str("    /// Configurações de GPIO geradas a partir dos bindings das tags.\n");
    out.push_str("    pub const GPIO: &[(u32, GpioConfig)] = &[\n");
    for tag in &ir.tags {
        if let Some(Binding::Gpio(cfg)) = tag.binding {
            out.push_str(&format!(
                "        ({}, GpioConfig {{ pin: {}, direction: {}, pull: {} }}),\n",
                tag.id,
                cfg.pin,
                direction_expr(cfg.direction),
                pull_expr(cfg.pull),
            ));
        }
    }
    out.push_str("    ];\n");
    out.push_str("}\n\n");

    out.push_str("pub mod main {\n");
    out.push_str("    use openlogic_core::runtime::ScanCycle;\n\n");
    out.push_str(&format!(
        "    pub type Rt = ScanCycle<{}>;\n\n",
        ir.tags.len().max(1)
    ));
    out.push_str("    /// Um ciclo de scan: mailbox -> input image -> rungs -> output image.\n");
    out.push_str("    pub fn run(rt: &mut Rt, io: &mut impl openlogic_core::runtime::GpioIo) {\n");
    out.push_str("        // TODO: emitir as instruções dos rungs do IR aqui.\n");
    out.push_str("        let _ = rt.run_once(io);\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

fn direction_expr(direction: PinDirection) -> &'static str {
    match direction {
        PinDirection::Input => "PinDirection::Input",
        PinDirection::Output => "PinDirection::Output",
    }
}

fn pull_expr(pull: PinPull) -> &'static str {
    match pull {
        PinPull::None => "PinPull::None",
        PinPull::Up => "PinPull::Up",
        PinPull::Down => "PinPull::Down",
    }
}
