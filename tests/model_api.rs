use openlogic_core::model::{
    DataType, Element, Function, LadderElementKind, Local, ModelError, Operand, Param, Program,
    Rung, Tag, Value,
};

#[test]
fn program_constructors_and_target() {
    let program = Program::new();
    assert_eq!(program, Program::default());
    assert!(program.tags().is_empty());
    assert!(program.functions().is_empty());
    assert!(program.rungs().is_empty());

    let program = Program::with_target(openlogic_core::model::TargetSetup::new(
        openlogic_core::model::EspChip::Esp32s3,
    ));
    assert_eq!(program.target().chip, openlogic_core::model::EspChip::Esp32s3);

    let mut program = program;
    program
        .set_target(openlogic_core::model::TargetSetup::default());
    assert_eq!(
        program.target().chip,
        openlogic_core::model::EspChip::Esp32c3
    );
    program.target_mut().chip = openlogic_core::model::EspChip::Esp32c6;
    assert_eq!(program.target().chip, openlogic_core::model::EspChip::Esp32c6);
}

#[test]
fn program_tag_crud_and_lookup() {
    let mut program = Program::new();
    program.add_tag(Tag::new(1, "botao", Value::Bool(false))).unwrap();
    assert_eq!(
        program
            .add_tag(Tag::new(1, "outro", Value::Bool(false)))
            .unwrap_err(),
        ModelError::DuplicateTag(1)
    );

    let tag = program.tag(1).unwrap();
    assert_eq!(tag.id(), 1);
    assert_eq!(tag.name(), "botao");
    assert_eq!(tag.data_type(), DataType::Bool);
    assert_eq!(tag.value(), Value::Bool(false));
    assert!(!tag.has_binding());

    assert!(program.edit_tag(1, |tag| tag.set_name("start")));
    assert!(!program.edit_tag(99, |_| {}));
    assert!(program.tag_by_name("start").is_some());
    assert!(program.tag_by_name_mut("start").is_some());

    let removed = program.delete_tag(1).unwrap();
    assert_eq!(removed.name(), "start");
    assert!(program.tag(1).is_none());
    assert!(program.remove_tag(1).is_none());
}

#[test]
fn program_rung_and_element_crud() {
    let mut program = Program::new();
    let mut rung = Rung::new(10);
    rung.add_element(Element::new(
        LadderElementKind::NormalOpen,
        10,
        0,
        0,
        Some(Operand::Tag(1)),
    ));
    program.add_rung(rung).unwrap();
    assert_eq!(
        program.add_rung(Rung::new(10)).unwrap_err(),
        ModelError::DuplicateRung(10)
    );

    let rung = program.rung(10).unwrap();
    assert_eq!(rung.id(), 10);
    assert_eq!(rung.elements().len(), 1);
    assert!(rung.element(0).is_some());
    assert!(rung.element(1).is_none());

    assert!(program.edit_rung(10, |rung| {
        rung.add_element(Element::new(
            LadderElementKind::Coil,
            10,
            5,
            0,
            Some(Operand::Tag(2)),
        ));
    }));
    assert_eq!(program.rung(10).unwrap().elements().len(), 2);
    assert!(!program.edit_rung(99, |_| {}));

    let mut elements = std::vec::Vec::new();
    elements.push(Element::new(
        LadderElementKind::Coil,
        10,
        5,
        0,
        Some(Operand::Tag(3)),
    ));
    assert!(program.set_rung_elements(10, elements));
    assert_eq!(program.rung(10).unwrap().elements().len(), 1);

    let rung = program.rung_mut(10).unwrap();
    assert!(rung.edit_element(0, |element| element.set_position(7, 2)));
    assert_eq!(rung.element(0).unwrap().position(), (7, 2));
    assert!(rung.element_mut(0).is_some());
    assert_eq!(rung.remove_element(0).unwrap().kind(), LadderElementKind::Coil);
    assert!(rung.remove_element(0).is_none());
    rung.add_element(Element::default());
    rung.clear();
    assert!(rung.elements().is_empty());

    assert!(program.remove_rung(10).is_some());
    assert!(program.delete_rung(10).is_none());
}

#[test]
fn function_crud_and_children() {
    let mut program = Program::new();
    program
        .add_function(Function::new(100, "dobro", Some(DataType::Int)))
        .unwrap();
    assert_eq!(
        program
            .add_function(Function::new(100, "outra", None))
            .unwrap_err(),
        ModelError::DuplicateFunction(100)
    );
    assert!(program.function(100).is_some());
    assert!(program.function_by_name("dobro").is_some());
    assert!(program.function_by_name_mut("dobro").is_some());

    assert!(program.edit_function(100, |function| {
        function.set_name("triplo");
        function.set_return_type(Some(DataType::Int));
    }));
    assert_eq!(program.function(100).unwrap().name(), "triplo");
    assert_eq!(program.function(100).unwrap().return_type(), Some(DataType::Int));
    assert!(!program.function(100).unwrap().is_void());
    assert!(!program.edit_function(999, |_| {}));

    let function = program.function_mut(100).unwrap();
    function.add_param(Param::new(1, "x", DataType::Int)).unwrap();
    assert_eq!(
        function
            .add_param(Param::new(1, "dup", DataType::Int))
            .unwrap_err(),
        ModelError::DuplicateSymbol(1)
    );
    assert_eq!(
        function
            .add_local(Local::new(1, "x", Value::Int(0)))
            .unwrap_err(),
        ModelError::DuplicateSymbol(1)
    );
    function.add_local(Local::new(2, "tmp", Value::Int(0))).unwrap();
    assert!(function.param(1).is_some());
    assert!(function.param_mut(1).is_some());
    assert!(function.param_by_name("x").is_some());
    assert!(function.param_by_name_mut("x").is_some());
    assert!(function.local(2).is_some());
    assert!(function.local_mut(2).is_some());
    assert!(function.local_by_name("tmp").is_some());
    assert!(function.local_by_name_mut("tmp").is_some());
    assert_eq!(function.params().len(), 1);
    assert_eq!(function.locals().len(), 1);

    assert!(function.edit_param(1, |param| param.set_name("valor")));
    assert!(function.edit_local(2, |local| local.set_value(Value::Int(1))));
    assert!(function.param_by_name("valor").is_some());
    assert_eq!(function.local(2).unwrap().value(), Value::Int(1));
    assert!(function.remove_param(1).is_some());
    assert!(function.delete_param(1).is_none());
    assert!(function.remove_local(2).is_some());
    assert!(function.delete_local(2).is_none());

    function.add_rung(Rung::new(1)).unwrap();
    assert_eq!(
        function.add_rung(Rung::new(1)).unwrap_err(),
        ModelError::DuplicateRung(1)
    );
    assert!(function.edit_rung(1, |rung| rung.add_element(Element::default())));
    assert!(function.set_rung_elements(1, vec![]));
    assert!(function.rung(1).is_some());
    assert!(function.rung_mut(1).is_some());
    assert!(function.remove_rung(1).is_some());
    assert!(function.delete_rung(1).is_none());

    assert!(program.remove_function(100).is_some());
    assert!(program.delete_function(100).is_none());
}

#[test]
fn builders_and_element_tag_setters() {
    let function = Function::new(1, "f", None)
        .with_params(vec![Param::new(10, "p", DataType::Bool)])
        .with_locals(vec![Local::new(11, "l", Value::Bool(false))])
        .with_rungs(vec![Rung::with_elements(
            1,
            vec![Element::new(
                LadderElementKind::NormalOpen,
                1,
                0,
                0,
                Some(Operand::Tag(10)),
            )],
        )]);
    assert_eq!(function.params.len(), 1);
    assert_eq!(function.locals.len(), 1);
    assert_eq!(function.rungs.len(), 1);

    let mut tag = Tag::default().with_name("motor");
    assert_eq!(tag.name(), "motor");
    tag.set_name("bomba");
    assert_eq!(tag.name(), "bomba");
    tag.set_value(Value::Bool(true)).unwrap();
    assert_eq!(tag.value(), Value::Bool(true));

    let mut param = Param::default();
    param.set_name("p");
    param.set_data_type(DataType::Real);
    assert_eq!(param.name(), "p");
    assert_eq!(param.data_type(), DataType::Real);

    let mut local = Local::default();
    local.set_name("l");
    local.set_value(Value::Real(1.5));
    assert_eq!(local.name(), "l");
    assert_eq!(local.value(), Value::Real(1.5));
    assert_eq!(local.data_type(), DataType::Real);

    let mut element = Element::new(
        LadderElementKind::Function,
        1,
        2,
        3,
        Some(Operand::Tag(1)),
    )
    .with_function(100);
    assert_eq!(element.kind(), LadderElementKind::Function);
    assert_eq!(element.rung(), 1);
    assert_eq!(element.position(), (2, 3));
    assert_eq!(element.operand(), Some(Operand::Tag(1)));
    assert_eq!(element.function(), Some(100));

    element.set_kind(LadderElementKind::Coil);
    element.set_position(4, 5);
    element.set_operand(Some(Operand::Tag(2)));
    element.set_rhs(Some(Operand::Literal(Value::Int(1))));
    element.set_function(None);
    assert_eq!(element.kind(), LadderElementKind::Coil);
    assert_eq!(element.position(), (4, 5));
    assert_eq!(element.rhs(), Some(Operand::Literal(Value::Int(1))));
    assert_eq!(element.function(), None);

    element.add_arg(Operand::Tag(7)).unwrap();
    assert_eq!(element.args(), &[Operand::Tag(7)]);
    element.clear_args();
    assert!(element.args().is_empty());
    element.set_args(heapless::Vec::from_slice(&[Operand::Tag(8)]).unwrap());
    assert_eq!(element.args(), &[Operand::Tag(8)]);

    let built = Element::default()
        .with_kind(LadderElementKind::SetBool)
        .with_rung(9)
        .with_position(1, 2)
        .with_operand(Operand::Tag(3))
        .with_rhs(Operand::Literal(Value::Bool(true)))
        .with_function(5)
        .with_args(&[Operand::Tag(3)]);
    assert_eq!(built.kind(), LadderElementKind::SetBool);
    assert_eq!(built.rung(), 9);
    assert_eq!(built.position(), (1, 2));
    assert_eq!(built.operand(), Some(Operand::Tag(3)));
    assert_eq!(built.rhs(), Some(Operand::Literal(Value::Bool(true))));
    assert_eq!(built.function(), Some(5));
    assert_eq!(built.args(), &[Operand::Tag(3)]);
}
