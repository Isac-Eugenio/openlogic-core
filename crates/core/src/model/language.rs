use crate::model::{DataType, LadderElementKind, Language};

/// Metadados semânticos de um símbolo do catálogo.
/// A representação visual (máscara/tint) pertence à IDE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementSpec {
    pub alias: &'static str,
    pub language: Language,
    pub kind: LadderElementKind,
    /// Tipo aceito no operando do elemento; `None` aceita qualquer tipo
    /// (desde que `operand` e `rhs` sejam compatíveis).
    pub operand_type: Option<DataType>,
}

pub const LADDER_SPECS: &[ElementSpec] = &[
    ElementSpec {
        alias: "NO",
        language: Language::Ladder,
        kind: LadderElementKind::NormalOpen,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "NC",
        language: Language::Ladder,
        kind: LadderElementKind::NormalClosed,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "COIL",
        language: Language::Ladder,
        kind: LadderElementKind::Coil,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "EQ",
        language: Language::Ladder,
        kind: LadderElementKind::Equal,
        operand_type: None,
    },
    ElementSpec {
        alias: "NE",
        language: Language::Ladder,
        kind: LadderElementKind::NotEqual,
        operand_type: None,
    },
    ElementSpec {
        alias: "SET",
        language: Language::Ladder,
        kind: LadderElementKind::SetBool,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "RST",
        language: Language::Ladder,
        kind: LadderElementKind::ResetBool,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "CALL",
        language: Language::Ladder,
        kind: LadderElementKind::Function,
        operand_type: None,
    },
    ElementSpec {
        alias: "RET",
        language: Language::Ladder,
        kind: LadderElementKind::Return,
        operand_type: None,
    },
    ElementSpec {
        alias: "AND",
        language: Language::Ladder,
        kind: LadderElementKind::And,
        operand_type: Some(DataType::Bool),
    },
    // Também usado como OR estrutural quando o `Element` está sem operandos
    // (`args`/`operand`/`rhs` vazios) numa rung com pistas: ele fecha um ramo
    // paralelo em vez de operar tags.
    ElementSpec {
        alias: "OR",
        language: Language::Ladder,
        kind: LadderElementKind::Or,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "XOR",
        language: Language::Ladder,
        kind: LadderElementKind::Xor,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "NOT",
        language: Language::Ladder,
        kind: LadderElementKind::Not,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "NAND",
        language: Language::Ladder,
        kind: LadderElementKind::Nand,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "NOR",
        language: Language::Ladder,
        kind: LadderElementKind::Nor,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "XNOR",
        language: Language::Ladder,
        kind: LadderElementKind::Xnor,
        operand_type: Some(DataType::Bool),
    },
    ElementSpec {
        alias: "GT",
        language: Language::Ladder,
        kind: LadderElementKind::Greater,
        operand_type: None,
    },
    ElementSpec {
        alias: "GE",
        language: Language::Ladder,
        kind: LadderElementKind::GreaterEqual,
        operand_type: None,
    },
    ElementSpec {
        alias: "LT",
        language: Language::Ladder,
        kind: LadderElementKind::Less,
        operand_type: None,
    },
    ElementSpec {
        alias: "LE",
        language: Language::Ladder,
        kind: LadderElementKind::LessEqual,
        operand_type: None,
    },
    ElementSpec {
        alias: "MOV",
        language: Language::Ladder,
        kind: LadderElementKind::Move,
        operand_type: None,
    },
    ElementSpec {
        alias: "ADD",
        language: Language::Ladder,
        kind: LadderElementKind::Add,
        operand_type: None,
    },
    ElementSpec {
        alias: "SUB",
        language: Language::Ladder,
        kind: LadderElementKind::Sub,
        operand_type: None,
    },
    ElementSpec {
        alias: "MUL",
        language: Language::Ladder,
        kind: LadderElementKind::Mul,
        operand_type: None,
    },
    ElementSpec {
        alias: "DIV",
        language: Language::Ladder,
        kind: LadderElementKind::Div,
        operand_type: None,
    },
    ElementSpec {
        alias: "MOD",
        language: Language::Ladder,
        kind: LadderElementKind::Mod,
        operand_type: None,
    },
    ElementSpec {
        alias: "CTU",
        language: Language::Ladder,
        kind: LadderElementKind::Ctu,
        operand_type: None,
    },
    ElementSpec {
        alias: "CTD",
        language: Language::Ladder,
        kind: LadderElementKind::Ctd,
        operand_type: None,
    },
    ElementSpec {
        alias: "CTUD",
        language: Language::Ladder,
        kind: LadderElementKind::Ctud,
        operand_type: None,
    },
    ElementSpec {
        alias: "TON",
        language: Language::Ladder,
        kind: LadderElementKind::Ton,
        operand_type: None,
    },
    ElementSpec {
        alias: "TOF",
        language: Language::Ladder,
        kind: LadderElementKind::Tof,
        operand_type: None,
    },
    ElementSpec {
        alias: "TP",
        language: Language::Ladder,
        kind: LadderElementKind::Tp,
        operand_type: None,
    },
];

pub fn spec_for(kind: LadderElementKind) -> Option<&'static ElementSpec> {
    LADDER_SPECS.iter().find(|spec| spec.kind == kind)
}
