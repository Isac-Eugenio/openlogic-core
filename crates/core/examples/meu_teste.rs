use openlogic_core::{
    codegen::command_string,
    compile::compile,
    model::{
        DataType, Element, Function, LadderElementKind, Local, Operand, Param, Program, Rung, Tag,
        Value,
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
        .map(|t| format!("{}={:?}", t.name.as_str(), t.value))
        .collect();
    println!("{label} (scan={scan}): {}", values.join(", "));
}

fn main() {
    // Tags globais: estado persistente do CLP e únicas que podem ter GPIO.
    let mut program = Program::new();
    for tag in [
        Tag::new(1, "botao", Value::Bool(false)),
        Tag::new(2, "valor", Value::Int(10)),
        Tag::new(3, "bomba", Value::Bool(false)),
        Tag::new(4, "igual", Value::Bool(false)),
        Tag::new(5, "diferente", Value::Bool(false)),
        Tag::new(6, "reset", Value::Bool(false)),
        Tag::new(7, "executar", Value::Bool(true)),
        Tag::new(8, "resultado", Value::Bool(false)),
    ] {
        program.add_tag(tag).unwrap();
    }

    // Função: detector_dez(entrada: Int) -> Bool
    // Usa um parâmetro e uma variável local temporária (recriada a cada chamada).
    let mut detector = Function::new(0, "detector_dez", Some(DataType::Bool));
    detector
        .add_param(Param::new(100, "entrada", DataType::Int))
        .unwrap();
    detector
        .add_local(Local::new(200, "eh_dez", Value::Bool(false)))
        .unwrap();
    detector
        .add_rung(Rung::with_elements(
            10,
            vec![
                Element::new(
                    LadderElementKind::Equal,
                    10,
                    1,
                    0,
                    Some(Operand::Tag(100)),
                )
                .with_rhs(Operand::Literal(Value::Int(10))),
                Element::new(
                    LadderElementKind::Coil,
                    10,
                    5,
                    0,
                    Some(Operand::Tag(200)),
                ),
            ],
        ))
        .unwrap();
    detector
        .add_rung(Rung::with_elements(
            11,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    11,
                    1,
                    0,
                    Some(Operand::Tag(200)),
                ),
                Element::new(
                    LadderElementKind::Return,
                    11,
                    5,
                    0,
                    Some(Operand::Tag(200)),
                ),
            ],
        ))
        .unwrap();
    // Rung 12: se não é 10, retorna explicitamente false.
    detector
        .add_rung(Rung::with_elements(
            12,
            vec![
                Element::new(
                    LadderElementKind::NormalClosed,
                    12,
                    1,
                    0,
                    Some(Operand::Tag(200)),
                ),
                Element::new(
                    LadderElementKind::Return,
                    12,
                    5,
                    0,
                    Some(Operand::Literal(Value::Bool(false))),
                ),
            ],
        ))
        .unwrap();
    program.add_function(detector).unwrap();

    // Rung 1 (SET): botao=true -> bomba=true e retém quando botao volta a false.
    program
        .add_rung(Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    1,
                    0,
                    Some(Operand::Tag(1)),
                ),
                Element::new(
                    LadderElementKind::SetBool,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(3)),
                ),
            ],
        ))
        .unwrap();

    // Rung 2 (RESET): reset=true -> bomba volta ao valor inicial (false).
    program
        .add_rung(Rung::with_elements(
            2,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    2,
                    1,
                    0,
                    Some(Operand::Tag(6)),
                ),
                Element::new(
                    LadderElementKind::ResetBool,
                    2,
                    5,
                    0,
                    Some(Operand::Tag(3)),
                ),
            ],
        ))
        .unwrap();

    // Rung 3 (EQUAL): valor == 10 -> igual = true.
    program
        .add_rung(Rung::with_elements(
            3,
            vec![
                Element::new(
                    LadderElementKind::Equal,
                    3,
                    1,
                    0,
                    Some(Operand::Tag(2)),
                )
                .with_rhs(Operand::Literal(Value::Int(10))),
                Element::new(
                    LadderElementKind::Coil,
                    3,
                    5,
                    0,
                    Some(Operand::Tag(4)),
                ),
            ],
        ))
        .unwrap();

    // Rung 4 (NOT EQUAL): valor != 10 -> diferente = true.
    program
        .add_rung(Rung::with_elements(
            4,
            vec![
                Element::new(
                    LadderElementKind::NotEqual,
                    4,
                    1,
                    0,
                    Some(Operand::Tag(2)),
                )
                .with_rhs(Operand::Literal(Value::Int(10))),
                Element::new(
                    LadderElementKind::Coil,
                    4,
                    5,
                    0,
                    Some(Operand::Tag(5)),
                ),
            ],
        ))
        .unwrap();

    // Rung 5 (CALL): se executar=true, chama detector_dez(valor) e grava o retorno em resultado.
    program
        .add_rung(Rung::with_elements(
            5,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    5,
                    1,
                    0,
                    Some(Operand::Tag(7)),
                ),
                Element::new(
                    LadderElementKind::Function,
                    5,
                    5,
                    0,
                    Some(Operand::Tag(8)),
                )
                .with_function(0)
                .with_args(&[Operand::Tag(2)]),
            ],
        ))
        .unwrap();

    // Compile: Elements viram Instrs do IR (é isso que vai para o firmware no LoadIr).
    let ir = compile(&program).unwrap();
    println!("IR (o que o firmware recebe):");
    for rung in &ir.rungs {
        println!("  rung {}: {:?}", rung.id, rung.code);
    }
    println!(
        "{:?}",
        command_string(&ir.target, "teste_001", "firmware/").unwrap()
    );

    let mut service = Service::new();
    let send = |s: &mut Service, req| s.handle(Envelope::new(Payload::Request(req)));

    println!(
        "{:?}",
        send(
            &mut service,
            Request::LoadIr {
                bytes: heapless::Vec::from_slice(&ir.to_bytes().unwrap()).unwrap(),
            }
        )
    );
    send(&mut service, Request::Run);

    show("1) valor==10", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 1,
            value: Value::Bool(true),
        },
    );
    show("2) botao aciona SET", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 1,
            value: Value::Bool(false),
        },
    );
    show("3) botao cai, bomba retida", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 2,
            value: Value::Int(20),
        },
    );
    show("4) valor!=10", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 7,
            value: Value::Bool(false),
        },
    );
    send(
        &mut service,
        Request::SetTag {
            id: 2,
            value: Value::Int(10),
        },
    );
    show("5) executar=false, CALL não roda", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 7,
            value: Value::Bool(true),
        },
    );
    show("6) CALL com valor=10", send(&mut service, Request::Poll));

    send(
        &mut service,
        Request::SetTag {
            id: 6,
            value: Value::Bool(true),
        },
    );
    show("7) reset restaura bomba", send(&mut service, Request::Poll));
}
