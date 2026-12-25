//! Caixa de correio SPSC lock-free para escritas externas (IDE/serial).
//!
//! `Producer` fica com a interrupção/serial, `Consumer` fica com o scan.
//! Nenhuma escrita externa toca os valores durante a avaliação dos rungs.

use heapless::spsc::{Consumer, Producer, Queue};

use crate::model::{TagId, Value};
use crate::runtime::{SharedTags, TagError};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    SetTag { id: TagId, value: Value },
    Run,
    Stop,
}

pub struct Mailbox<const N: usize> {
    queue: Queue<Command, N>,
}

impl<const N: usize> Default for Mailbox<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Mailbox<N> {
    pub fn new() -> Self {
        Self {
            queue: Queue::new(),
        }
    }

    pub fn split(&mut self) -> (Producer<'_, Command, N>, Consumer<'_, Command, N>) {
        self.queue.split()
    }

    pub fn enqueue(&mut self, cmd: Command) -> Result<(), Command> {
        self.queue.enqueue(cmd)
    }

    pub fn dequeue(&mut self) -> Option<Command> {
        self.queue.dequeue()
    }

    /// Aplica os comandos pendentes na tabela compartilhada (início do scan).
    pub fn drain_into<const M: usize>(
        &mut self,
        tags: &SharedTags<M>,
    ) -> Result<(), TagError> {
        while let Some(cmd) = self.queue.dequeue() {
            if let Command::SetTag { id, value } = cmd {
                tags.set(id, value)?;
            }
        }
        Ok(())
    }
}
