use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::{CounterKind, Instr};
use openlogic_core::model::counters::*;
use openlogic_core::model::language::spec_for;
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
const CU: u32 = 2;
const CD: u32 = 3;
const RESET: u32 = 4;
const LOAD: u32 = 5;
const PRESET: u32 = 6;
const Q: u32 = 7;
const QU: u32 = 8;
const QD: u32 = 9;
const CV: u32 = 10;

fn base_tags(preset: i16) -> Vec<Tag> {
    vec![
        Tag::new(ENABLE, "enable", Value::Bool(true)),
        Tag::new(CU, "cu", Value::Bool(false)),
        Tag::new(CD, "cd", Value::Bool(false)),
        Tag::new(RESET, "reset", Value::Bool(false)),
        Tag::new(LOAD, "load", Value::Bool(false)),
        Tag::new(PRESET, "preset", Value::Int(preset)),
        Tag::new(Q, "q", Value::Bool(false)),
        Tag::new(QU, "qu", Value::Bool(false)),
        Tag::new(QD, "qd", Value::Bool(false)),
        Tag::new(CV, "cv", Value::Int(0)),
    ]
}

fn counter_program(kind: LadderElementKind, args: &[Operand], preset: i16) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: base_tags(preset),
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
                Element::new(kind, 1, 3, 0, None).with_args(args),
            ],
        )],
    }
}

fn ctu_args() -> Vec<Operand> {
    vec![
        Operand::Tag(CU),
        Operand::Tag(RESET),
        Operand::Tag(PRESET),
        Operand::Tag(Q),
        Operand::Tag(CV),
    ]
}

fn ctd_args() -> Vec<Operand> {
    vec![
        Operand::Tag(CD),
        Operand::Tag(LOAD),
        Operand::Tag(PRESET),
        Operand::Tag(Q),
        Operand::Tag(CV),
    ]
}

fn ctud_args() -> Vec<Operand> {
    vec![
        Operand::Tag(CU),
        Operand::Tag(CD),
        Operand::Tag(RESET),
        Operand::Tag(LOAD),
        Operand::Tag(PRESET),
        Operand::Tag(QU),
        Operand::Tag(QD),
        Operand::Tag(CV),
    ]
}

fn start(kind: LadderElementKind, args: &[Operand], preset: i16) -> ScanCycle<10> {
    let program = counter_program(kind, args, preset);
    let ir = compile(&program).expect("contador deve compilar");
    ScanCycle::<10>::new(ir).unwrap()
}

fn set<const N: usize>(rt: &mut ScanCycle<N>, id: u32, value: Value) {
    rt.tags.set(id, value).unwrap();
}

fn scan<const N: usize>(rt: &mut ScanCycle<N>) {
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
}

fn pulse<const N: usize>(rt: &mut ScanCycle<N>, id: u32) {
    set(rt, id, Value::Bool(true));
    scan(rt);
    set(rt, id, Value::Bool(false));
    scan(rt);
}

#[test]
fn ctu_counts_rising_edges_and_resets() {
    let mut rt = start(LadderElementKind::Ctu, &ctu_args(), 3);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(false)));

    set(&mut rt, CU, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(1)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(false)));
    // Nível alto contínuo não reconta.
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(1)));

    set(&mut rt, CU, Value::Bool(false));
    scan(&mut rt);
    set(&mut rt, CU, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(2)));
    set(&mut rt, CU, Value::Bool(false));
    scan(&mut rt);

    pulse(&mut rt, CU);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(3)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)), "CV >= PV");

    // Continua contando acima do preset (INT com sinal).
    pulse(&mut rt, CU);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(4)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));

    // Reset zera e tem prioridade sobre borda.
    set(&mut rt, RESET, Value::Bool(true));
    set(&mut rt, CU, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(false)));

    set(&mut rt, RESET, Value::Bool(false));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
}

#[test]
fn ctd_loads_preset_and_counts_down() {
    let mut rt = start(LadderElementKind::Ctd, &ctd_args(), 3);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    // Sem load, CV inicia em 0 e Q é true (CV <= 0).
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));

    set(&mut rt, LOAD, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(3)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(false)));

    set(&mut rt, LOAD, Value::Bool(false));
    scan(&mut rt);
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(2)));
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(1)));
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)), "CV <= 0");
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(-1)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));

    // Load recarrega PV e tem prioridade sobre a borda de CD.
    set(&mut rt, LOAD, Value::Bool(true));
    set(&mut rt, CD, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(3)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(false)));
}

#[test]
fn ctud_counts_up_down_with_reset_and_load() {
    let mut rt = start(LadderElementKind::Ctud, &ctud_args(), 3);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(QU), Some(Value::Bool(false)));
    assert_eq!(rt.tags.get(QD), Some(Value::Bool(true)));

    pulse(&mut rt, CU);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(1)));
    assert_eq!(rt.tags.get(QD), Some(Value::Bool(false)));
    assert_eq!(rt.tags.get(QU), Some(Value::Bool(false)));

    pulse(&mut rt, CU);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(2)));
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(1)));

    // LD carrega PV.
    set(&mut rt, LOAD, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(3)));
    assert_eq!(rt.tags.get(QU), Some(Value::Bool(true)));
    assert_eq!(rt.tags.get(QD), Some(Value::Bool(false)));
    set(&mut rt, LOAD, Value::Bool(false));
    scan(&mut rt);

    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(2)));
    assert_eq!(rt.tags.get(QU), Some(Value::Bool(false)));

    // R tem prioridade sobre LD.
    set(&mut rt, RESET, Value::Bool(true));
    set(&mut rt, LOAD, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    assert_eq!(rt.tags.get(QD), Some(Value::Bool(true)));
    set(&mut rt, RESET, Value::Bool(false));
    set(&mut rt, LOAD, Value::Bool(false));
    scan(&mut rt);

    // Bordas simultâneas de CU e CD se cancelam.
    set(&mut rt, CU, Value::Bool(true));
    set(&mut rt, CD, Value::Bool(true));
    scan(&mut rt);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(0)));
    set(&mut rt, CU, Value::Bool(false));
    set(&mut rt, CD, Value::Bool(false));
    scan(&mut rt);
}

#[test]
fn counters_support_unsigned_types_and_saturate() {
    // CTU com Byte: satura em 255 (não dá a volta).
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 1);
    program.tags[5] = Tag::new(PRESET, "preset", Value::Byte(1));
    program.tags[9] = Tag::new(CV, "cv", Value::Byte(0));
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<10>::new(ir).unwrap();
    rt.run_once(&mut NoIo).unwrap();
    for _ in 0..300 {
        pulse(&mut rt, CU);
    }
    assert_eq!(rt.tags.get(CV), Some(Value::Byte(255)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));

    // CTD com Word: não desce abaixo de 0.
    let mut program = counter_program(LadderElementKind::Ctd, &ctd_args(), 1);
    program.tags[4] = Tag::new(LOAD, "load", Value::Bool(false));
    program.tags[5] = Tag::new(PRESET, "preset", Value::Word(1));
    program.tags[9] = Tag::new(CV, "cv", Value::Word(0));
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<10>::new(ir).unwrap();
    rt.run_once(&mut NoIo).unwrap();
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Word(0)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));
}

#[test]
fn multiple_counters_keep_independent_state() {
    // Dois CTU no mesmo rung: um contado por CU, outro por CD.
    let program = Program {
        target: TargetSetup::default(),
        tags: base_tags(2),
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
                Element::new(LadderElementKind::Ctu, 1, 3, 0, None).with_args(&ctu_args()),
                Element::new(LadderElementKind::Ctu, 1, 6, 0, None).with_args(&[
                    Operand::Tag(CD),
                    Operand::Tag(RESET),
                    Operand::Tag(PRESET),
                    Operand::Literal(Value::Bool(false)),
                    Operand::Tag(CV),
                ]),
            ],
        )],
    };
    // O segundo CTU usa o mesmo CV; use tags separadas para checar estados.
    let mut program = program;
    program.tags.push(Tag::new(11, "cv2", Value::Int(0)));
    program.tags.push(Tag::new(12, "q2", Value::Bool(false)));
    program.rungs[0].elements[2] = Element::new(LadderElementKind::Ctu, 1, 6, 0, None).with_args(&[
        Operand::Tag(CD),
        Operand::Tag(RESET),
        Operand::Tag(PRESET),
        Operand::Tag(12),
        Operand::Tag(11),
    ]);
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<12>::new(ir).unwrap();
    pulse(&mut rt, CU);
    pulse(&mut rt, CU);
    pulse(&mut rt, CD);
    assert_eq!(rt.tags.get(CV), Some(Value::Int(2)));
    assert_eq!(rt.tags.get(11), Some(Value::Int(1)));
    assert_eq!(rt.tags.get(Q), Some(Value::Bool(true)));
    assert_eq!(rt.tags.get(12), Some(Value::Bool(false)));
}

#[test]
fn counter_validation_and_catalog() {
    // Argumentos insuficientes.
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    program.rungs[0].elements[1] = Element::new(LadderElementKind::Ctu, 1, 3, 0, None)
        .with_args(&[Operand::Tag(CU), Operand::Tag(RESET), Operand::Tag(PRESET)]);
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterArgumentCount {
            expected: 5,
            got: 3,
        })
    );

    // Saída precisa ser variável.
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    let mut args = ctu_args();
    args[CTU_Q] = Operand::Literal(Value::Bool(false));
    program.rungs[0].elements[1] =
        Element::new(LadderElementKind::Ctu, 1, 3, 0, None).with_args(&args);
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterOutputMustBeVariable { pin: CTU_Q })
    );

    // Tipo do PV inválido (Real).
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    program.tags[5] = Tag::new(PRESET, "preset", Value::Real(2.5));
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterUnsupportedValueType {
            pin: CTU_PV,
            data_type: DataType::Real,
        })
    );

    // PV e CV precisam ter o mesmo tipo.
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    program.tags[9] = Tag::new(CV, "cv", Value::DInt(0));
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterTypeMismatch {
            pin: CTU_CV,
            expected: DataType::Int,
            got: DataType::DInt,
        })
    );

    // Saída Bool precisa ser Bool.
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    program.tags[6] = Tag::new(Q, "q", Value::Int(0));
    // índice do tag Q é 6 (ENABLE, CU, CD, RESET, LOAD, PRESET, Q)
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterTypeMismatch {
            pin: CTU_Q,
            expected: DataType::Bool,
            got: DataType::Int,
        })
    );

    // Entrada CU precisa ser Bool.
    let mut program = counter_program(LadderElementKind::Ctu, &ctu_args(), 3);
    program.tags[1] = Tag::new(CU, "cu", Value::Int(0));
    assert_eq!(
        compile(&program),
        Err(CompileError::CounterTypeMismatch {
            pin: CTU_CU,
            expected: DataType::Bool,
            got: DataType::Int,
        })
    );

    assert_eq!(spec_for(LadderElementKind::Ctu).unwrap().alias, "CTU");
    assert_eq!(spec_for(LadderElementKind::Ctd).unwrap().alias, "CTD");
    assert_eq!(spec_for(LadderElementKind::Ctud).unwrap().alias, "CTUD");
}

#[test]
fn counter_ir_carries_kind_state_and_pins() {
    let program = counter_program(LadderElementKind::Ctud, &ctud_args(), 3);
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.iter().any(|instr| matches!(
        instr,
        Instr::Counter {
            kind: CounterKind::Ctud,
            state: 0,
            qu: Some(_),
            qd: Some(_),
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

fn ctu_function(function_id: u32, cu_param: u32, q_local: u32, cv_local: u32, name: &str) -> Function {
    Function {
        id: function_id,
        name: name.into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(cu_param, "CU", DataType::Bool)],
        locals: vec![
            Local::new(q_local, "Q", Value::Bool(false)),
            Local::new(cv_local, "CV", Value::Int(0)),
        ],
        rungs: vec![
            Rung::with_elements(
                1,
                vec![
                    always_true_condition(1, 1),
                    Element::new(LadderElementKind::Ctu, 1, 3, 0, None).with_args(&[
                        Operand::Tag(cu_param),
                        Operand::Literal(Value::Bool(false)),
                        Operand::Literal(Value::Int(1)),
                        Operand::Tag(q_local),
                        Operand::Tag(cv_local),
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
                        Some(Operand::Tag(cv_local)),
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
fn counters_inside_function_have_independent_state_per_call_site() {
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "cu1", Value::Bool(false)),
            Tag::new(2, "cu2", Value::Bool(false)),
            Tag::new(3, "cv1", Value::Int(0)),
            Tag::new(4, "cv2", Value::Int(0)),
        ],
        functions: vec![ctu_function(100, 600, 601, 602, "count_cu")],
        rungs: vec![call_rung(1, 100, 1, 3), call_rung(2, 100, 2, 4)],
    };
    let ir = compile(&program).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = NoIo;

    // Pulso em cu1 duas vezes.
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Int(2)));
    assert_eq!(rt.tags.get(4), Some(Value::Int(0)));

    // Um pulso em cu2 não afeta o contador de cu1.
    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    rt.tags.set(2, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Int(2)));
    assert_eq!(rt.tags.get(4), Some(Value::Int(1)));
}
