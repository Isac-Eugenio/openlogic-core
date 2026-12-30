use openlogic_core::{
    compile::compile,
    model::{
        Element, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup, Value,
    },
    service::{CoreService, Service},
};
use openlogic_protocol::{Envelope, Payload, Request, Response};

fn show(label: &str, env: Envelope) {
    let Payload::Response(Response::Snapshot { scan, tags }) = env.payload else {
        println!("{label}: {env:?}");
        return;
    };
    let values: Vec<_> = tags
        .iter()
        .filter(|t| t.id >= 10)
        .map(|t| format!("{}={}", t.name.as_str(), matches!(t.value, Value::Bool(true))))
        .collect();
    let inputs: Vec<_> = tags
        .iter()
        .filter(|t| t.id <= 3)
        .map(|t| format!("{}={}", t.name.as_str(), matches!(t.value, Value::Bool(true))))
        .collect();
    println!(
        "{label} (scan={scan})\n  entradas: {}\n  saidas:   {}",
        inputs.join(", "),
        values.join(", ")
    );
}

fn add_gate(
    program: &mut Program,
    rung: u32,
    kind: LadderElementKind,
    operands: &[Operand],
    output: u32,
) {
    program
        .add_rung(Rung::with_elements(
            rung,
            vec![
                Element::new(kind, rung, 1, 0, None).with_args(operands),
                Element::new(
                    LadderElementKind::Coil,
                    rung,
                    5,
                    0,
                    Some(Operand::Tag(output)),
                ),
            ],
        ))
        .unwrap();
}

fn main() {
    let mut program = Program::with_target(TargetSetup::default());

    // Entradas booleanas.
    for tag in [
        Tag::new(1, "a", Value::Bool(false)),
        Tag::new(2, "b", Value::Bool(false)),
        Tag::new(3, "c", Value::Bool(false)),
    ] {
        program.add_tag(tag).unwrap();
    }
    // Saídas de cada operador.
    for tag in [
        Tag::new(10, "and", Value::Bool(false)),
        Tag::new(11, "or", Value::Bool(false)),
        Tag::new(12, "xor", Value::Bool(false)),
        Tag::new(13, "nand", Value::Bool(false)),
        Tag::new(14, "nor", Value::Bool(false)),
        Tag::new(15, "xnor", Value::Bool(false)),
        Tag::new(16, "not_a", Value::Bool(false)),
    ] {
        program.add_tag(tag).unwrap();
    }

    let inputs = [Operand::Tag(1), Operand::Tag(2), Operand::Tag(3)];

    // Operadores n-ários recebendo a, b e c ao mesmo tempo.
    add_gate(&mut program, 1, LadderElementKind::And, &inputs, 10);
    add_gate(&mut program, 2, LadderElementKind::Or, &inputs, 11);
    add_gate(&mut program, 3, LadderElementKind::Xor, &inputs, 12);
    add_gate(&mut program, 4, LadderElementKind::Nand, &inputs, 13);
    add_gate(&mut program, 5, LadderElementKind::Nor, &inputs, 14);
    add_gate(&mut program, 6, LadderElementKind::Xnor, &inputs, 15);

    // Operador unário NOT.
    program
        .add_rung(Rung::with_elements(
            7,
            vec![
                Element::new(
                    LadderElementKind::Not,
                    7,
                    1,
                    0,
                    Some(Operand::Tag(1)),
                ),
                Element::new(
                    LadderElementKind::Coil,
                    7,
                    5,
                    0,
                    Some(Operand::Tag(16)),
                ),
            ],
        ))
        .unwrap();

    let ir = compile(&program).unwrap();
    println!("IR gerado:");
    for rung in &ir.rungs {
        println!("  rung {}: {:?}", rung.id, rung.code);
    }

    let mut service = Service::new();
    let send = |s: &mut Service, req| s.handle(Envelope::new(Payload::Request(req)));

    send(
        &mut service,
        Request::LoadIr {
            bytes: heapless::Vec::from_slice(&ir.to_bytes().unwrap()).unwrap(),
        },
    );
    send(&mut service, Request::Run);

    let set = |s: &mut Service, id: u32, value: bool| {
        s.handle(Envelope::new(Payload::Request(Request::SetTag {
            id,
            value: Value::Bool(value),
        })));
    };

    // a=0, b=0, c=0
    show("1) a=0 b=0 c=0", send(&mut service, Request::Poll));

    // a=1, b=0, c=0
    set(&mut service, 1, true);
    show("2) a=1 b=0 c=0", send(&mut service, Request::Poll));

    // a=1, b=1, c=0
    set(&mut service, 2, true);
    show("3) a=1 b=1 c=0", send(&mut service, Request::Poll));

    // a=1, b=1, c=1
    set(&mut service, 3, true);
    show("4) a=1 b=1 c=1", send(&mut service, Request::Poll));
}
