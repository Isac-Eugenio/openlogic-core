use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{Instr, TimerKind};
use openlogic_core::model::language::spec_for;
use openlogic_core::model::timers::*;
use openlogic_core::model::{
    DataType, Element, GpioConfig, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup,
    Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle};

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: GpioConfig) -> bool {
        false
    }
    fn write(&mut self, _: GpioConfig, _: bool) {}
}

const ENABLE: u32 = 1;
const IN: u32 = 2;
const PT: u32 = 3;
const Q: u32 = 4;
const ET: u32 = 5;

fn timer_program(kind: LadderElementKind, pt_ms: u32) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(ENABLE, "enable", Value::Bool(true)),
            Tag::new(IN, "in", Value::Bool(false)),
            Tag::new(PT, "pt", Value::Time(pt_ms)),
            Tag::new(Q, "q", Value::Bool(false)),
            Tag::new(ET, "et", Value::Time(0)),
        ],
        functions: vec![],
        rungs: vec![Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    1,
                    0,
                    Some(Operand::Tag(ENABLE)),
                ),
                Element::new(kind, 1, 3, 0, None).with_args(&[
                    Operand::Tag(IN),
                    Operand::Tag(PT),
                    Operand::Tag(Q),
                    Operand::Tag(ET),
                ]),
            ],
        )],
    }
}

fn start(kind: LadderElementKind, pt_ms: u32) -> ScanCycle<8> {
    let ir = compile(&timer_program(kind, pt_ms)).expect("timer deve compilar");
    ScanCycle::<8>::new(ir).unwrap()
}

fn run(rt: &mut ScanCycle<8>, dt_ms: u32) {
    let mut io = NoIo;
    rt.run_once_with_dt(&mut io, dt_ms).unwrap();
}

fn set(rt: &mut ScanCycle<8>, id: u32, value: Value) {
    rt.tags.set(id, value).unwrap();
}

fn q(rt: &ScanCycle<8>) -> Value {
    rt.tags.get(Q).unwrap()
}

fn et(rt: &ScanCycle<8>) -> Value {
    rt.tags.get(ET).unwrap()
}

#[test]
fn ton_delays_on_and_resets_when_input_falls() {
    let mut rt = start(LadderElementKind::Ton, 1000);
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));

    // Borda de subida inicia a contagem em 0; o dt da chamada de início não conta.
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));

    run(&mut rt, 400);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(400));

    run(&mut rt, 600);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(1000));

    // ET satura em PT.
    run(&mut rt, 500);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(1000));

    // IN falso zera ET e Q.
    set(&mut rt, IN, Value::Bool(false));
    run(&mut rt, 100);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));

    // Novo pulso recomeça do zero.
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    run(&mut rt, 300);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(300));

    // PT = 0 torna Q true imediatamente quando IN = true.
    let mut rt = start(LadderElementKind::Ton, 0);
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));
}

#[test]
fn tof_delays_off_after_input_falls() {
    let mut rt = start(LadderElementKind::Tof, 1000);
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false), "sem pulso inicial");
    assert_eq!(et(&rt), Value::Time(0));

    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));

    // Transição para false inicia o atraso de desligamento.
    set(&mut rt, IN, Value::Bool(false));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));

    run(&mut rt, 400);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(400));

    run(&mut rt, 600);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(1000));

    run(&mut rt, 500);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(1000));

    // IN true novamente liga Q imediatamente e zera ET.
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 100);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));

    // PT = 0 desliga imediatamente na queda de IN.
    set(&mut rt, PT, Value::Time(0));
    run(&mut rt, 0);
    set(&mut rt, IN, Value::Bool(false));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));
}

#[test]
fn tp_generates_fixed_pulse_and_ignores_retrigger_while_active() {
    let mut rt = start(LadderElementKind::Tp, 1000);
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));

    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));

    run(&mut rt, 400);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(400));

    // IN cai durante o pulso; o pulso continua até PT.
    set(&mut rt, IN, Value::Bool(false));
    run(&mut rt, 300);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(700));

    // Nova borda de subida durante o pulso é ignorada e o pulso segue contando.
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 100);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(800));

    run(&mut rt, 200);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(1000));

    run(&mut rt, 500);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(1000));

    // Precisa cair e subir de novo para novo pulso.
    set(&mut rt, IN, Value::Bool(false));
    run(&mut rt, 0);
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(true));
    assert_eq!(et(&rt), Value::Time(0));

    // PT = 0: pulso de duração zero.
    let mut rt = start(LadderElementKind::Tp, 0);
    set(&mut rt, IN, Value::Bool(true));
    run(&mut rt, 0);
    assert_eq!(q(&rt), Value::Bool(false));
    assert_eq!(et(&rt), Value::Time(0));
}

#[test]
fn timers_keep_independent_state_and_respect_power_flow() {
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "enable", Value::Bool(true)),
            Tag::new(2, "in1", Value::Bool(false)),
            Tag::new(3, "pt1", Value::Time(1000)),
            Tag::new(4, "q1", Value::Bool(false)),
            Tag::new(5, "et1", Value::Time(0)),
            Tag::new(6, "in2", Value::Bool(false)),
            Tag::new(7, "pt2", Value::Time(500)),
            Tag::new(8, "q2", Value::Bool(false)),
            Tag::new(9, "et2", Value::Time(0)),
        ],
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
                Element::new(LadderElementKind::Ton, 1, 3, 0, None).with_args(&[
                    Operand::Tag(2),
                    Operand::Tag(3),
                    Operand::Tag(4),
                    Operand::Tag(5),
                ]),
                Element::new(LadderElementKind::Ton, 1, 6, 0, None).with_args(&[
                    Operand::Tag(6),
                    Operand::Tag(7),
                    Operand::Tag(8),
                    Operand::Tag(9),
                ]),
            ],
        )],
    };
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<10>::new(ir).unwrap();
    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.tags.set(6, Value::Bool(true)).unwrap();
    let mut io = NoIo;
    rt.run_once_with_dt(&mut io, 0).unwrap();
    rt.run_once_with_dt(&mut io, 500).unwrap();
    assert_eq!(rt.tags.get(8), Some(Value::Bool(true)));
    assert_eq!(rt.tags.get(9), Some(Value::Time(500)));
    assert_eq!(rt.tags.get(4), Some(Value::Bool(false)));
    assert_eq!(rt.tags.get(5), Some(Value::Time(500)));

    // Rung desenergizado não executa temporizador e mantém saídas/estado.
    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once_with_dt(&mut io, 1000).unwrap();
    assert_eq!(rt.tags.get(5), Some(Value::Time(500)));
    assert_eq!(rt.tags.get(4), Some(Value::Bool(false)));
}

#[test]
fn timer_validation_errors_and_catalog() {
    // Argumentos insuficientes.
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.rungs[0].elements[1] = Element::new(LadderElementKind::Ton, 1, 3, 0, None).with_args(
        &[Operand::Tag(IN), Operand::Tag(PT), Operand::Tag(Q)],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerArgumentCount {
            expected: 4,
            got: 3,
        })
    );

    // IN precisa ser Bool.
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.tags[1] = Tag::new(IN, "in", Value::Int(0));
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerTypeMismatch {
            pin: TIMER_IN,
            expected: DataType::Bool,
            got: DataType::Int,
        })
    );

    // PT precisa ser Time.
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.tags[2] = Tag::new(PT, "pt", Value::Int(1000));
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerTypeMismatch {
            pin: TIMER_PT,
            expected: DataType::Time,
            got: DataType::Int,
        })
    );

    // Q precisa ser variável Bool.
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.tags[3] = Tag::new(Q, "q", Value::Int(0));
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerTypeMismatch {
            pin: TIMER_Q,
            expected: DataType::Bool,
            got: DataType::Int,
        })
    );

    let mut args = vec![
        Operand::Tag(IN),
        Operand::Tag(PT),
        Operand::Literal(Value::Bool(false)),
        Operand::Tag(ET),
    ];
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.rungs[0].elements[1] =
        Element::new(LadderElementKind::Ton, 1, 3, 0, None).with_args(&args);
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerOutputMustBeVariable { pin: TIMER_Q })
    );

    // ET precisa ser variável Time.
    args[2] = Operand::Tag(Q);
    args[3] = Operand::Literal(Value::Time(0));
    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.rungs[0].elements[1] =
        Element::new(LadderElementKind::Ton, 1, 3, 0, None).with_args(&args);
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerOutputMustBeVariable { pin: TIMER_ET })
    );

    let mut program = timer_program(LadderElementKind::Ton, 1000);
    program.tags[4] = Tag::new(ET, "et", Value::Int(0));
    assert_eq!(
        compile(&program),
        Err(CompileError::TimerTypeMismatch {
            pin: TIMER_ET,
            expected: DataType::Time,
            got: DataType::Int,
        })
    );

    assert_eq!(spec_for(LadderElementKind::Ton).unwrap().alias, "TON");
    assert_eq!(spec_for(LadderElementKind::Tof).unwrap().alias, "TOF");
    assert_eq!(spec_for(LadderElementKind::Tp).unwrap().alias, "TP");
}

#[test]
fn timer_ir_roundtrip() {
    let program = timer_program(LadderElementKind::Tp, 250);
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.iter().any(|instr| matches!(
        instr,
        Instr::Timer {
            kind: TimerKind::Tp,
            state: 0,
            ..
        }
    )));
    let bytes = ir.to_bytes().unwrap();
    let decoded = openlogic_core::ir::IrProgram::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, ir);
}
