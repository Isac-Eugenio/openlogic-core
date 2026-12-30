//! Ponto único de entrada/saída do core: `Envelope` entra, `Envelope` sai.
//! Permite testar o core inteiro sem serial, sem UI e sem ESP32.

use openlogic_protocol::{Envelope, ErrorKind, MAX_IR_BYTES, MAX_TAGS, Payload, Request, Response};

use crate::ir::IrProgram;
use crate::runtime::{TagStore, Vm};

#[derive(Debug)]
struct Runtime {
    vm: Vm,
    tags: TagStore,
}

pub trait CoreService {
    fn handle(&mut self, envelope: Envelope) -> Envelope;
}

#[derive(Debug, Default)]
pub struct Service {
    state: Option<Runtime>,
}

impl Service {
    pub const fn new() -> Self {
        Self { state: None }
    }

    fn respond(payload: Payload) -> Envelope {
        Envelope::new(payload)
    }

    fn err(kind: ErrorKind) -> Envelope {
        Self::respond(Payload::Response(Response::Error(kind)))
    }

    fn handle_request(&mut self, req: Request) -> Envelope {
        match req {
            Request::Ping => Self::respond(Payload::Response(Response::Pong {
                version: openlogic_protocol::PROTOCOL_VERSION,
            })),
            Request::LoadIr { bytes } => {
                let Ok(ir) = IrProgram::from_bytes(&bytes) else {
                    return Self::err(ErrorKind::BadProgram);
                };
                if ir.to_bytes().map_or(true, |b| b.len() > MAX_IR_BYTES) {
                    return Self::err(ErrorKind::BadProgram);
                }
                let tags = TagStore::from_wire(&ir.tags);
                self.state = Some(Runtime {
                    vm: Vm::new(ir),
                    tags,
                });
                Self::respond(Payload::Response(Response::Ack))
            }
            Request::SetTag { id, value } => {
                let Some(rt) = self.state.as_mut() else {
                    return Self::err(ErrorKind::BadProgram);
                };
                match rt.tags.set(id, value) {
                    Ok(()) => Self::respond(Payload::Response(Response::Ack)),
                    Err(_) => Self::err(ErrorKind::UnknownTag),
                }
            }
            Request::Run => match self.state.as_mut() {
                Some(rt) => {
                    rt.vm.set_running(true);
                    Self::respond(Payload::Response(Response::Ack))
                }
                None => Self::err(ErrorKind::BadProgram),
            },
            Request::Stop => {
                if let Some(rt) = self.state.as_mut() {
                    rt.vm.set_running(false);
                }
                Self::respond(Payload::Response(Response::Ack))
            }
            Request::Poll => {
                let Some(rt) = self.state.as_mut() else {
                    return Self::err(ErrorKind::BadProgram);
                };
                if rt.vm.is_running() && rt.vm.scan_cycle(&rt.tags).is_err() {
                    return Self::err(ErrorKind::BadProgram);
                }
                let mut tags: heapless::Vec<_, MAX_TAGS> = heapless::Vec::new();
                for tag in rt.tags.entries() {
                    if tags.push(tag).is_err() {
                        return Self::err(ErrorKind::Busy);
                    }
                }
                Self::respond(Payload::Response(Response::Snapshot {
                    scan: rt.vm.scan_count(),
                    tags,
                }))
            }
        }
    }
}

impl CoreService for Service {
    fn handle(&mut self, envelope: Envelope) -> Envelope {
        if !envelope.is_supported_version() {
            return Self::err(ErrorKind::BadVersion);
        }
        match envelope.payload {
            Payload::Request(req) => self.handle_request(req),
            Payload::Response(_) => Self::err(ErrorKind::BadFrame),
        }
    }
}
