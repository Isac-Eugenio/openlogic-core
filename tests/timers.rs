use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{Instr, TimerKind};
use openlogic_core::model::language::spec_for;
use openlogic_core::model::timers::*;
use openlogic_core::model::{
    DataType, Element, Function, GpioConfig, LadderElementKind, Local, Operand, Param, Program,
    Rung, Tag, TargetSetup, Value,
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

fn always_true_condition(rung_id: u32, col: u16) -> Element {
    Element::new(
        LadderElementKind::NormalOpen,
        rung_id,
        col,
        0,
        Some(Operand::Literal(Value::Bool(true))),
    )
}

fn ton_function(function_id: u32, param_id: u32, q_local: u32, et_local: u32, name: &str) -> Function {
    Function {
        id: function_id,
        name: name.into(),
        return_type: Some(DataType::Time),
        params: vec![Param::new(param_id, "IN", DataType::Bool)],
        locals: vec![
            Local::new(q_local, "Q", Value::Bool(false)),
            Local::new(et_local, "ET", Value::Time(0)),
        ],
        rungs: vec![
            Rung::with_elements(
                1,
                vec![
                    always_true_condition(1, 1),
                    Element::new(LadderElementKind::Ton, 1, 3, 0, None).with_args(&[
                        Operand::Tag(param_id),
                        Operand::Literal(Value::Time(1000)),
                        Operand::Tag(q_local),
                        Operand::Tag(et_local),
                    ]),
                ],
            ),
            Rung::with_elements(
                2,
                vec![
                    always_true_condition(2, 1),
                    Element::new(
                        LadderElementKind::Return,
                        2,
                        3,
                        0,
                        Some(Operand::Tag(et_local)),
                    ),
                ],
            ),
        ],
    }
}

fn call_rung(rung_id: u32, function_id: u32, input: u32, dest: u32) -> Rung {
    Rung::with_elements(
        rung_id,
        vec![
            always_true_condition(rung_id, 1),
            Element::new(
                LadderElementKind::Function,
                rung_id,
                3,
                0,
                Some(Operand::Tag(dest)),
            )
            .with_function(function_id)
            .with_args(&[Operand::Tag(input)]),
        ],
    )
}

#[test]
fn timers_inside_function_have_independent_state_per_call_site() {
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "in1", Value::Bool(false)),
            Tag::new(2, "in2", Value::Bool(false)),
            Tag::new(3, "et1", Value::Time(0)),
            Tag::new(4, "et2", Value::Time(0)),
        ],
        functions: vec![ton_function(100, 500, 501, 502, "ton_et")],
        rungs: vec![call_rung(1, 100, 1, 3), call_rung(2, 100, 2, 4)],
    };
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;

    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once_with_dt(&mut io, 0).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(0)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(0)));

    rt.run_once_with_dt(&mut io, 400).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(400)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(0)));

    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.run_once_with_dt(&mut io, 200).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(600)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(0)), "segunda instância inicia em 0");

    rt.run_once_with_dt(&mut io, 400).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(1000)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(400)));
}

#[test]
fn nested_function_instances_keep_inner_timer_state_separate() {
    let inner = ton_function(101, 510, 511, 512, "inner_ton");
    // outer(IN) chama inner(IN) e retorna o ET.
    let outer = Function {
        id: 102,
        name: "outer_ton".into(),
        return_type: Some(DataType::Time),
        params: vec![Param::new(520, "IN", DataType::Bool)],
        locals: vec![Local::new(521, "Res", Value::Time(0))],
        rungs: vec![
            Rung::with_elements(
                1,
                vec![
                    always_true_condition(1, 1),
                    Element::new(
                        LadderElementKind::Function,
                        1,
                        3,
                        0,
                        Some(Operand::Tag(521)),
                    )
                    .with_function(101)
                    .with_args(&[Operand::Tag(520)]),
                ],
            ),
            Rung::with_elements(
                2,
                vec![
                    always_true_condition(2, 1),
                    Element::new(
                        LadderElementKind::Return,
                        2,
                        3,
                        0,
                        Some(Operand::Tag(521)),
                    ),
                ],
            ),
        ],
    };
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "in1", Value::Bool(false)),
            Tag::new(2, "in2", Value::Bool(false)),
            Tag::new(3, "et1", Value::Time(0)),
            Tag::new(4, "et2", Value::Time(0)),
        ],
        functions: vec![inner, outer],
        rungs: vec![call_rung(1, 102, 1, 3), call_rung(2, 102, 2, 4)],
    };
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once_with_dt(&mut io, 0).unwrap();
    rt.run_once_with_dt(&mut io, 300).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(300)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(0)));

    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.run_once_with_dt(&mut io, 100).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Time(400)));
    assert_eq!(rt.tags.get(4), Some(Value::Time(0)), "inner da 2ª instância começa do zero");
}
