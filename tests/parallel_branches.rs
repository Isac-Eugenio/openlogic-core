use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::Instr;
use openlogic_core::model::{
    Element, GpioConfig, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup, Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle};

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: GpioConfig) -> bool {
        false
    }

    fn write(&mut self, _: GpioConfig, _: bool) {}
}

fn contact(tag: u32, rung: u32, col: u16, row: u16) -> Element {
    Element::new(
        LadderElementKind::NormalOpen,
        rung,
        col,
        row,
        Some(Operand::Tag(tag)),
    )
}

fn coil(tag: u32, rung: u32, col: u16, row: u16) -> Element {
    Element::new(
        LadderElementKind::Coil,
        rung,
        col,
        row,
        Some(Operand::Tag(tag)),
    )
}

/// OR estrutural: sem operandos/args = junção de ramos paralelos.
fn merge_or(rung: u32, col: u16, row: u16) -> Element {
    Element::new(LadderElementKind::Or, rung, col, row, None)
}

fn bool_program(tag_count: u32, elements: Vec<Element>) -> Program {
    let tags = (1..=tag_count)
        .map(|id| Tag::new(id, format!("t{id}"), Value::Bool(false)))
        .collect();
    Program {
        target: TargetSetup::default(),
        tags,
        functions: vec![],
        rungs: vec![Rung::with_elements(1, elements)],
    }
}

fn eval(program: &Program, inputs: &[(u32, bool)]) -> Vec<Value> {
    let ir = compile(program).unwrap();
    let mut rt = ScanCycle::<32>::new(ir).unwrap();
    let mut io = NoIo;
    for &(id, value) in inputs {
        rt.tags.set(id, Value::Bool(value)).unwrap();
    }
    rt.run_once(&mut io).unwrap();
    program
        .tags
        .iter()
        .map(|tag| rt.tags.get(tag.id).unwrap())
        .collect()
}

fn output(program: &Program, inputs: &[(u32, bool)]) -> bool {
    matches!(eval(program, inputs).last(), Some(Value::Bool(true)))
}

fn all_bits(count: u32) -> impl Iterator<Item = Vec<bool>> {
    (0u32..(1u32 << count)).map(move |mask| {
        (0..count).map(|bit| (mask & (1 << bit)) != 0).collect()
    })
}

#[test]
fn simple_parallel_or_drives_coil() {
    // (A OR B) -> K
    let program = bool_program(
        3,
        vec![
            coil(3, 1, 5, 0),
            contact(2, 1, 1, 1),
            contact(1, 1, 1, 0),
            merge_or(1, 3, 0),
        ],
    );
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.contains(&Instr::Or), "IR deve conter OR");
    for a in [false, true] {
        for b in [false, true] {
            let inputs = [(1, a), (2, b), (3, false)];
            assert_eq!(
                output(&program, &inputs),
                a || b,
                "A={a} B={b}"
            );
        }
    }
}

#[test]
fn parallel_then_series_truth_table() {
    // (A OR B) AND C -> K
    let program = bool_program(
        4,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            merge_or(1, 3, 0),
            contact(3, 1, 5, 0),
            coil(4, 1, 7, 0),
        ],
    );
    for bits in all_bits(3) {
        let (a, b, c) = (bits[0], bits[1], bits[2]);
        let inputs = [(1, a), (2, b), (3, c), (4, false)];
        assert_eq!(output(&program, &inputs), (a || b) && c, "A={a} B={b} C={c}");
    }
}

#[test]
fn series_then_parallel_truth_table() {
    // A AND (B OR C) -> K
    let program = bool_program(
        4,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 3, 0),
            contact(3, 1, 3, 1),
            merge_or(1, 5, 0),
            coil(4, 1, 7, 0),
        ],
    );
    let ir = compile(&program).unwrap();
    assert!(ir.rungs[0].code.contains(&Instr::Or));
    for bits in all_bits(3) {
        let (a, b, c) = (bits[0], bits[1], bits[2]);
        let inputs = [(1, a), (2, b), (3, c), (4, false)];
        assert_eq!(output(&program, &inputs), a && (b || c), "A={a} B={b} C={c}");
    }
}

#[test]
fn parallel_branches_with_series_contacts_each() {
    // (A AND B) OR (C AND D) -> K
    let program = bool_program(
        5,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 3, 0),
            contact(3, 1, 1, 1),
            contact(4, 1, 3, 1),
            merge_or(1, 5, 0),
            coil(5, 1, 7, 0),
        ],
    );
    for bits in all_bits(4) {
        let (a, b, c, d) = (bits[0], bits[1], bits[2], bits[3]);
        let inputs = [(1, a), (2, b), (3, c), (4, d), (5, false)];
        let expected = (a && b) || (c && d);
        assert_eq!(output(&program, &inputs), expected, "A={a} B={b} C={c} D={d}");
    }
}

#[test]
fn sequential_parallel_branches_reuse_lane() {
    // (A OR B) AND (C OR D) -> K
    let program = bool_program(
        5,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            merge_or(1, 3, 0),
            contact(3, 1, 5, 0),
            contact(4, 1, 5, 1),
            merge_or(1, 7, 0),
            coil(5, 1, 9, 0),
        ],
    );
    for bits in all_bits(4) {
        let (a, b, c, d) = (bits[0], bits[1], bits[2], bits[3]);
        let inputs = [(1, a), (2, b), (3, c), (4, d), (5, false)];
        let expected = (a || b) && (c || d);
        assert_eq!(output(&program, &inputs), expected, "A={a} B={b} C={c} D={d}");
    }
}

#[test]
fn nested_parallel_branch_truth_table() {
    // A AND (B OR (C AND (D OR E))) -> K
    let program = bool_program(
        6,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 3, 0),
            contact(3, 1, 3, 1),
            contact(4, 1, 5, 1),
            contact(5, 1, 5, 2),
            merge_or(1, 7, 1),
            merge_or(1, 9, 0),
            coil(6, 1, 11, 0),
        ],
    );
    for bits in all_bits(5) {
        let (a, b, c, d, e) = (bits[0], bits[1], bits[2], bits[3], bits[4]);
        let inputs = [(1, a), (2, b), (3, c), (4, d), (5, e), (6, false)];
        let expected = a && (b || (c && (d || e)));
        assert_eq!(
            output(&program, &inputs),
            expected,
            "A={a} B={b} C={c} D={d} E={e}"
        );
    }
}

#[test]
fn multiple_actions_share_parallel_power() {
    // (A OR B) -> M (Coil) e S (SetBool)
    let set = Element::new(
        LadderElementKind::SetBool,
        1,
        7,
        0,
        Some(Operand::Tag(4)),
    );
    let program = bool_program(
        4,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            merge_or(1, 3, 0),
            coil(3, 1, 5, 0),
            set,
        ],
    );
    let values = eval(&program, &[(1, false), (2, true)]);
    assert_eq!(values[2], Value::Bool(true));
    assert_eq!(values[3], Value::Bool(true));
}

#[test]
fn branch_without_merge_is_rejected() {
    let program = bool_program(
        3,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            coil(3, 1, 3, 0),
        ],
    );
    assert_eq!(compile(&program), Err(CompileError::UnclosedBranch { row: 1 }));
}

#[test]
fn merge_without_branch_is_rejected() {
    let program = bool_program(
        3,
        vec![contact(1, 1, 1, 0), merge_or(1, 3, 0), coil(2, 1, 5, 0)],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::MergeWithoutBranch { row: 0, col: 3 })
    );
}

#[test]
fn branch_element_at_merge_column_is_rejected() {
    let program = bool_program(
        4,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            merge_or(1, 3, 0),
            contact(3, 1, 3, 1),
            coil(4, 1, 5, 0),
        ],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::BranchElementAfterMerge { row: 1, col: 3 })
    );
}

#[test]
fn action_in_branch_is_rejected() {
    let program = bool_program(
        3,
        vec![contact(1, 1, 1, 0), coil(2, 1, 3, 1), coil(3, 1, 5, 0)],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::ActionInBranch { row: 1 })
    );
}

#[test]
fn element_after_action_is_rejected() {
    let program = bool_program(
        4,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 1),
            merge_or(1, 3, 0),
            coil(3, 1, 5, 0),
            contact(4, 1, 7, 0),
        ],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::ElementAfterAction { row: 0, col: 7 })
    );
}

#[test]
fn duplicate_cell_is_rejected() {
    let program = bool_program(
        3,
        vec![
            contact(1, 1, 1, 0),
            contact(2, 1, 1, 0),
            contact(3, 1, 1, 1),
        ],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::DuplicateCell { row: 0, col: 1 })
    );
}

#[test]
fn skipped_lane_is_rejected() {
    let program = bool_program(
        2,
        vec![contact(1, 1, 1, 0), contact(2, 1, 1, 2)],
    );
    assert_eq!(
        compile(&program),
        Err(CompileError::SkippedLane { row: 2 })
    );
}
