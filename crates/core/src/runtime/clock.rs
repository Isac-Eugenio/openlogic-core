/// Relógio injetado no interpretador, para que o core não dependa de `std::time`.
pub trait Tick {
    fn now_ms(&self) -> u32;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ManualClock {
    pub ms: u32,
}

impl Tick for ManualClock {
    fn now_ms(&self) -> u32 {
        self.ms
    }
}
