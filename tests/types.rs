use openlogic_core::compile::{CompileError, compile};
use openlogic_core::model::types::{
    EnumVariant, MAX_TYPE_DEPTH, PlcType, StructField, TypeError,
};
use openlogic_core::model::{
    DataType, Element, GpioConfig, LadderElementKind, Operand, Program, Rung, Tag, TargetSetup,
    TypeCategory, Value,
};
use openlogic_core::runtime::{GpioIo, ScanCycle, SharedTags};
use openlogic_core::model::language::spec_for;

struct NoIo;

impl GpioIo for NoIo {
    fn read(&self, _: GpioConfig) -> bool {
        false
    }
    fn write(&mut self, _: GpioConfig, _: bool) {}
}

#[test]
fn scalar_type_catalog_has_expected_widths_and_categories() {
    let expected: &[(DataType, &str, u8, u8, TypeCategory, bool)] = &[
        (DataType::Bool, "BOOL", 1, 1, TypeCategory::Bool, false),
        (DataType::Byte, "BYTE", 8, 1, TypeCategory::BitString, false),
        (DataType::Word, "WORD", 16, 2, TypeCategory::BitString, false),
        (DataType::DWord, "DWORD", 32, 4, TypeCategory::BitString, false),
        (DataType::LWord, "LWORD", 64, 8, TypeCategory::BitString, false),
        (DataType::SInt, "SINT", 8, 1, TypeCategory::SignedInteger, true),
        (DataType::Int, "INT", 16, 2, TypeCategory::SignedInteger, true),
        (DataType::DInt, "DINT", 32, 4, TypeCategory::SignedInteger, true),
        (DataType::LInt, "LINT", 64, 8, TypeCategory::SignedInteger, true),
        (DataType::USInt, "USINT", 8, 1, TypeCategory::UnsignedInteger, false),
        (DataType::UInt, "UINT", 16, 2, TypeCategory::UnsignedInteger, false),
        (DataType::UDInt, "UDINT", 32, 4, TypeCategory::UnsignedInteger, false),
        (DataType::ULInt, "ULINT", 64, 8, TypeCategory::UnsignedInteger, false),
        (DataType::Real, "REAL", 32, 4, TypeCategory::Float, true),
        (DataType::Double, "DOUBLE", 64, 8, TypeCategory::Float, true),
        (DataType::Decimal, "DECIMAL", 64, 8, TypeCategory::Decimal, true),
        (DataType::Time, "TIME", 32, 4, TypeCategory::Time, false),
        (DataType::DateTime, "DATETIME", 64, 8, TypeCategory::DateTime, true),
    ];

    assert_eq!(DataType::ALL.len(), expected.len());
    for &(data_type, name, bits, bytes, category, signed) in expected {
        let info = data_type.info();
        assert_eq!(info.data_type, data_type);
        assert_eq!(info.name, name);
        assert_eq!(info.bits, bits, "{data_type:?} bits");
        assert_eq!(info.bytes, bytes, "{data_type:?} bytes");
        assert_eq!(info.category, category, "{data_type:?} category");
        assert_eq!(info.signed, signed, "{data_type:?} signed");
        assert_eq!(data_type.bits(), bits);
        assert_eq!(data_type.byte_size(), bytes);
        assert_eq!(data_type.default_value().data_type(), data_type);
        assert_eq!(DataType::from_name(name), Some(data_type));
    }

    assert_eq!(DataType::from_name("bigint"), Some(DataType::LInt));
    assert_eq!(DataType::from_name("LReal"), Some(DataType::Double));
    assert_eq!(DataType::from_name("FLOAT64"), Some(DataType::Double));
    assert_eq!(DataType::from_name("int32"), Some(DataType::DInt));
    assert_eq!(DataType::from_name("uint16"), Some(DataType::UInt));
    assert_eq!(DataType::from_name("dec"), Some(DataType::Decimal));
    assert_eq!(DataType::from_name("datetime"), Some(DataType::DateTime));
    assert_eq!(DataType::from_name("timestamp"), Some(DataType::DateTime));
    assert_eq!(DataType::from_name("nao_existe"), None);

    assert!(!DataType::Bool.is_ordered());
    assert!(!DataType::Bool.is_numeric());
    for dt in DataType::ALL {
        if *dt != DataType::Bool {
            assert!(dt.is_ordered(), "{dt:?} deve ser ordenavel");
            assert!(dt.is_numeric(), "{dt:?} deve ser numerico");
        }
    }
    assert!(DataType::Int.is_integer() && DataType::UInt.is_integer());
    assert!(DataType::Byte.is_bit_string());
    assert!(DataType::Real.is_float() && DataType::Double.is_float());
    assert!(DataType::Decimal.is_decimal());
    assert!(DataType::Time.is_time());
    assert!(DataType::DateTime.is_datetime());
    assert!(!DataType::DateTime.supports_arithmetic());
    assert!(!DataType::Time.supports_arithmetic());

    assert_eq!(DataType::Byte.integer_range(), Some((0, 255)));
    assert_eq!(DataType::Word.integer_range(), Some((0, 65_535)));
    assert_eq!(DataType::SInt.integer_range(), Some((-128, 127)));
    assert_eq!(DataType::Int.integer_range(), Some((-32_768, 32_767)));
    assert_eq!(DataType::DInt.integer_range(), Some((i32::MIN as i128, i32::MAX as i128)));
    assert_eq!(DataType::LInt.integer_range(), Some((i64::MIN as i128, i64::MAX as i128)));
    assert_eq!(DataType::Real.integer_range(), None);
}

#[test]
fn value_bits_roundtrip_for_all_scalar_types() {
    let values = [
        Value::Bool(true),
        Value::Byte(0xAB),
        Value::Word(0xBEEF),
        Value::DWord(0xDEAD_BEEF),
        Value::LWord(0x0123_4567_89AB_CDEF),
        Value::SInt(-128),
        Value::Int(-32_768),
        Value::DInt(i32::MIN),
        Value::LInt(i64::MIN),
        Value::USInt(255),
        Value::UInt(65_535),
        Value::UDInt(u32::MAX),
        Value::ULInt(u64::MAX),
        Value::Real(-1.5),
        Value::Double(core::f64::consts::PI),
        Value::Decimal(-123_456),
        Value::Time(1500),
        Value::DateTime(1_700_000_000_000),
    ];
    for value in values {
        let bits = value.to_bits();
        let decoded = Value::from_bits(value.data_type(), bits);
        assert_eq!(decoded, value, "{value:?}");
    }

    // SharedTags agora comporta valores de 64 bits (LInt/ULInt/Double/Decimal).
    let tags = [
        Tag::new(1, "l", Value::LInt(-9_000_000_000)),
        Tag::new(2, "ul", Value::ULInt(18_000_000_000)),
        Tag::new(3, "d", Value::Double(123.456)),
        Tag::new(4, "dec", Value::Decimal(123_456)),
        Tag::new(5, "word", Value::Word(4321)),
        Tag::new(6, "time", Value::Time(42)),
    ];
    let wire: Vec<_> = tags
        .iter()
        .map(|tag| openlogic_protocol::wire::TagWire {
            id: tag.id,
            name: heapless::String::<32>::try_from(tag.name.as_str()).unwrap(),
            data_type: tag.data_type,
            value: tag.value,
            binding: None,
        })
        .collect();
    let shared = SharedTags::<8>::from_wire(&wire).unwrap();
    for tag in &tags {
        assert_eq!(shared.get(tag.id), Some(tag.value));
    }
    shared.set(1, Value::LInt(123)).unwrap();
    assert_eq!(shared.get(1), Some(Value::LInt(123)));
    assert!(shared.set(1, Value::DInt(1)).is_err());
}

#[test]
fn composite_types_validate_and_compute_sizes() {
    let arr = PlcType::array(DataType::Byte, 8);
    assert_eq!(arr.bit_width(), Ok(64));
    assert_eq!(arr.byte_size(), Ok(8));
    assert_eq!(arr.type_name(), "ARRAY[0..7] OF BYTE");

    let bools = PlcType::array(DataType::Bool, 10);
    assert_eq!(bools.bit_width(), Ok(10));
    assert_eq!(bools.byte_size(), Ok(2));

    let ints = PlcType::array(DataType::Int, 10);
    assert_eq!(ints.bit_width(), Ok(160));
    assert_eq!(ints.byte_size(), Ok(20));

    let text = PlcType::text(10);
    assert_eq!(text.bit_width(), Ok(88));
    assert_eq!(text.byte_size(), Ok(11));
    assert_eq!(text.type_name(), "STRING[10]");

    let udt = PlcType::structure(
        "MotorStatus",
        vec![
            StructField::new("ligado", DataType::Bool),
            StructField::new("corrente", DataType::Int),
            StructField::new("falhas", DataType::Byte),
        ],
    );
    assert_eq!(udt.bit_width(), Ok(25));
    assert_eq!(udt.byte_size(), Ok(4));
    assert_eq!(udt.type_name(), "MotorStatus");

    let arr_udt = PlcType::array(udt.clone(), 4);
    assert_eq!(arr_udt.bit_width(), Ok(100));
    assert_eq!(arr_udt.byte_size(), Ok(13));

    let estado = PlcType::enumeration(
        "Estado",
        DataType::USInt,
        vec![EnumVariant::new("Parado", 0), EnumVariant::new("Rodando", 255)],
    );
    assert_eq!(estado.bit_width(), Ok(8));
    assert_eq!(estado.byte_size(), Ok(1));
    assert_eq!(estado.type_name(), "Estado");

    assert_eq!(PlcType::from(DataType::Word).bit_width(), Ok(16));
}

#[test]
fn composite_types_reject_invalid_definitions() {
    assert_eq!(PlcType::array(DataType::Int, 0).validate(), Err(TypeError::EmptyArray));
    assert_eq!(
        PlcType::structure("Vazio", vec![]).validate(),
        Err(TypeError::EmptyStruct)
    );
    assert_eq!(
        PlcType::structure("", vec![StructField::new("a", DataType::Bool)]).validate(),
        Err(TypeError::EmptyTypeName)
    );
    assert_eq!(
        PlcType::structure("S", vec![StructField::new("", DataType::Bool)]).validate(),
        Err(TypeError::EmptyFieldName)
    );
    assert_eq!(
        PlcType::structure(
            "S",
            vec![
                StructField::new("Valor", DataType::Int),
                StructField::new("valor", DataType::Real),
            ],
        )
        .validate(),
        Err(TypeError::DuplicateField("valor".into()))
    );
    assert_eq!(
        PlcType::structure(
            "S",
            vec![StructField::new("a", DataType::Bool); 65],
        )
        .validate(),
        Err(TypeError::TooManyFields {
            count: 65,
            max: 64,
        })
    );
    let mut unique_fields = Vec::new();
    for index in 0..64 {
        unique_fields.push(StructField::new(format!("f{index}"), DataType::Bool));
    }
    assert_eq!(
        PlcType::structure("S64", unique_fields).validate(),
        Ok(())
    );
    assert_eq!(
        PlcType::enumeration("E", DataType::Real, vec![EnumVariant::new("A", 0)]).validate(),
        Err(TypeError::EnumBaseNotInteger(DataType::Real))
    );
    assert_eq!(
        PlcType::enumeration("E", DataType::USInt, vec![]).validate(),
        Err(TypeError::EmptyEnum)
    );
    assert_eq!(
        PlcType::enumeration("E", DataType::USInt, vec![EnumVariant::new("A", 256)]).validate(),
        Err(TypeError::EnumValueOutOfRange {
            value: 256,
            base: DataType::USInt,
        })
    );
    assert_eq!(
        PlcType::enumeration(
            "E",
            DataType::Int,
            vec![EnumVariant::new("A", 1), EnumVariant::new("B", 1)],
        )
        .validate(),
        Err(TypeError::DuplicateEnumValue(1))
    );
    assert_eq!(
        PlcType::enumeration(
            "E",
            DataType::Int,
            vec![EnumVariant::new("a", 1), EnumVariant::new("A", 2)],
        )
        .validate(),
        Err(TypeError::DuplicateEnumVariant("A".into()))
    );
    assert_eq!(PlcType::text(0).validate(), Err(TypeError::EmptyText));
    assert_eq!(
        PlcType::array(DataType::Int, 3000).validate(),
        Err(TypeError::TooLarge {
            bits: 48_000,
            max_bits: 32_768,
        })
    );
    assert_eq!(
        PlcType::text(5000).validate(),
        Err(TypeError::TextTooLong {
            length: 5000,
            max: 4095,
        })
    );

    let mut deep = PlcType::Scalar(DataType::Bool);
    for _ in 0..=MAX_TYPE_DEPTH {
        deep = PlcType::array(deep, 1);
    }
    assert!(matches!(deep.validate(), Err(TypeError::TooDeep { .. })));
}

fn ordered_compare_program(low: Value, high: Value) -> Program {
    Program {
        target: TargetSetup::default(),
        tags: vec![
            Tag::new(1, "valor", low),
            Tag::new(2, "saida", Value::Bool(false)),
        ],
        functions: vec![],
        rungs: vec![Rung::with_elements(
            1,
            vec![
                Element::new(
                    LadderElementKind::Less,
                    1,
                    1,
                    0,
                    Some(Operand::Tag(1)),
                )
                .with_rhs(Operand::Literal(high)),
                Element::new(
                    LadderElementKind::Coil,
                    1,
                    2,
                    0,
                    Some(Operand::Tag(2)),
                ),
            ],
        )],
    }
}

#[test]
fn ordered_comparisons_run_for_all_ordered_scalar_types() {
    let cases = [
        (Value::Byte(10), Value::Byte(20)),
        (Value::Word(100), Value::Word(200)),
        (Value::DWord(10), Value::DWord(20)),
        (Value::LWord(10), Value::LWord(20)),
        (Value::SInt(-5), Value::SInt(5)),
        (Value::Int(-5), Value::Int(5)),
        (Value::DInt(-5), Value::DInt(5)),
        (Value::LInt(-5), Value::LInt(5)),
        (Value::USInt(5), Value::USInt(10)),
        (Value::UInt(5), Value::UInt(10)),
        (Value::UDInt(5), Value::UDInt(10)),
        (Value::ULInt(5), Value::ULInt(10)),
        (Value::Real(1.5), Value::Real(2.5)),
        (Value::Double(1.5), Value::Double(2.5)),
        (Value::Decimal(15_000), Value::Decimal(25_000)),
        (Value::Time(100), Value::Time(200)),
        (Value::DateTime(1_700_000_000_000), Value::DateTime(1_700_000_000_100)),
    ];
    for (low, high) in cases {
        let mut rt = ScanCycle::<8>::new(compile(&ordered_compare_program(low, high)).unwrap()).unwrap();
        let mut io = NoIo;
        rt.run_once(&mut io).unwrap();
        assert_eq!(rt.tags.get(2), Some(Value::Bool(true)), "{low:?}");
        rt.tags.set(1, high).unwrap();
        rt.run_once(&mut io).unwrap();
        assert_eq!(rt.tags.get(2), Some(Value::Bool(false)), "{low:?}");
    }

    let program = ordered_compare_program(Value::Bool(false), Value::Bool(true));
    // Troca a comparação ordenada para usar tags Bool (inválido para <).
    let mut program = program;
    program.tags[1] = Tag::new(2, "saida", Value::Bool(false));
    // tags[0] permanece Bool(false) e o literal é Bool(true) -> mesmo tipo, mas ordenado é proibido.
    assert_eq!(
        compile(&program),
        Err(CompileError::OrderedCompareNotAllowed {
            data_type: DataType::Bool,
        })
    );
}

#[test]
fn data_type_catalog_specs_are_available() {
    assert!(spec_for(LadderElementKind::LessEqual).is_some());
    let _ = spec_for(LadderElementKind::Equal);
}
