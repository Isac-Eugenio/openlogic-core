//! Construção do comando `esp-generate` a partir do `TargetSetup` do core.
//!
//! A geração do comando é `no_std` (testável no desktop e no core). A execução
//! fica no lado host (`openlogic-transport::esp_generate::run`), passando argv direto
//! ao processo — sem concatenar numa linha de shell.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use openlogic_protocol::{TargetError, TargetSetup};

pub const BIN: &str = "esp-generate";

/// Nome de projeto aceito pelo `esp-generate` (identificador de crate Rust).
pub fn valid_project_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Monta o argv completo, validando chip, módulo, opções e dependências.
pub fn args(
    setup: &TargetSetup,
    project_name: &str,
    output_dir: &str,
) -> Result<Vec<String>, TargetError> {
    if !valid_project_name(project_name) {
        return Err(TargetError::InvalidProjectName);
    }
    let setup = setup.normalized()?;

    let mut out = Vec::new();
    out.push(String::from("--headless"));
    out.push(String::from("--skip-update-check"));

    out.push(String::from("-o"));
    out.push(String::from(setup.chip.as_str()));

    if !setup.module.is_empty() {
        out.push(String::from("-o"));
        out.push(String::from(setup.module.as_str()));
    }

    for option in &setup.options {
        out.push(String::from("-o"));
        out.push(String::from(option.as_str()));
    }

    // `-O` precisa ser um diretório existente; o projeto é criado em `<dir>/<name>`.
    out.push(String::from("-O"));
    out.push(String::from(output_dir));
    out.push(String::from(project_name));
    Ok(out)
}

/// Versão em texto para log/UI. Para executar, use `args()` com `std::process::Command`.
pub fn command_string(
    setup: &TargetSetup,
    project_name: &str,
    output_dir: &str,
) -> Result<String, TargetError> {
    let argv = args(setup, project_name, output_dir)?;
    Ok(format!("{} {}", BIN, argv.join(" ")))
}
