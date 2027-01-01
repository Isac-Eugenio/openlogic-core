use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{CmpOp, Instr, IrOperand, IrProgram, VarRef};
use openlogic_core::model::language::spec_for;
use openlogic_core::model::{
    DataType, Element, GpioConfig, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup,
    Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle};
use openlogic_core::service::{CoreService, Service};
use openlogic_protocol::{Envelope, FrameDecoder, FrameEncoder, Payload, Request, Response};

fn el(kind: LadderElementKind, operand: Operand, rhs: Option<Operand>) -> Element {
    Element {
        kind,
        rung: 1,
        col: 0,
        row: 0,
        operand: Some(operand),
        rhs,
        function: None,
        args: heapless::Vec::new(),
    }
}

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: GpioConfig) -> bool {
        false
    }

    fn write(&mut self, _: GpioConfig, _: bool) {}
}

fn compare_program(op: LadderElementKind) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "valor", Value::Int(10)),
            Tag::new(2, "igual", Value::Bool(false)),
            Tag::new(3, "diferente", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![
            Rung {
                id: 1,
                elements: vec![
                    el(op, Operand::Tag(1), Some(Operand::Literal(Value::Int(10)))),
                    el(LadderElementKind::Coil, Operand::Tag(2), None),
                ],
            },
            Rung {
                id: 2,
                elements: vec![
                    el(
                        if op == LadderElementKind::Equal {
                            LadderElementKind::NotEqual
                        } else {
                            LadderElementKind::Equal
                        },
                        Operand::Tag(1),
                        Some(Operand::Literal(Value::Int(10))),
                    ),
                    el(LadderElementKind::Coil, Operand::Tag(3), None),
                ],
            },
        ],
    }
}

#[test]
fn equal_and_not_equal_drive_coils() {
    let ir = compile(&compare_program(LadderElementKind::Equal)).unwrap();
    assert_eq!(
        ir.rungs[0].code[0],
        Instr::LoadCompare {
            lhs: IrOperand::Var(VarRef::Global(1)),
            rhs: IrOperand::Literal(Value::Int(10)),
            op: CmpOp::Eq,
        }
    );
    assert_eq!(
        ir.rungs[1].code[0],
        Instr::LoadCompare {
            lhs: IrOperand::Var(VarRef::Global(1)),
            rhs: IrOperand::Literal(Value::Int(10)),
            op: CmpOp::Ne,
        }
    );

    let mut service = Service::new();
    let send = |s: &mut Service, req| s.handle(Envelope::new(Payload::Request(req)));
    send(
        &mut service,
        Request::LoadIr {
            bytes: heapless::Vec::from_slice(&ir.to_bytes().unwrap()).unwrap(),
        },
    );
    send(&mut service, Request::Run);

    let Payload::Response(Response::Snapshot { tags, .. }) =
        send(&mut service, Request::Poll).payload
    else {
        panic!("esperado Snapshot");
    };
    assert_eq!(tags.iter().find(|t| t.id == 2).unwrap().value, Value::Bool(true));
    assert_eq!(tags.iter().find(|t| t.id == 3).unwrap().value, Value::Bool(false));

    send(
        &mut service,
        Request::SetTag {
            id: 1,
            value: Value::Int(20),
        },
    );
    let Payload::Response(Response::Snapshot { tags, .. }) =
        send(&mut service, Request::Poll).payload
    else {
        panic!("esperado Snapshot");
    };
    assert_eq!(tags.iter().find(|t| t.id == 2).unwrap().value, Value::Bool(false));
    assert_eq!(tags.iter().find(|t| t.id == 3).unwrap().value, Value::Bool(true));
}

#[test]
fn ordered_comparisons_work_for_numbers() {
    // Testa GT/GE/LT/LE direto pelo IR (compilação usa o mesmo LoadCompare/CmpOp).
    use openlogic_core::model::LadderElementKind as Kind;
    for (kind, op) in [
        (Kind::Greater, CmpOp::Gt),
        (Kind::GreaterEqual, CmpOp::Ge),
        (Kind::Less, CmpOp::Lt),
        (Kind::LessEqual, CmpOp::Le),
    ] {
        let program = Program {
            target: TargetSetup::default(),
            tags: vec![
                Tag::new(1, "valor", Value::Int(10)),
                Tag::new(2, "saida", Value::Bool(false)),
            ],
            functions: vec![],
            rungs: vec![Rung {
                id: 1,
                elements: vec![
                    el(kind, Operand::Tag(1), Some(Operand::Literal(Value::Int(10)))),
                    el(LadderElementKind::Coil, Operand::Tag(2), None),
                ],
            }],
        };
        let ir = compile(&program).unwrap();
        assert_eq!(
            ir.rungs[0].code[0],
            Instr::LoadCompare {
                lhs: IrOperand::Var(VarRef::Global(1)),
                rhs: IrOperand::Literal(Value::Int(10)),
                op,
            }
        );
        let mut rt = ScanCycle::<8>::new(ir).unwrap();
        let mut io = NoIo;
        rt.tags.set(1, Value::Int(9)).unwrap();
        rt.run_once(&mut io).unwrap();
        let expected_low = matches!(kind, Kind::Less | Kind::LessEqual);
        assert_eq!(rt.tags.get(2), Some(Value::Bool(expected_low)), "{kind:?} 9");
        rt.tags.set(1, Value::Int(11)).unwrap();
        rt.run_once(&mut io).unwrap();
        let expected_high = matches!(kind, Kind::Greater | Kind::GreaterEqual);
        assert_eq!(rt.tags.get(2), Some(Value::Bool(expected_high)), "{kind:?} 11");
    }
}

#[test]
fn compare_validates_second_operand_and_types() {
    let mut program = compare_program(LadderElementKind::Equal);
    program.rungs[0].elements[0].rhs = None;
    assert_eq!(compile(&program), Err(CompileError::MissingOperand));

    let mut program = compare_program(LadderElementKind::Equal);
    program.rungs[0].elements[0].rhs = Some(Operand::Literal(Value::Real(10.0)));
    assert_eq!(
        compile(&program),
        Err(CompileError::CompareTypeMismatch {
            lhs: DataType::Int,
            rhs: DataType::Real,
        })
    );

    let mut program = compare_program(LadderElementKind::Equal);
    program.rungs[0].elements[0].operand = Some(Operand::Literal(Value::Bool(true)));
    program.rungs[0].elements[0].rhs = Some(Operand::Literal(Value::Bool(true)));
    assert!(compile(&program).is_ok());
}

fn latch_program() -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "set_cmd", Value::Bool(false)),
            Tag::new(2, "rst_cmd", Value::Bool(false)),
            Tag::new(3, "latch", Value::Bool(false)),
            Tag::new(4, "ativo", Value::Bool(true)),
        ],
        functions: vec![],
        rungs: vec![
            Rung {
                id: 1,
                elements: vec![
                    el(LadderElementKind::NormalOpen, Operand::Tag(1), None),
                    el(LadderElementKind::SetBool, Operand::Tag(3), None),
                ],
            },
            Rung {
                id: 2,
                elements: vec![
                    el(LadderElementKind::NormalOpen, Operand::Tag(2), None),
                    el(LadderElementKind::ResetBool, Operand::Tag(3), None),
                ],
            },
            Rung {
                id: 3,
                elements: vec![
                    el(LadderElementKind::NormalOpen, Operand::Tag(2), None),
                    el(LadderElementKind::ResetBool, Operand::Tag(4), None),
                ],
            },
        ],
    }
}

#[test]
fn set_bool_latches_and_reset_bool_restores_initial_value() {
    let ir = compile(&latch_program()).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;

    // SET conduz: latch vira true e permanece quando o comando cai.
    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 1,
            value: Value::Bool(true),
        })
        .unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(true)));

    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 1,
            value: Value::Bool(false),
        })
        .unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(true)), "SET deve reter o estado");

    // RST conduz: latch volta ao valor inicial (false) e "ativo" volta ao seu
    // valor inicial (true), provando que RST não é "sempre false".
    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 4,
            value: Value::Bool(false),
        })
        .unwrap();
    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 2,
            value: Value::Bool(true),
        })
        .unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(false)));
    assert_eq!(rt.tags.get(4), Some(Value::Bool(true)));

    // Com RST inativo, mudanças externas continuam retidas.
    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 2,
            value: Value::Bool(false),
        })
        .unwrap();
    rt.mailbox
        .enqueue(openlogic_core::runtime::Command::SetTag {
            id: 4,
            value: Value::Bool(false),
        })
        .unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(4), Some(Value::Bool(false)));
}

#[test]
fn new_operations_travel_in_load_ir_frame() {
    let ir = compile(&compare_program(LadderElementKind::Equal)).unwrap();
    let bytes = ir.to_bytes().unwrap();
    let frame = FrameEncoder::new()
        .encode(&Envelope::new(Payload::Request(Request::LoadIr {
            bytes: heapless::Vec::from_slice(&bytes).unwrap(),
        })))
        .unwrap()
        .to_vec();

    let mut decoder = FrameDecoder::new();
    let mut decoded = None;
    for byte in frame {
        if let Some(env) = decoder.push(byte).unwrap() {
            decoded = Some(env);
        }
    }
    let Payload::Request(Request::LoadIr { bytes }) = decoded.unwrap().payload else {
        panic!("esperado LoadIr");
    };

    // O que o firmware recebe é o IR com LoadCompare/SetBool/ResetBool, não Element.
    let received = IrProgram::from_bytes(&bytes).unwrap();
    assert_eq!(
        received.rungs[0].code,
        vec![
            Instr::LoadCompare {
                lhs: IrOperand::Var(VarRef::Global(1)),
                rhs: IrOperand::Literal(Value::Int(10)),
                op: CmpOp::Eq,
            },
            Instr::StoreBool(VarRef::Global(2)),
        ]
    );

    let mut service = Service::new();
    service.handle(Envelope::new(Payload::Request(Request::LoadIr { bytes })));
    service.handle(Envelope::new(Payload::Request(Request::Run)));
    let Payload::Response(Response::Snapshot { tags, .. }) =
        service.handle(Envelope::new(Payload::Request(Request::Poll))).payload
    else {
        panic!("esperado Snapshot");
    };
    assert_eq!(tags.iter().find(|t| t.id == 2).unwrap().value, Value::Bool(true));
}

#[test]
fn catalog_specs_include_new_kinds() {
    assert_eq!(spec_for(LadderElementKind::Equal).unwrap().alias, "EQ");
    assert_eq!(spec_for(LadderElementKind::Equal).unwrap().operand_type, None);
    assert_eq!(spec_for(LadderElementKind::NotEqual).unwrap().alias, "NE");
    assert_eq!(
        spec_for(LadderElementKind::SetBool).unwrap().operand_type,
        Some(DataType::Bool)
    );
    assert_eq!(
        spec_for(LadderElementKind::ResetBool).unwrap().operand_type,
        Some(DataType::Bool)
    );
    assert_eq!(spec_for(LadderElementKind::Function).unwrap().alias, "CALL");
    assert_eq!(spec_for(LadderElementKind::Return).unwrap().alias, "RET");
}
