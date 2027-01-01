//! Ciclo de scan completo com *process image* de GPIO.
//!
//! Fases: mailbox → input image → rungs → output image → publicação (seqlock).
//! Os pinos são possuídos exclusivamente pelo `GpioIo`, sem `Mutex`.

use crate::ir::IrProgram;
use crate::model::{Binding, GpioConfig, PinDirection, Value};
use crate::runtime::{Mailbox, SharedTags, TagBackend, TagError, Vm, VmError};

/// Pinos físicos pertencem ao setup/scan: ownership única, sem lock.
pub trait GpioIo {
    fn read(&self, cfg: GpioConfig) -> bool;
    fn write(&mut self, cfg: GpioConfig, level: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    Tag(TagError),
    Vm(VmError),
}

impl From<TagError> for ScanError {
    fn from(err: TagError) -> Self {
        ScanError::Tag(err)
    }
}

impl From<VmError> for ScanError {
    fn from(err: VmError) -> Self {
        ScanError::Vm(err)
    }
}

pub struct ScanCycle<const N: usize, const M: usize = N> {
    pub vm: Vm,
    pub tags: SharedTags<N>,
    pub mailbox: Mailbox<M>,
}

impl<const N: usize, const M: usize> ScanCycle<N, M> {
    pub fn new(ir: IrProgram) -> Result<Self, TagError> {
        let tags = SharedTags::from_wire(&ir.tags)?;
        Ok(Self {
            vm: Vm::new(ir),
            tags,
            mailbox: Mailbox::new(),
        })
    }

    /// Um ciclo determinístico. `begin_scan`/`end_scan` envolvem o ciclo inteiro,
    /// então `consistent_snapshot()` sempre vê um estado coerente de entradas e saídas.
    pub fn run_once<IO: GpioIo>(&mut self, io: &mut IO) -> Result<(), ScanError> {
        self.run_once_with_dt(io, 0)
    }

    /// Um ciclo determinístico informando o intervalo `dt_ms` desde o scan anterior
    /// (usado por temporizadores TON/TOF/TP).
    pub fn run_once_with_dt<IO: GpioIo>(
        &mut self,
        io: &mut IO,
        dt_ms: u32,
    ) -> Result<(), ScanError> {
        self.tags.begin_scan();
        let result = self.cycle_body(io, dt_ms);
        self.tags.end_scan();
        result
    }

    fn cycle_body<IO: GpioIo>(
        &mut self,
        io: &mut IO,
        dt_ms: u32,
    ) -> Result<(), ScanError> {
        // 1. Escritas externas pendentes (SetTag).
        self.mailbox.drain_into(&self.tags)?;

        // 2. Input image: ler entradas físicas para os tags.
        self.tags.for_each_binding(&mut |id, binding| {
            let Binding::Gpio(cfg) = binding;
            if cfg.direction == PinDirection::Input {
                let level = io.read(cfg);
                let _ = self.tags.set(id, Value::Bool(level));
            }
        });

        // 3. Avaliar os rungs em ordem.
        self.vm.eval_rungs_with_dt(&self.tags, dt_ms)?;

        // 4. Output image: aplicar saídas a partir dos tags.
        self.tags.for_each_binding(&mut |id, binding| {
            let Binding::Gpio(cfg) = binding;
            if cfg.direction == PinDirection::Output {
                let level = matches!(self.tags.get(id), Some(Value::Bool(true)));
                io.write(cfg, level);
            }
        });

        Ok(())
    }
}
