use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{Instr, VarRef};
use openlogic_core::model::language::spec_for;
use openlogic_core::model::{
    DataType, Element, Function, LadderElementKind, Local, Operand, Param, Program, Rung, Tag,
    TargetSetup, Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle};

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: openlogic_core::model::GpioConfig) -> bool {
        false
    }

    fn write(&mut self, _: openlogic_core::model::GpioConfig, _: bool) {}
}

fn bool_program(condition: Element) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "a", Value::Bool(false)),
            Tag::new(2, "b", Value::Bool(false)),
            Tag::new(3, "out", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![Rung::with_elements(
            1,
            vec![
                condition,
                Element::new(
                    LadderElementKind::Coil,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(3)),
                ),
            ],
        )],
    }
}

fn binary(kind: LadderElementKind) -> Element {
    Element::new(
        kind,
        1,
        1,
        0,
        Some(Operand::Tag(1)),
    )
    .with_rhs(Operand::Tag(2))
}

fn run_binary(kind: LadderElementKind, a: bool, b: bool) -> bool {
    let ir = compile(&bool_program(binary(kind))).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(a)).unwrap();
    rt.tags.set(2, Value::Bool(b)).unwrap();
    rt.run_once(&mut io).unwrap();
    matches!(rt.tags.get(3), Some(Value::Bool(true)))
}

#[test]
fn binary_boolean_truth_tables() {
    for kind in [
        LadderElementKind::And,
        LadderElementKind::Or,
        LadderElementKind::Xor,
    ] {
        for a in [false, true] {
            for b in [false, true] {
                let expected = match kind {
                    LadderElementKind::And => a && b,
                    LadderElementKind::Or => a || b,
                    LadderElementKind::Xor => a ^ b,
                    _ => unreachable!(),
                };
                assert_eq!(run_binary(kind, a, b), expected, "{kind:?} {a} {b}");
            }
        }
    }
}

#[test]
fn unary_not_truth_table() {
    for a in [false, true] {
        let condition = Element::new(
            LadderElementKind::Not,
            1,
            1,
            0,
            Some(Operand::Tag(1)),
        );
        let ir = compile(&bool_program(condition)).unwrap();
        let mut rt = ScanCycle::<8>::new(ir).unwrap();
        let mut io = NoIo;
        rt.tags.set(1, Value::Bool(a)).unwrap();
        rt.run_once(&mut io).unwrap();
        assert_eq!(
            rt.tags.get(3),
            Some(Value::Bool(!a)),
            "NOT {a}"
        );
    }
}

#[test]
fn literals_and_composition_with_series_contacts() {
    // a AND (b OR false) = a AND b
    let rung = vec![
        Element::new(
            LadderElementKind::NormalOpen,
            1,
            0,
            0,
            Some(Operand::Tag(1)),
        ),
        Element::new(
            LadderElementKind::Or,
            1,
            1,
            0,
            Some(Operand::Tag(2)),
        )
        .with_rhs(Operand::Literal(Value::Bool(false))),
        Element::new(
            LadderElementKind::Coil,
            1,
            5,
            0,
            Some(Operand::Tag(3)),
        ),
    ];
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "a", Value::Bool(false)),
            Tag::new(2, "b", Value::Bool(false)),
            Tag::new(3, "out", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![Rung::with_elements(1, rung)],
    };
    let ir = compile(&program).unwrap();
    assert_eq!(
        ir.rungs[0].code,
        vec![
            Instr::LoadBool(VarRef::Global(1)),
            Instr::LoadBool(VarRef::Global(2)),
            Instr::LoadConst(false),
            Instr::Or,
            Instr::And,
            Instr::StoreBool(VarRef::Global(3)),
        ]
    );

    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.tags.set(2, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(false)));
    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(true)));

    // NOT(false) -> true direto de literal.
    let condition = Element::new(
        LadderElementKind::Not,
        1,
        1,
        0,
        Some(Operand::Literal(Value::Bool(false))),
    );
    let ir = compile(&bool_program(condition)).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(true)));
}

#[test]
fn boolean_ops_use_parameters_and_locals_in_functions() {
    let mut function = Function::new(100, "invert", Some(DataType::Bool));
    function
        .add_param(Param::new(1000, "x", DataType::Bool))
        .unwrap();
    function
        .add_local(Local::new(2000, "y", Value::Bool(false)))
        .unwrap();
    function
        .add_rung(Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::Not,
                    1,
                    0,
                    0,
                    Some(Operand::Tag(1000)),
                ),
                Element::new(
                    LadderElementKind::Coil,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(2000)),
                ),
            ],
        ))
        .unwrap();
    function
        .add_rung(Rung::with_elements(
            2,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    2,
                    0,
                    0,
                    Some(Operand::Tag(2000)),
                ),
                Element::new(
                    LadderElementKind::Return,
                    2,
                    5,
                    0,
                    Some(Operand::Tag(2000)),
                ),
            ],
        ))
        .unwrap();
    function
        .add_rung(Rung::with_elements(
            3,
            vec![
                Element::new(
                    LadderElementKind::NormalClosed,
                    3,
                    0,
                    0,
                    Some(Operand::Tag(2000)),
                ),
                Element::new(
                    LadderElementKind::Return,
                    3,
                    5,
                    0,
                    Some(Operand::Literal(Value::Bool(false))),
                ),
            ],
        ))
        .unwrap();

    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "input", Value::Bool(false)),
            Tag::new(2, "output", Value::Bool(false)),
        ],
        functions: vec![function],
        rungs: vec![Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::Equal,
                    1,
                    0,
                    0,
                    Some(Operand::Literal(Value::Int(1))),
                )
                .with_rhs(Operand::Literal(Value::Int(1))),
                Element::new(
                    LadderElementKind::Function,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(2)),
                )
                .with_function(100)
                .with_args(&[Operand::Tag(1)]),
            ],
        )],
    };

    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(false)));
    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(true)));
}

fn nary_program(kind: LadderElementKind, args: &[Operand]) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "a", Value::Bool(false)),
            Tag::new(2, "b", Value::Bool(false)),
            Tag::new(3, "c", Value::Bool(false)),
            Tag::new(4, "out", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![Rung::with_elements(
            1,
            vec![
                Element::new(kind, 1, 1, 0, None).with_args(args),
                Element::new(
                    LadderElementKind::Coil,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(4)),
                ),
            ],
        )],
    }
}

fn run_nary(kind: LadderElementKind, a: bool, b: bool, c: bool) -> bool {
    let args = [Operand::Tag(1), Operand::Tag(2), Operand::Tag(3)];
    let ir = compile(&nary_program(kind, &args)).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(a)).unwrap();
    rt.tags.set(2, Value::Bool(b)).unwrap();
    rt.tags.set(3, Value::Bool(c)).unwrap();
    rt.run_once(&mut io).unwrap();
    matches!(rt.tags.get(4), Some(Value::Bool(true)))
}

#[test]
fn nary_gates_accept_many_inputs() {
    for kind in [
        LadderElementKind::And,
        LadderElementKind::Or,
        LadderElementKind::Xor,
        LadderElementKind::Nand,
        LadderElementKind::Nor,
        LadderElementKind::Xnor,
    ] {
        for a in [false, true] {
            for b in [false, true] {
                for c in [false, true] {
                    let expected = match kind {
                        LadderElementKind::And => a && b && c,
                        LadderElementKind::Or => a || b || c,
                        LadderElementKind::Xor => a ^ b ^ c,
                        LadderElementKind::Nand => !(a && b && c),
                        LadderElementKind::Nor => !(a || b || c),
                        LadderElementKind::Xnor => !(a ^ b ^ c),
                        _ => unreachable!(),
                    };
                    assert_eq!(run_nary(kind, a, b, c), expected, "{kind:?} {a}{b}{c}");
                }
            }
        }
    }

    // 4 entradas em OR: basta uma true.
    let ir = compile(&nary_program(
        LadderElementKind::Or,
        &[
            Operand::Tag(1),
            Operand::Tag(2),
            Operand::Tag(3),
            Operand::Literal(Value::Bool(true)),
        ],
    ))
    .unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(4), Some(Value::Bool(true)));

    // 16 entradas (limite de MAX_ELEMENT_ARGS) todas false em NOR -> true.
    let args: [Operand; 16] = [Operand::Literal(Value::Bool(false)); 16];
    let ir = compile(&nary_program(LadderElementKind::Nor, &args)).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(4), Some(Value::Bool(true)));
}

#[test]
fn nary_gate_ir_folds_and_negates() {
    let ir = compile(&nary_program(
        LadderElementKind::Nand,
        &[Operand::Tag(1), Operand::Tag(2), Operand::Tag(3)],
    ))
    .unwrap();
    assert_eq!(
        ir.rungs[0].code,
        vec![
            Instr::LoadBool(VarRef::Global(1)),
            Instr::LoadBool(VarRef::Global(2)),
            Instr::And,
            Instr::LoadBool(VarRef::Global(3)),
            Instr::And,
            Instr::Not,
            Instr::StoreBool(VarRef::Global(4)),
        ]
    );
}

#[test]
fn boolean_operators_validate_operands_and_catalog() {
    let bad = bool_program(binary(LadderElementKind::And).with_rhs_stripped());
    assert_eq!(compile(&bad).unwrap_err(), CompileError::MissingOperand);

    let mut condition = binary(LadderElementKind::Or);
    condition.operand = Some(Operand::Literal(Value::Int(1)));
    assert_eq!(
        compile(&bool_program(condition)).unwrap_err(),
        CompileError::ExpectedBool {
            got: DataType::Int
        }
    );

    let mut condition = Element::new(
        LadderElementKind::Not,
        1,
        0,
        0,
        Some(Operand::Literal(Value::Int(1))),
    );
    assert_eq!(
        compile(&bool_program(condition.clone())).unwrap_err(),
        CompileError::ExpectedBool {
            got: DataType::Int
        }
    );
    condition.operand = Some(Operand::Tag(9));
    assert_eq!(
        compile(&bool_program(condition)).unwrap_err(),
        CompileError::UnknownTag(9)
    );

    // Gate n-ário exige pelo menos 2 entradas.
    let one_input = bool_program(
        Element::new(LadderElementKind::And, 1, 1, 0, None)
            .with_args(&[Operand::Tag(1)]),
    );
    assert_eq!(compile(&one_input).unwrap_err(), CompileError::MissingOperand);

    let bad_nand = bool_program(
        Element::new(LadderElementKind::Nand, 1, 1, 0, None).with_args(&[
            Operand::Tag(1),
            Operand::Literal(Value::Int(1)),
        ]),
    );
    assert_eq!(
        compile(&bad_nand).unwrap_err(),
        CompileError::ExpectedBool {
            got: DataType::Int
        }
    );

    assert_eq!(spec_for(LadderElementKind::And).unwrap().alias, "AND");
    assert_eq!(spec_for(LadderElementKind::Or).unwrap().alias, "OR");
    assert_eq!(spec_for(LadderElementKind::Xor).unwrap().alias, "XOR");
    assert_eq!(spec_for(LadderElementKind::Not).unwrap().alias, "NOT");
    assert_eq!(spec_for(LadderElementKind::Nand).unwrap().alias, "NAND");
    assert_eq!(spec_for(LadderElementKind::Nor).unwrap().alias, "NOR");
    assert_eq!(spec_for(LadderElementKind::Xnor).unwrap().alias, "XNOR");
    assert_eq!(
        spec_for(LadderElementKind::Or).unwrap().operand_type,
        Some(DataType::Bool)
    );
}

trait StripRhs {
    fn with_rhs_stripped(self) -> Self;
}

impl StripRhs for Element {
    fn with_rhs_stripped(mut self) -> Self {
        self.rhs = None;
        self
    }
}
