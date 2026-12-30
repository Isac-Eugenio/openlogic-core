//! Configuração de alvo do `setup`: chip, módulo/placa e periféricos fora do default.
//!
//! Os nomes de chip, módulo e opções são idênticos aos aceitos por
//! `esp-generate -o <OPTION>` (ver `esp-generate list-options`).

use heapless::{String, Vec};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EspChip {
    Esp32 = 0,
    Esp32c2 = 1,
    Esp32c3 = 2,
    Esp32c5 = 3,
    Esp32c6 = 4,
    Esp32c61 = 5,
    Esp32h2 = 6,
    Esp32s2 = 7,
    Esp32s3 = 8,
    Esp32s31 = 9,
    Esp32p4 = 10,
}

impl EspChip {
    pub const fn as_str(self) -> &'static str {
        match self {
            EspChip::Esp32 => "esp32",
            EspChip::Esp32c2 => "esp32c2",
            EspChip::Esp32c3 => "esp32c3",
            EspChip::Esp32c5 => "esp32c5",
            EspChip::Esp32c6 => "esp32c6",
            EspChip::Esp32c61 => "esp32c61",
            EspChip::Esp32h2 => "esp32h2",
            EspChip::Esp32s2 => "esp32s2",
            EspChip::Esp32s3 => "esp32s3",
            EspChip::Esp32s31 => "esp32s31",
            EspChip::Esp32p4 => "esp32p4",
        }
    }

    pub const fn supports_wifi(self) -> bool {
        !matches!(self, EspChip::Esp32h2 | EspChip::Esp32p4)
    }

    pub const fn supports_ble(self) -> bool {
        !matches!(
            self,
            EspChip::Esp32s2 | EspChip::Esp32s31 | EspChip::Esp32p4
        )
    }

    pub const fn supports_wokwi(self) -> bool {
        !matches!(
            self,
            EspChip::Esp32c2
                | EspChip::Esp32c5
                | EspChip::Esp32c61
                | EspChip::Esp32s31
                | EspChip::Esp32p4
        )
    }
}

/// Opções extras do `esp-generate` (fora do template mínimo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EspOption {
    UnstableHal,
    Alloc,
    Wifi,
    BleTrouble,
    Embassy,
    Defmt,
    Log,
    EspBacktrace,
    PanicRttTarget,
    StackSmashingProtection,
    ProbeRs,
    Wokwi,
}

impl EspOption {
    pub const fn as_str(self) -> &'static str {
        match self {
            EspOption::UnstableHal => "unstable-hal",
            EspOption::Alloc => "alloc",
            EspOption::Wifi => "wifi",
            EspOption::BleTrouble => "ble-trouble",
            EspOption::Embassy => "embassy",
            EspOption::Defmt => "defmt",
            EspOption::Log => "log",
            EspOption::EspBacktrace => "esp-backtrace",
            EspOption::PanicRttTarget => "panic-rtt-target",
            EspOption::StackSmashingProtection => "stack-smashing-protection",
            EspOption::ProbeRs => "probe-rs",
            EspOption::Wokwi => "wokwi",
        }
    }
}

/// Módulos (placas) aceitos por `esp-generate`, com o chip correspondente.
pub const MODULES: &[(&str, EspChip)] = &[
    ("esp32-wroom-32e", EspChip::Esp32),
    ("esp32-wrover-e", EspChip::Esp32),
    ("esp32-mini-1", EspChip::Esp32),
    ("esp32-pico-mini-01", EspChip::Esp32),
    ("esp32-pico-v3-zero", EspChip::Esp32),
    ("esp32-wroom-32d", EspChip::Esp32),
    ("esp32-wroom-32", EspChip::Esp32),
    ("esp32-wrover-b", EspChip::Esp32),
    ("esp32-wroom-da", EspChip::Esp32),
    ("esp32-du1906", EspChip::Esp32),
    ("esp32c2-mini-1", EspChip::Esp32c2),
    ("esp32c2-wroom", EspChip::Esp32c2),
    ("esp32c3-mini-1", EspChip::Esp32c3),
    ("esp32c3-wroom-02", EspChip::Esp32c3),
    ("esp32c3-wroom-03", EspChip::Esp32c3),
    ("esp32c5-wroom-1", EspChip::Esp32c5),
    ("esp32c5-wroom-1-psram", EspChip::Esp32c5),
    ("esp32c5-mini-1", EspChip::Esp32c5),
    ("esp32c5-mini-1-psram", EspChip::Esp32c5),
    ("esp32c6-mini-1", EspChip::Esp32c6),
    ("esp32c6-wroom-1", EspChip::Esp32c6),
    ("esp32c61-wroom-1", EspChip::Esp32c61),
    ("esp32c61-mini-1", EspChip::Esp32c61),
    ("esp32h2-mini-1", EspChip::Esp32h2),
    ("esp32h2-wroom-02c", EspChip::Esp32h2),
    ("esp32s2-mini-2", EspChip::Esp32s2),
    ("esp32s2-mini-2-psram", EspChip::Esp32s2),
    ("esp32s2-solo-2", EspChip::Esp32s2),
    ("esp32s2-solo-2-psram", EspChip::Esp32s2),
    ("esp32s2-mini-1", EspChip::Esp32s2),
    ("esp32s2-mini-1-psram", EspChip::Esp32s2),
    ("esp32s2-solo", EspChip::Esp32s2),
    ("esp32s2-solo-psram", EspChip::Esp32s2),
    ("esp32s2-wrover", EspChip::Esp32s2),
    ("esp32s2-wroom", EspChip::Esp32s2),
    ("esp32s3-wroom-1", EspChip::Esp32s3),
    ("esp32s3-wroom-1-psram", EspChip::Esp32s3),
    ("esp32s3-wroom-1-octal-psram", EspChip::Esp32s3),
    ("esp32s3-wroom-2", EspChip::Esp32s3),
    ("esp32s3-mini-1", EspChip::Esp32s3),
    ("esp32s3-mini-1-psram", EspChip::Esp32s3),
    ("esp32s31-wroom-1", EspChip::Esp32s31),
    ("esp32s31-wroom-1u", EspChip::Esp32s31),
    ("esp32s31-wroom-3", EspChip::Esp32s31),
    ("esp32s31-wroom-3u", EspChip::Esp32s31),
];

pub fn chip_for_module(module: &str) -> Option<EspChip> {
    MODULES
        .iter()
        .find(|(name, _)| *name == module)
        .map(|(_, chip)| *chip)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetError {
    UnknownModule,
    ModuleChipMismatch,
    UnsupportedOption,
    ConflictingOptions(EspOption, EspOption),
    TooManyOptions,
    InvalidProjectName,
}

/// Informação essencial do setup, viajando no IR até o firmware/host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSetup {
    pub chip: EspChip,
    /// Nome do módulo/placa, ou vazio para usar só o chip.
    pub module: String<32>,
    pub options: Vec<EspOption, 16>,
}

impl Default for TargetSetup {
    fn default() -> Self {
        Self {
            chip: EspChip::Esp32c3,
            module: String::new(),
            options: Vec::new(),
        }
    }
}

impl TargetSetup {
    pub fn new(chip: EspChip) -> Self {
        Self {
            chip,
            ..Self::default()
        }
    }

    pub fn with_module(mut self, module: &str) -> Result<Self, TargetError> {
        self.module = String::try_from(module).map_err(|_| TargetError::UnknownModule)?;
        Ok(self)
    }

    pub fn with_option(mut self, option: EspOption) -> Result<Self, TargetError> {
        self.options
            .push(option)
            .map_err(|_| TargetError::TooManyOptions)?;
        Ok(self)
    }

    pub fn has(&self, option: EspOption) -> bool {
        self.options.contains(&option)
    }

    /// Valida e completa as dependências implícitas do `esp-generate`
    /// (ex.: `wifi` exige `alloc`, `unstable-hal` e `embassy`).
    pub fn normalized(&self) -> Result<Self, TargetError> {
        let mut out = self.clone();

        if !out.module.is_empty() {
            let module_chip =
                chip_for_module(out.module.as_str()).ok_or(TargetError::UnknownModule)?;
            if module_chip != out.chip {
                return Err(TargetError::ModuleChipMismatch);
            }
        }

        if out.has(EspOption::Wifi) && !out.chip.supports_wifi() {
            return Err(TargetError::UnsupportedOption);
        }
        if out.has(EspOption::BleTrouble) && !out.chip.supports_ble() {
            return Err(TargetError::UnsupportedOption);
        }
        if out.has(EspOption::Wokwi) && !out.chip.supports_wokwi() {
            return Err(TargetError::UnsupportedOption);
        }

        if out.has(EspOption::Defmt) && out.has(EspOption::Log) {
            return Err(TargetError::ConflictingOptions(
                EspOption::Defmt,
                EspOption::Log,
            ));
        }
        if out.has(EspOption::EspBacktrace) && out.has(EspOption::PanicRttTarget) {
            return Err(TargetError::ConflictingOptions(
                EspOption::EspBacktrace,
                EspOption::PanicRttTarget,
            ));
        }
        if out.has(EspOption::ProbeRs)
            && (out.has(EspOption::Log) || out.has(EspOption::EspBacktrace))
        {
            return Err(TargetError::ConflictingOptions(
                EspOption::ProbeRs,
                EspOption::Log,
            ));
        }

        // Ordem determinística no comando gerado.
        let order = [
            EspOption::UnstableHal,
            EspOption::Alloc,
            EspOption::Embassy,
            EspOption::Wifi,
            EspOption::BleTrouble,
            EspOption::StackSmashingProtection,
            EspOption::ProbeRs,
            EspOption::Defmt,
            EspOption::Log,
            EspOption::EspBacktrace,
            EspOption::PanicRttTarget,
            EspOption::Wokwi,
        ];
        let mut sorted: Vec<EspOption, 16> = Vec::new();
        // Dependências implícitas do `esp-generate` + `alloc` (exigido pelo openlogic-core).
        let mut effective = out.options.clone();
        let mut add = |opt: EspOption| -> Result<(), TargetError> {
            if !effective.contains(&opt) {
                effective
                    .push(opt)
                    .map_err(|_| TargetError::TooManyOptions)?;
            }
            Ok(())
        };

        if out.has(EspOption::Wifi)
            || out.has(EspOption::BleTrouble)
            || out.has(EspOption::Embassy)
        {
            add(EspOption::UnstableHal)?;
        }
        if out.has(EspOption::Wifi) || out.has(EspOption::BleTrouble) {
            add(EspOption::Embassy)?;
        }
        add(EspOption::Alloc)?;

        for opt in order {
            if effective.contains(&opt) {
                let _ = sorted.push(opt);
            }
        }
        out.options = sorted;
        Ok(out)
    }
}
