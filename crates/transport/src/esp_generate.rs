//! Execução do `esp-generate` no host a partir do `TargetSetup` do core.
//!
//! Passa os argumentos diretamente ao processo (argv), sem shell — evita
//! injeção e não depende de concatenação manual de comando.

use std::path::Path;
use std::process::{Command, ExitStatus, Output};

use openlogic_core::codegen::esp_generate;
use openlogic_protocol::{TargetError, TargetSetup};

#[derive(Debug)]
pub enum RunError {
    Target(TargetError),
    Io(std::io::Error),
    Failed { status: ExitStatus, stderr: String },
}

impl From<TargetError> for RunError {
    fn from(err: TargetError) -> Self {
        RunError::Target(err)
    }
}

impl From<std::io::Error> for RunError {
    fn from(err: std::io::Error) -> Self {
        RunError::Io(err)
    }
}

/// Cria `<output_dir>/<project_name>` via `esp-generate --headless`.
/// `output_dir` precisa existir (é o diretório pai do projeto).
pub fn run(
    setup: &TargetSetup,
    project_name: &str,
    output_dir: &Path,
) -> Result<Output, RunError> {
    let dir = output_dir.to_string_lossy();
    let argv = esp_generate::args(setup, project_name, &dir)?;
    let output = Command::new(esp_generate::BIN).args(argv).output()?;
    if !output.status.success() {
        return Err(RunError::Failed {
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(output)
}
