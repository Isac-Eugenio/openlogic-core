use logic_core::{
    codegen::command_string, compile::compile, model::{Element, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup, Value}, service::{CoreService, Service},
};
use logic_protocol::{Envelope, Payload, Request};

fn main() {
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "botao", Value::Bool(false)),
            Tag::new(2, "bomba", Value::Bool(false)),
        ],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                Element { kind: LadderElementKind::NormalOpen, rung: 1, col: 1, row: 0, operand: Some(Operand::Tag(1)), rhs: None },
                Element { kind: LadderElementKind::Coil, rung: 1, col: 5, row: 0, operand: Some(Operand::Tag(2)), rhs: None },
            ],
        }],
    };

    let cmp = compile(&program).unwrap();


    println!("{:?}", command_string(&cmp.target, "teste_001", "firmware/"));

    let bytes = cmp.to_bytes().unwrap();
    let mut service = Service::new();
    let send = |s: &mut Service, req| s.handle(Envelope::new(Payload::Request(req)));

    println!("{:?}", send(&mut service, Request::LoadIr { bytes: heapless::Vec::from_slice(&bytes).unwrap() }));
    send(&mut service, Request::SetTag { id: 1, value: Value::Bool(true) });
    send(&mut service, Request::Run);
    println!("{:?}", send(&mut service, Request::Poll)); // Snapshot: scan=1, tag 2 = true
}