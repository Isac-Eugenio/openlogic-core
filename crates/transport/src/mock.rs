//! Transporte em memória para testes sem hardware.

use std::collections::VecDeque;

use crate::Transport;

#[derive(Debug, Default)]
pub struct MockTransport {
    incoming: VecDeque<u8>,
    outgoing: VecDeque<u8>,
}

impl MockTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn inject(&mut self, bytes: &[u8]) {
        self.incoming.extend(bytes);
    }

    pub fn take_sent(&mut self) -> Vec<u8> {
        self.outgoing.drain(..).collect()
    }
}

impl Transport for MockTransport {
    type Error = ();

    fn send(&mut self, byte: u8) -> Result<(), Self::Error> {
        self.outgoing.push_back(byte);
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<u8>, Self::Error> {
        Ok(self.incoming.pop_front())
    }
}
