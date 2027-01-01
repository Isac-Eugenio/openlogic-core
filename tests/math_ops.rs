use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{Instr, MathOp, VarRef};
use openlogic_core::model::language::spec_for;
use openlogic_core::model::{
    DataType, Element, Function, GpioConfig, LadderElementKind, Local, Operand, Param, Program,
    Rung, Tag, TargetSetup, Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle, ScanError, VmError};

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: GpioConfig) -> bool {
        false
    }
    fn write(&mut self, _: GpioConfig, _: bool) {}
}

fn math_rung(kind: LadderElementKind, dest_id: u32, operands: &[Operand]) -> Rung {
    Rung::with_elements(
        1,
        vec![
            Element::new(
                LadderElementKind::NormalOpen,
                1,
                1,
                0,
                Some(Operand::Tag(1)),
            ),
            Element::new(kind, 1, 3, 0, Some(Operand::Tag(dest_id))).with_args(operands),
        ],
    )
}

fn math_program(
    kind: LadderElementKind,
    dest_value: Value,
    a: Value,
    b: Value,
    operands: &[Operand],
) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "enable", Value::Bool(true)),
            Tag::new(2, "dest", dest_value),
            Tag::new(3, "a", a),
            Tag::new(4, "b", b),
        ],
        functions: vec![],
        rungs: vec![math_rung(kind, 2, operands)],
    }
}

fn run_program(program: &Program) -> Result<ScanCycle<8>, ScanError> {
    let ir = compile(program).expect("programa deve compilar");
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.run_once(&mut io)?;
    Ok(rt)
}

fn run_ok(program: &Program) -> ScanCycle<8> {
    run_program(program).expect("scan deve executar")
}

#[test]
fn move_and_integer_arithmetic() {
    let cases = [
        (
            LadderElementKind::Move,
            Value::Int(0),
            Value::Int(42),
            Value::Int(0),
            vec![Operand::Tag(3)],
            Value::Int(42),
        ),
        (
            LadderElementKind::Add,
            Value::Int(0),
            Value::Int(10),
            Value::Int(20),
            vec![Operand::Tag(3), Operand::Tag(4)],
            Value::Int(30),
        ),
        (
            LadderElementKind::Sub,
            Value::Int(0),
            Value::Int(10),
            Value::Int(20),
            vec![Operand::Tag(3), Operand::Tag(4)],
            Value::Int(-10),
        ),
        (
            LadderElementKind::Mul,
            Value::Int(0),
            Value::Int(7),
            Value::Int(6),
            vec![Operand::Tag(3), Operand::Tag(4)],
            Value::Int(42),
        ),
        (
            LadderElementKind::Div,
            Value::Int(0),
            Value::Int(20),
            Value::Int(3),
            vec![Operand::Tag(3), Operand::Tag(4)],
            Value::Int(6),
        ),
        (
            LadderElementKind::Mod,
            Value::Int(0),
            Value::Int(20),
            Value::Int(3),
            vec![Operand::Tag(3), Operand::Tag(4)],
            Value::Int(2),
        ),
        (
            LadderElementKind::Add,
            Value::Int(0),
            Value::Int(10),
            Value::Int(0),
            vec![Operand::Tag(3), Operand::Literal(Value::Int(5))],
            Value::Int(15),
        ),
    ];
    for (kind, dest, a, b, ops, expected) in cases {
        let program = math_program(kind, dest, a, b, &ops);
        let rt = run_ok(&program);
        assert_eq!(rt.tags.get(2), Some(expected), "{kind:?}");
    }

    // Sem overflow em 16 bits? Int é 16 bits com sinal: 40_000 não cabe; use DInt.
    let dint_add = math_program(
        LadderElementKind::Add,
        Value::DInt(0),
        Value::DInt(2_000_000_000),
        Value::DInt(2_000_000_000),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&dint_add);
    assert_eq!(rt.tags.get(2), Some(Value::DInt(-294_967_296i32)));
    // wrapping de Int (16 bits): 32767 + 1 = -32768
    let int_wrap = math_program(
        LadderElementKind::Add,
        Value::Int(0),
        Value::Int(i16::MAX),
        Value::Int(1),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&int_wrap);
    assert_eq!(rt.tags.get(2), Some(Value::Int(i16::MIN)));
}

#[test]
fn bitstring_and_unsigned_arithmetic() {
    let byte_add = math_program(
        LadderElementKind::Add,
        Value::Byte(0),
        Value::Byte(200),
        Value::Byte(100),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&byte_add);
    assert_eq!(rt.tags.get(4), Some(Value::Byte(100)));
    assert_eq!(rt.tags.get(2), Some(Value::Byte(44)));

    let word_sub = math_program(
        LadderElementKind::Sub,
        Value::Word(0),
        Value::Word(10),
        Value::Word(20),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&word_sub);
    assert_eq!(rt.tags.get(2), Some(Value::Word(65_526)));

    let ulint_mul = math_program(
        LadderElementKind::Mul,
        Value::ULInt(0),
        Value::ULInt(1_000_000_000),
        Value::ULInt(10),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&ulint_mul);
    assert_eq!(rt.tags.get(2), Some(Value::ULInt(10_000_000_000)));
}

#[test]
fn float_double_and_decimal_arithmetic() {
    let real_mul = math_program(
        LadderElementKind::Mul,
        Value::Real(0.0),
        Value::Real(1.5),
        Value::Real(2.0),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&real_mul);
    assert_eq!(rt.tags.get(2), Some(Value::Real(3.0)));

    let double_div = math_program(
        LadderElementKind::Div,
        Value::Double(0.0),
        Value::Double(7.5),
        Value::Double(2.5),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&double_div);
    assert_eq!(rt.tags.get(2), Some(Value::Double(3.0)));

    // Decimal escalado 10_000: 1.5 + 2.25 = 3.75
    let dec_add = math_program(
        LadderElementKind::Add,
        Value::Decimal(0),
        Value::Decimal(15_000),
        Value::Decimal(22_500),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&dec_add);
    assert_eq!(rt.tags.get(2), Some(Value::Decimal(37_500)));

    // 1.5 * 2.0 = 3.0
    let dec_mul = math_program(
        LadderElementKind::Mul,
        Value::Decimal(0),
        Value::Decimal(15_000),
        Value::Decimal(20_000),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&dec_mul);
    assert_eq!(rt.tags.get(2), Some(Value::Decimal(30_000)));

    // 1.5 / 2.0 = 0.75
    let dec_div = math_program(
        LadderElementKind::Div,
        Value::Decimal(0),
        Value::Decimal(15_000),
        Value::Decimal(20_000),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let rt = run_ok(&dec_div);
    assert_eq!(rt.tags.get(2), Some(Value::Decimal(7_500)));
}

#[test]
fn math_action_respects_power_flow() {
    let mut program = math_program(
        LadderElementKind::Add,
        Value::Int(42),
        Value::Int(10),
        Value::Int(20),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    program.tags[0] = Tag::new(1, "enable", Value::Bool(false));
    let rt = run_ok(&program);
    assert_eq!(rt.tags.get(2), Some(Value::Int(42)), "rung desligado não escreve");

    let mut rt = rt;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut NoIo).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Int(30)));
}

#[test]
fn division_by_zero_returns_error() {
    for (dest, a, b) in [
        (Value::Int(0), Value::Int(10), Value::Int(0)),
        (Value::Real(0.0), Value::Real(1.0), Value::Real(0.0)),
        (Value::Double(0.0), Value::Double(1.0), Value::Double(0.0)),
        (Value::Decimal(0), Value::Decimal(10_000), Value::Decimal(0)),
    ] {
        for kind in [LadderElementKind::Div, LadderElementKind::Mod] {
            let program = math_program(
                kind,
                dest,
                a,
                b,
                &[Operand::Tag(3), Operand::Tag(4)],
            );
            assert_eq!(
                run_program(&program).err(),
                Some(ScanError::Vm(VmError::DivideByZero)),
                "{kind:?} {a:?} / {b:?}"
            );
        }
    }
}

#[test]
fn math_validation_errors() {
    // Destino precisa ser variável.
    let bad_dest = Program {
        target: TargetSetup::default(),
        tags: vec![Tag::new(1, "enable", Value::Bool(true))],
        functions: vec![],
        rungs: vec![Rung::with_elements(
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
                    LadderElementKind::Add,
                    1,
                    3,
                    0,
                    Some(Operand::Literal(Value::Int(0))),
                )
                .with_args(&[Operand::Literal(Value::Int(1)), Operand::Literal(Value::Int(2))]),
            ],
        )],
    };
    assert_eq!(
        compile(&bad_dest),
        Err(CompileError::MathDestinationMustBeVariable)
    );

    let wrong_count = math_program(
        LadderElementKind::Add,
        Value::Int(0),
        Value::Int(1),
        Value::Int(2),
        &[Operand::Tag(3)],
    );
    assert_eq!(
        compile(&wrong_count),
        Err(CompileError::MathArgumentCount {
            expected: 2,
            got: 1,
        })
    );

    let type_mismatch = math_program(
        LadderElementKind::Add,
        Value::Int(0),
        Value::Real(1.0),
        Value::Int(2),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    assert_eq!(
        compile(&type_mismatch),
        Err(CompileError::MathTypeMismatch {
            index: 0,
            expected: DataType::Int,
            got: DataType::Real,
        })
    );

    let bool_add = math_program(
        LadderElementKind::Add,
        Value::Bool(false),
        Value::Bool(true),
        Value::Bool(false),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    assert_eq!(
        compile(&bool_add),
        Err(CompileError::MathUnsupportedType {
            data_type: DataType::Bool,
        })
    );

    let time_add = math_program(
        LadderElementKind::Add,
        Value::Time(0),
        Value::Time(1),
        Value::Time(2),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    assert_eq!(
        compile(&time_add),
        Err(CompileError::MathUnsupportedType {
            data_type: DataType::Time,
        })
    );
}

#[test]
fn math_instruction_ir_and_catalog() {
    let program = math_program(
        LadderElementKind::Mul,
        Value::Int(0),
        Value::Int(3),
        Value::Int(4),
        &[Operand::Tag(3), Operand::Tag(4)],
    );
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.iter().any(|instr| matches!(
        instr,
        Instr::Math {
            op: MathOp::Mul,
            dest: VarRef::Global(2),
            ..
        }
    )));
    // Literal também viaja no IR.
    let program = math_program(
        LadderElementKind::Add,
        Value::Int(0),
        Value::Int(10),
        Value::Int(0),
        &[Operand::Tag(3), Operand::Literal(Value::Int(5))],
    );
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.iter().any(|instr| matches!(
        instr,
        Instr::Math { op: MathOp::Add, .. }
    )));

    assert_eq!(spec_for(LadderElementKind::Move).unwrap().alias, "MOV");
    assert_eq!(spec_for(LadderElementKind::Add).unwrap().alias, "ADD");
    assert_eq!(spec_for(LadderElementKind::Sub).unwrap().alias, "SUB");
    assert_eq!(spec_for(LadderElementKind::Mul).unwrap().alias, "MUL");
    assert_eq!(spec_for(LadderElementKind::Div).unwrap().alias, "DIV");
    assert_eq!(spec_for(LadderElementKind::Mod).unwrap().alias, "MOD");
}

#[test]
fn math_inside_function_computes_return() {
    // add_fn(a: Int, b: Int) -> Int { return a + b; }
    let mut function = Function::new(100, "add_fn", Some(DataType::Int));
    function.add_param(Param::new(101, "a", DataType::Int)).unwrap();
    function.add_param(Param::new(102, "b", DataType::Int)).unwrap();
    function.add_local(Local::new(103, "sum", Value::Int(0))).unwrap();
    function
        .add_rung(Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    1,
                    0,
                    Some(Operand::Literal(Value::Bool(true))),
                ),
                Element::new(
                    LadderElementKind::Add,
                    1,
                    3,
                    0,
                    Some(Operand::Tag(103)),
                )
                .with_args(&[Operand::Tag(101), Operand::Tag(102)]),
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
                    1,
                    0,
                    Some(Operand::Literal(Value::Bool(true))),
                ),
                Element::new(
                    LadderElementKind::Return,
                    2,
                    3,
                    0,
                    Some(Operand::Tag(103)),
                ),
            ],
        ))
        .unwrap();

    let mut program = Program::new();
    program.add_tag(Tag::new(1, "enable", Value::Bool(true))).unwrap();
    program.add_tag(Tag::new(2, "a", Value::Int(15))).unwrap();
    program.add_tag(Tag::new(3, "b", Value::Int(27))).unwrap();
    program.add_tag(Tag::new(4, "result", Value::Int(0))).unwrap();
    program.add_function(function).unwrap();
    program
        .add_rung(Rung::with_elements(
            3,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    3,
                    1,
                    0,
                    Some(Operand::Tag(1)),
                ),
                Element::new(
                    LadderElementKind::Function,
                    3,
                    3,
                    0,
                    Some(Operand::Tag(4)),
                )
                .with_function(100)
                .with_args(&[Operand::Tag(2), Operand::Tag(3)]),
            ],
        ))
        .unwrap();

    let rt = run_ok(&program);
    assert_eq!(rt.tags.get(4), Some(Value::Int(42)));
}
