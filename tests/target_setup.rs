use openlogic_core::codegen::esp_generate::{args, command_string, valid_project_name};
use openlogic_core::codegen::generate_rust;
use openlogic_core::compile::{CompileError, compile};
use openlogic_core::ir::IrProgram;
use openlogic_core::model::{EspChip, EspOption, Program, TargetError, TargetSetup};

#[test]
fn wifi_command_includes_implicit_dependencies() {
    let target = TargetSetup::new(EspChip::Esp32c3)
        .with_module("esp32c3-mini-1")
        .unwrap()
        .with_option(EspOption::Wifi)
        .unwrap();

    let cmd = command_string(&target, "openlogic_fw", "/tmp/opencode").unwrap();
    assert_eq!(
        cmd,
        "esp-generate --headless --skip-update-check \
         -o esp32c3 -o esp32c3-mini-1 \
         -o unstable-hal -o alloc -o embassy -o wifi \
         -O /tmp/opencode openlogic_fw"
    );
}

#[test]
fn minimal_target_auto_includes_alloc() {
    let target = TargetSetup::new(EspChip::Esp32s3);
    let argv = args(&target, "fw", "/tmp/opencode").unwrap();
    assert_eq!(
        argv,
        vec![
            "--headless",
            "--skip-update-check",
            "-o",
            "esp32s3",
            "-o",
            "alloc",
            "-O",
            "/tmp/opencode",
            "fw",
        ]
    );
}

#[test]
fn validates_module_chip_and_option_rules() {
    let bad_module = TargetSetup::new(EspChip::Esp32c3)
        .with_module("esp32s3-wroom-1")
        .unwrap();
    assert_eq!(
        bad_module.normalized(),
        Err(TargetError::ModuleChipMismatch)
    );

    let unknown = TargetSetup::new(EspChip::Esp32c3)
        .with_module("minha-placa")
        .unwrap();
    assert_eq!(unknown.normalized(), Err(TargetError::UnknownModule));

    let no_wifi = TargetSetup::new(EspChip::Esp32h2)
        .with_option(EspOption::Wifi)
        .unwrap();
    assert_eq!(no_wifi.normalized(), Err(TargetError::UnsupportedOption));

    let embassy = TargetSetup::new(EspChip::Esp32c3)
        .with_option(EspOption::Embassy)
        .unwrap()
        .normalized()
        .unwrap();
    assert!(embassy.has(EspOption::UnstableHal));
    assert!(embassy.has(EspOption::Alloc));

    let conflict = TargetSetup::new(EspChip::Esp32c3)
        .with_option(EspOption::Defmt)
        .unwrap()
        .with_option(EspOption::Log)
        .unwrap();
    assert_eq!(
        conflict.normalized(),
        Err(TargetError::ConflictingOptions(
            EspOption::Defmt,
            EspOption::Log
        ))
    );

    assert!(!valid_project_name("123fw"));
    assert!(!valid_project_name("meu projeto"));
    assert!(valid_project_name("openlogic_fw"));
    assert_eq!(
        args(&TargetSetup::default(), "123fw", "/tmp"),
        Err(TargetError::InvalidProjectName)
    );
}

#[test]
fn target_travels_in_ir_and_codegen() {
    let target = TargetSetup::new(EspChip::Esp32c6)
        .with_module("esp32c6-wroom-1")
        .unwrap()
        .with_option(EspOption::BleTrouble)
        .unwrap();
    let program = Program {
        target: target.clone(),
        tags: vec![],
        functions: vec![],
        rungs: vec![],
    };
    let ir = compile(&program).unwrap();
    assert_eq!(ir.target.chip, EspChip::Esp32c6);
    assert!(ir.target.has(EspOption::BleTrouble));

    let bytes = ir.to_bytes().unwrap();
    let decoded = IrProgram::from_bytes(&bytes).unwrap();
    assert_eq!(decoded.target, ir.target);

    let source = generate_rust(&ir);
    assert!(source.contains("// Alvo: esp32c6 (esp32c6-wroom-1)"));
}

#[test]
fn compile_rejects_invalid_target() {
    let program = Program {
        target: TargetSetup::new(EspChip::Esp32p4)
            .with_option(EspOption::Wifi)
            .unwrap(),
        tags: vec![],
        functions: vec![],
        rungs: vec![],
    };
    assert_eq!(
        compile(&program),
        Err(CompileError::InvalidTarget(
            TargetError::UnsupportedOption
        ))
    );
}
