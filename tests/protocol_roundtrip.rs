use openlogic_core::compile::compile;
use openlogic_core::model::{Element, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup, Value};
use openlogic_core::service::{CoreService, Service};
use openlogic_protocol::{
    Envelope, ErrorKind, FrameDecoder, FrameEncoder, Payload, Request, Response,
};

fn sample_program() -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "botao", Value::Bool(false)),
            Tag::new(2, "bomba", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                Element {
                    kind: LadderElementKind::NormalOpen,
                    rung: 1,
                    col: 1,
                    row: 0,
                    operand: Some(Operand::Tag(1)),
                    rhs: None,
                    function: None,
                    args: heapless::Vec::new(),
                },
                Element {
                    kind: LadderElementKind::Coil,
                    rung: 1,
                    col: 5,
                    row: 0,
                    operand: Some(Operand::Tag(2)),
                    rhs: None,
                    function: None,
                    args: heapless::Vec::new(),
                },
            ],
        }],
    }
}

#[test]
fn frame_roundtrip_ping() {
    let mut encoder = FrameEncoder::new();
    let mut decoder = FrameDecoder::new();
    let frame = encoder
        .encode(&Envelope::new(Payload::Request(Request::Ping)))
        .unwrap();
    assert_eq!(frame.last(), Some(&0x00));

    let mut decoded = None;
    for byte in frame {
        if let Some(env) = decoder.push(*byte).unwrap() {
            decoded = Some(env);
        }
    }
    assert_eq!(decoded, Some(Envelope::new(Payload::Request(Request::Ping))));
}

#[test]
fn frame_resyncs_after_garbage() {
    let mut encoder = FrameEncoder::new();
    let mut decoder = FrameDecoder::new();
    let frame = encoder
        .encode(&Envelope::new(Payload::Request(Request::Ping)))
        .unwrap();

    // Ruído + sentinela: o frame corrompido é descartado e o decoder ressincroniza.
    let mut stream = vec![0xAA, 0xBB, 0x00];
    stream.extend_from_slice(frame);

    let mut decoded = None;
    for byte in stream {
        if let Ok(Some(env)) = decoder.push(byte) {
            decoded = Some(env);
        }
    }
    assert_eq!(decoded, Some(Envelope::new(Payload::Request(Request::Ping))));
}

#[test]
fn service_loads_ir_and_runs_scan() {
    let ir = compile(&sample_program()).unwrap();
    let bytes = ir.to_bytes().unwrap();
    let mut service = Service::new();

    let response = service.handle(Envelope::new(Payload::Request(Request::LoadIr {
        bytes: heapless::Vec::<u8, 768>::from_slice(bytes.as_slice()).unwrap(),
    })));
    assert_eq!(
        response.payload,
        Payload::Response(Response::Ack),
        "{response:?}"
    );

    service.handle(Envelope::new(Payload::Request(Request::SetTag {
        id: 1,
        value: Value::Bool(true),
    })));
    service.handle(Envelope::new(Payload::Request(Request::Run)));

    let snapshot = service.handle(Envelope::new(Payload::Request(Request::Poll)));
    let Payload::Response(Response::Snapshot { scan, tags }) = snapshot.payload else {
        panic!("esperado Snapshot, veio {snapshot:?}");
    };
    assert_eq!(scan, 1);
    assert_eq!(tags.iter().find(|t| t.id == 2).unwrap().value, Value::Bool(true));
}

#[test]
fn service_rejects_wrong_version() {
    let mut service = Service::new();
    let mut env = Envelope::new(Payload::Request(Request::Ping));
    env.version = 99;
    let response = service.handle(env);
    assert_eq!(response.payload, Payload::Response(Response::Error(ErrorKind::BadVersion)));
}
