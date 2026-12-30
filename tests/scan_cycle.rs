use std::cell::RefCell;

use openlogic_core::codegen::generate_rust;
use openlogic_core::compile::{CompileError, compile};
use openlogic_core::model::{
    Binding, DataType, Element, GpioConfig, LadderElementKind, Operand, PinDirection, PinPull,
    Program, Rung, Tag, TargetSetup, Value,
};
use openlogic_core::runtime::{Command, GpioIo, ScanCycle, SharedTags, TagBackend};

fn gpio_program() -> Program {
    let btn = GpioConfig::new(6)
        .with_direction(PinDirection::Input)
        .with_pull(PinPull::Up);
    let pump = GpioConfig::new(2).with_direction(PinDirection::Output);

    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::gpio(1, "botao", btn),
            Tag::gpio(2, "bomba", pump),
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

#[derive(Default)]
struct MockIo {
    inputs: RefCell<std::collections::BTreeMap<u8, bool>>,
    outputs: RefCell<std::collections::BTreeMap<u8, bool>>,
}

impl GpioIo for MockIo {
    fn read(&self, cfg: GpioConfig) -> bool {
        self.inputs.borrow().get(&cfg.pin).copied().unwrap_or(false)
    }

    fn write(&mut self, cfg: GpioConfig, level: bool) {
        self.outputs.borrow_mut().insert(cfg.pin, level);
    }
}

#[test]
fn gpio_defaults_and_validation() {
    let cfg = GpioConfig::new(4);
    assert_eq!(cfg.pin, 4);
    assert_eq!(cfg.direction, PinDirection::Input);
    assert_eq!(cfg.pull, PinPull::None);
    assert!(cfg.is_valid());

    let invalid = GpioConfig::new(2)
        .with_direction(PinDirection::Output)
        .with_pull(PinPull::Down);
    assert!(!invalid.is_valid());
}

#[test]
fn compile_rejects_invalid_gpio() {
    let mut program = gpio_program();
    if let Some(tag) = program.tags.iter_mut().find(|t| t.id == 2) {
        if let Some(Binding::Gpio(cfg)) = &mut tag.binding {
            cfg.pull = PinPull::Down;
        }
    }
    assert_eq!(compile(&program), Err(CompileError::InvalidGpio(2)));
}

#[test]
fn shared_tags_roundtrip_all_value_types() {
    let tags = [
        Tag::new(1, "b", Value::Bool(true)),
        Tag::new(2, "i", Value::Int(-42)),
        Tag::new(3, "f", Value::Real(3.25)),
        Tag::new(4, "t", Value::Time(1500)),
    ];
    let wire: Vec<_> = tags
        .iter()
        .map(|t| openlogic_protocol::wire::TagWire {
            id: t.id,
            name: heapless::String::<32>::try_from(t.name.as_str()).unwrap(),
            data_type: t.data_type,
            value: t.value,
            binding: None,
        })
        .collect();

    let shared = SharedTags::<8>::from_wire(&wire).unwrap();
    for t in &tags {
        assert_eq!(shared.get(t.id), Some(t.value));
    }

    shared.set(2, Value::Int(99)).unwrap();
    assert_eq!(shared.get(2), Some(Value::Int(99)));
    assert!(shared.set(2, Value::Real(1.0)).is_err());
    assert_eq!(
        shared.consistent_snapshot().iter().find(|t| t.id == 2).unwrap().value,
        Value::Int(99)
    );
    assert_eq!(shared.consistent_snapshot().len(), 4);
}

#[test]
fn scan_cycle_reads_input_image_and_drives_output() {
    let ir = compile(&gpio_program()).unwrap();
    let mut rt = ScanCycle::<8>::new(ir).unwrap();
    let mut io = MockIo::default();

    io.inputs.borrow_mut().insert(6, false);
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(false)));
    assert_eq!(io.outputs.borrow().get(&2), Some(&false));

    io.inputs.borrow_mut().insert(6, true);
    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(true)));
    assert_eq!(io.outputs.borrow().get(&2), Some(&true));

    let snap = rt.tags.consistent_snapshot();
    assert_eq!(snap.iter().find(|t| t.id == 2).unwrap().value, Value::Bool(true));
    assert_eq!(snap.iter().find(|t| t.id == 1).unwrap().data_type, DataType::Bool);
}

#[test]
fn mailbox_applies_set_tag_before_scan() {
    // Tag sem binding físico: o comando da serial sobrevive até a avaliação dos rungs.
    let program = Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "start", Value::Bool(false)),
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
    };
    let mut rt = ScanCycle::<8>::new(compile(&program).unwrap()).unwrap();
    let mut io = MockIo::default();

    let (mut producer, _consumer) = rt.mailbox.split();
    producer
        .enqueue(Command::SetTag {
            id: 1,
            value: Value::Bool(true),
        })
        .unwrap();

    rt.run_once(&mut io).unwrap();
    assert_eq!(rt.tags.get(2), Some(Value::Bool(true)));
}

#[test]
fn codegen_emits_setup_and_main_sections() {
    let ir = compile(&gpio_program()).unwrap();
    let source = generate_rust(&ir);
    assert!(source.contains("pub mod setup"));
    assert!(source.contains("pub mod main"));
    assert!(source.contains("GpioConfig { pin: 6"));
    assert!(source.contains("GpioConfig { pin: 2"));
}

#[test]
fn tag_backend_trait_is_usable() {
    let ir = compile(&gpio_program()).unwrap();
    let tags = SharedTags::<8>::from_wire(&ir.tags).unwrap();
    let mut pins = Vec::new();
    tags.for_each_binding(&mut |id, binding| pins.push((id, binding)));
    assert_eq!(pins.len(), 2);
    assert!(TagBackend::get(&tags, 1).is_some());
}
