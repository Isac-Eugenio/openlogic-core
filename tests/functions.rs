use openlogic_core::compile::{CompileError, compile};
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

fn always_true(rung: u32, col: u16) -> Element {
    Element::new(
        LadderElementKind::Equal,
        rung,
        col,
        0,
        Some(Operand::Literal(Value::Int(1))),
    )
    .with_rhs(Operand::Literal(Value::Int(1)))
}

fn call(
    rung: u32,
    function: u32,
    dest: Option<Operand>,
    args: &[Operand],
) -> Element {
    Element::new(LadderElementKind::Function, rung, 5, 0, dest)
        .with_function(function)
        .with_args(args)
}

fn return_element(rung: u32, value: Option<Operand>) -> Element {
    Element::new(LadderElementKind::Return, rung, 9, 0, value)
}

fn run(program: &Program) -> ScanCycle<32> {
    let ir = compile(program).unwrap();
    ScanCycle::<32>::new(ir).unwrap()
}

fn with_function(mut program: Program, function: Function) -> Program {
    program.functions.push(function);
    program
}

fn identity_program() -> Program {
    let function = Function {
        id: 100,
        name: "identity".into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(1000, "x", DataType::Int)],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                return_element(1, Some(Operand::Tag(1000))),
            ],
        }],
    };

    let mut program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "enabled", Value::Bool(false)),
            Tag::new(2, "input", Value::Int(7)),
            Tag::new(3, "output", Value::Int(0)),
        ],
        functions: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    0,
                    0,
                    Some(Operand::Tag(1)),
                ),
                call(1, 100, Some(Operand::Tag(3)), &[Operand::Tag(2)]),
            ],
        }],
    };
    program = with_function(program, function);
    program
}

#[test]
fn conditional_call_passes_parameters_and_stores_return() {
    let mut rt = run(&identity_program());
    let mut io = NoIo;

    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Int(0)), "CALL desabilitado não executa");

    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Int(7)));

    rt.tags.set(2, Value::Int(42)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Int(42)));

    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.tags.set(2, Value::Int(99)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(
        rt.tags.get(3),
        Some(Value::Int(42)),
        "CALL desabilitado não altera o destino"
    );
}

#[test]
fn function_without_return_can_modify_globals() {
    let function = Function {
        id: 101,
        name: "drive_lamp".into(),
        return_type: None,
        params: vec![Param::new(1010, "value", DataType::Bool)],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    0,
                    0,
                    Some(Operand::Tag(1010)),
                ),
                Element::new(
                    LadderElementKind::Coil,
                    1,
                    5,
                    0,
                    Some(Operand::Tag(2)),
                ),
            ],
        }],
    };
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "cmd", Value::Bool(false)),
            Tag::new(2, "lamp", Value::Bool(false)),
        ],
        functions: vec![function],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                call(1, 101, None, &[Operand::Tag(1)]),
            ],
        }],
    };

    let mut rt = run(&program);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(false)));

    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(true)));

    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(false)));
}

#[test]
fn locals_are_reset_on_every_call() {
    let function = Function {
        id: 103,
        name: "temporary_latch".into(),
        return_type: None,
        params: vec![Param::new(1100, "input", DataType::Bool)],
        locals: vec![Local::new(1101, "tmp", Value::Bool(false))],
        rungs: vec![
            Rung {
                id: 1,
                elements: vec![
                    Element::new(
                        LadderElementKind::NormalOpen,
                        1,
                        0,
                        0,
                        Some(Operand::Tag(1100)),
                    ),
                    Element::new(
                        LadderElementKind::SetBool,
                        1,
                        5,
                        0,
                        Some(Operand::Tag(1101)),
                    ),
                ],
            },
            Rung {
                id: 2,
                elements: vec![
                    Element::new(
                        LadderElementKind::NormalOpen,
                        2,
                        0,
                        0,
                        Some(Operand::Tag(1101)),
                    ),
                    Element::new(
                        LadderElementKind::Coil,
                        2,
                        5,
                        0,
                        Some(Operand::Tag(2)),
                    ),
                ],
            },
        ],
    };
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "cmd", Value::Bool(false)),
            Tag::new(2, "lamp", Value::Bool(false)),
        ],
        functions: vec![function],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                call(1, 103, None, &[Operand::Tag(1)]),
            ],
        }],
    };

    let mut rt = run(&program);
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(true)));

    rt.tags.set(1, Value::Bool(false)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(
        rt.tags.get(2),
        Some(Value::Bool(false)),
        "local não pode manter estado entre chamadas"
    );
}

#[test]
fn function_can_call_another_function_through_local() {
    let inner = Function {
        id: 104,
        name: "inner".into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(1200, "x", DataType::Int)],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                return_element(1, Some(Operand::Tag(1200))),
            ],
        }],
    };
    let outer = Function {
        id: 105,
        name: "outer".into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(1210, "x", DataType::Int)],
        locals: vec![Local::new(1211, "tmp", Value::Int(0))],
        rungs: vec![
            Rung {
                id: 1,
                elements: vec![
                    always_true(1, 0),
                    call(1, 104, Some(Operand::Tag(1211)), &[Operand::Tag(1210)]),
                ],
            },
            Rung {
                id: 2,
                elements: vec![
                    always_true(2, 0),
                    return_element(2, Some(Operand::Tag(1211))),
                ],
            },
        ],
    };
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "input", Value::Int(55)),
            Tag::new(2, "output", Value::Int(0)),
        ],
        functions: vec![inner, outer],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                call(1, 105, Some(Operand::Tag(2)), &[Operand::Tag(1)]),
            ],
        }],
    };

    let mut rt = run(&program);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Int(55)));
}

#[test]
fn undeclared_runtime_return_is_none_and_keeps_destination() {
    let function = Function {
        id: 106,
        name: "maybe_return".into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(1300, "enabled", DataType::Bool)],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                Element::new(
                    LadderElementKind::NormalOpen,
                    1,
                    0,
                    0,
                    Some(Operand::Tag(1300)),
                ),
                return_element(1, Some(Operand::Literal(Value::Int(99)))),
            ],
        }],
    };
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "trigger", Value::Bool(false)),
            Tag::new(2, "output", Value::Int(0)),
        ],
        functions: vec![function],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                call(1, 106, Some(Operand::Tag(2)), &[Operand::Tag(1)]),
            ],
        }],
    };

    let mut rt = run(&program);
    let mut io = NoIo;
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Int(0)), "None não altera destino");

    rt.tags.set(2, Value::Int(5)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Int(5)));

    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Int(99)));
}

#[test]
fn series_conditions_and_multiple_actions_share_power() {
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "a", Value::Bool(false)),
            Tag::new(2, "b", Value::Bool(false)),
            Tag::new(3, "series", Value::Bool(false)),
            Tag::new(4, "first", Value::Bool(false)),
            Tag::new(5, "second", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![
            Rung {
                id: 1,
                elements: vec![
                    Element::new(
                        LadderElementKind::NormalOpen,
                        1,
                        0,
                        0,
                        Some(Operand::Tag(1)),
                    ),
                    Element::new(
                        LadderElementKind::NormalOpen,
                        1,
                        1,
                        0,
                        Some(Operand::Tag(2)),
                    ),
                    Element::new(
                        LadderElementKind::Coil,
                        1,
                        5,
                        0,
                        Some(Operand::Tag(3)),
                    ),
                ],
            },
            Rung {
                id: 2,
                elements: vec![
                    Element::new(
                        LadderElementKind::NormalOpen,
                        2,
                        0,
                        0,
                        Some(Operand::Tag(1)),
                    ),
                    Element::new(
                        LadderElementKind::Coil,
                        2,
                        5,
                        0,
                        Some(Operand::Tag(4)),
                    ),
                    Element::new(
                        LadderElementKind::Coil,
                        2,
                        6,
                        0,
                        Some(Operand::Tag(5)),
                    ),
                ],
            },
        ],
    };

    let mut rt = run(&program);
    let mut io = NoIo;
    rt.tags.set(1, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(false)));
    assert_eq!(rt.tags.get(4), Some(Value::Bool(true)));
    assert_eq!(rt.tags.get(5), Some(Value::Bool(true)));

    rt.tags.set(2, Value::Bool(true)).unwrap();
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(3), Some(Value::Bool(true)));
}

fn single_function_program(function: Function) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "value", Value::Int(0)),
            Tag::new(2, "flag", Value::Bool(false)),
        ],
        functions: vec![function],
        rungs: vec![],
    }
}

#[test]
fn compile_rejects_invalid_function_shapes() {
    let mut recursive = Function {
        id: 200,
        name: "recursive".into(),
        return_type: None,
        params: vec![],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                call(1, 200, None, &[]),
            ],
        }],
    };
    assert_eq!(
        compile(&single_function_program(recursive.clone())).unwrap_err(),
        CompileError::CallCycle
    );

    recursive.rungs = vec![Rung {
        id: 1,
        elements: vec![return_element(1, Some(Operand::Literal(Value::Int(1))))],
    }];
    assert_eq!(
        compile(&single_function_program(recursive)).unwrap_err(),
        CompileError::UnexpectedReturnValue
    );

    let unknown = Function::new(201, "caller", None);
    let mut program = single_function_program(unknown);
    program.rungs = vec![Rung {
        id: 1,
        elements: vec![
            always_true(1, 0),
            call(1, 999, None, &[]),
        ],
    }];
    assert_eq!(
        compile(&program).unwrap_err(),
        CompileError::UnknownFunction(999)
    );

    let mut program = single_function_program(Function::new(202, "noop", None));
    program.rungs = vec![Rung {
        id: 1,
        elements: vec![return_element(1, None)],
    }];
    assert_eq!(
        compile(&program).unwrap_err(),
        CompileError::ReturnOutsideFunction
    );
}

#[test]
fn compile_validates_call_arguments_and_return_types() {
    let function = Function {
        id: 203,
        name: "takes_int".into(),
        return_type: Some(DataType::Int),
        params: vec![Param::new(2030, "x", DataType::Int)],
        locals: vec![],
        rungs: vec![Rung {
            id: 1,
            elements: vec![
                always_true(1, 0),
                return_element(1, Some(Operand::Tag(2030))),
            ],
        }],
    };

    let mut program = single_function_program(function.clone());
    program.rungs = vec![Rung {
        id: 1,
        elements: vec![
            always_true(1, 0),
            call(1, 203, Some(Operand::Tag(1)), &[]),
        ],
    }];
    assert_eq!(
        compile(&program).unwrap_err(),
        CompileError::ArgumentCountMismatch {
            expected: 1,
            got: 0
        }
    );

    let mut program = single_function_program(function.clone());
    program.rungs = vec![Rung {
        id: 1,
        elements: vec![
            always_true(1, 0),
            call(1, 203, Some(Operand::Tag(1)), &[Operand::Tag(2)]),
        ],
    }];
    assert_eq!(
        compile(&program).unwrap_err(),
        CompileError::ArgumentTypeMismatch {
            index: 0,
            expected: DataType::Int,
            got: DataType::Bool
        }
    );

    let mut program = single_function_program(function.clone());
    program.rungs = vec![Rung {
        id: 1,
        elements: vec![
            always_true(1, 0),
            call(1, 203, Some(Operand::Tag(2)), &[Operand::Tag(1)]),
        ],
    }];
    assert_eq!(
        compile(&program).unwrap_err(),
        CompileError::CallDestinationTypeMismatch {
            expected: DataType::Int,
            got: DataType::Bool
        }
    );

    let mut bad_return = function.clone();
    bad_return.rungs[0].elements[1] =
        return_element(1, Some(Operand::Literal(Value::Bool(true))));
    assert_eq!(
        compile(&single_function_program(bad_return)).unwrap_err(),
        CompileError::ReturnTypeMismatch {
            expected: DataType::Int,
            got: DataType::Bool
        }
    );

    let mut missing_return = function.clone();
    missing_return.rungs[0].elements[1] = return_element(1, None);
    assert_eq!(
        compile(&single_function_program(missing_return)).unwrap_err(),
        CompileError::MissingReturnValue
    );

    let mut unit_with_dest = single_function_program(Function::new(204, "unit", None));
    unit_with_dest.rungs = vec![Rung {
        id: 1,
        elements: vec![
            always_true(1, 0),
            call(1, 204, Some(Operand::Tag(1)), &[]),
        ],
    }];
    assert_eq!(
        compile(&unit_with_dest).unwrap_err(),
        CompileError::UnexpectedReturnValue
    );

    let mut duplicate = single_function_program(Function::new(205, "a", None));
    duplicate.functions.push(Function::new(205, "b", None));
    assert_eq!(
        compile(&duplicate).unwrap_err(),
        CompileError::DuplicateFunction(205)
    );
}
