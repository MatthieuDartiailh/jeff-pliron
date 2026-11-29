use crate::ops::JeffOpKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationFamily {
    Qubit,
    QubitRegister,
    Int,
    IntArray,
    Float,
    FloatArray,
    StructuredControlFlow,
    Function,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JeffPayloadMapping {
    None,
    WellKnownGate,
    CustomGate,
    PauliProductRotation,
    IntegerConstant,
    IntegerArrayConstant,
    IntegerArrayZero,
    FloatConstant,
    FloatArrayConstant,
    FloatArrayZero,
    FunctionCall,
    Switch,
    For,
    While,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionMapping {
    SwitchBranch,
    SwitchDefault,
    ForBody,
    WhileBefore,
    WhileAfter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationMapping {
    pub kind: JeffOpKind,
    pub family: OperationFamily,
    pub pliron_name: Option<&'static str>,
    pub signature: &'static str,
    pub payload: JeffPayloadMapping,
    pub regions: &'static [RegionMapping],
    pub compatibility_alias: bool,
}

impl OperationMapping {
    pub const fn is_wire_variant(self) -> bool {
        !self.compatibility_alias
    }
}

const fn mapping(
    kind: JeffOpKind,
    family: OperationFamily,
    signature: &'static str,
    payload: JeffPayloadMapping,
    regions: &'static [RegionMapping],
) -> OperationMapping {
    OperationMapping {
        kind,
        family,
        pliron_name: Some(kind.semantic_name()),
        signature,
        payload,
        regions,
        compatibility_alias: false,
    }
}

const fn alias(
    kind: JeffOpKind,
    family: OperationFamily,
    signature: &'static str,
    payload: JeffPayloadMapping,
    canonical_name: &'static str,
) -> OperationMapping {
    OperationMapping {
        kind,
        family,
        pliron_name: Some(canonical_name),
        signature,
        payload,
        regions: &[],
        compatibility_alias: true,
    }
}

const NO_REGIONS: &[RegionMapping] = &[];
const SWITCH_REGIONS: &[RegionMapping] =
    &[RegionMapping::SwitchBranch, RegionMapping::SwitchDefault];
const FOR_REGIONS: &[RegionMapping] = &[RegionMapping::ForBody];
const WHILE_REGIONS: &[RegionMapping] = &[RegionMapping::WhileBefore, RegionMapping::WhileAfter];

pub const fn jeff_operation_mapping(kind: JeffOpKind) -> OperationMapping {
    use JeffPayloadMapping as Payload;
    use OperationFamily as Family;

    match kind {
        JeffOpKind::QubitAlloc => mapping(
            kind,
            Family::Qubit,
            "() -> (qubit)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QubitFree | JeffOpKind::QubitFreeZero => mapping(
            kind,
            Family::Qubit,
            "(qubit) -> ()",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QubitMeasure => mapping(
            kind,
            Family::Qubit,
            "(qubit) -> (int<1>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QubitMeasureNd => mapping(
            kind,
            Family::Qubit,
            "(qubit) -> (qubit, int<1>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QubitReset => mapping(
            kind,
            Family::Qubit,
            "(qubit) -> (qubit)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::GPhase => mapping(
            kind,
            Family::Qubit,
            "(float) -> ()",
            Payload::WellKnownGate,
            NO_REGIONS,
        ),
        JeffOpKind::I
        | JeffOpKind::X
        | JeffOpKind::Y
        | JeffOpKind::Z
        | JeffOpKind::S
        | JeffOpKind::T
        | JeffOpKind::H => mapping(
            kind,
            Family::Qubit,
            "(qubit, controls...) -> (qubit, controls...)",
            Payload::WellKnownGate,
            NO_REGIONS,
        ),
        JeffOpKind::R1 | JeffOpKind::Rx | JeffOpKind::Ry | JeffOpKind::Rz => mapping(
            kind,
            Family::Qubit,
            "(qubit, controls..., float) -> (qubit, controls...)",
            Payload::WellKnownGate,
            NO_REGIONS,
        ),
        JeffOpKind::U => mapping(
            kind,
            Family::Qubit,
            "(qubit, controls..., float, float, float) -> (qubit, controls...)",
            Payload::WellKnownGate,
            NO_REGIONS,
        ),
        JeffOpKind::Swap => mapping(
            kind,
            Family::Qubit,
            "(qubit, qubit, controls...) -> (qubit, qubit, controls...)",
            Payload::WellKnownGate,
            NO_REGIONS,
        ),
        JeffOpKind::Ppr => mapping(
            kind,
            Family::Qubit,
            "(qubits[pauli_string], controls..., float) -> (same qubits...)",
            Payload::PauliProductRotation,
            NO_REGIONS,
        ),
        JeffOpKind::Custom => mapping(
            kind,
            Family::Qubit,
            "(qubits[num_qubits], controls..., floats[num_params]) -> (same qubits...)",
            Payload::CustomGate,
            NO_REGIONS,
        ),
        JeffOpKind::QuregAlloc => mapping(
            kind,
            Family::QubitRegister,
            "(int<32>) -> (qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregFree | JeffOpKind::QuregFreeZero => mapping(
            kind,
            Family::QubitRegister,
            "(qureg) -> ()",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregExtractIndex => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, int<32>) -> (qureg, qubit)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregInsertIndex => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, int<32>, qubit) -> (qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregExtractSlice => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, int<32>, int<32>) -> (qureg, qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregInsertSlice => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, int<32>, qureg) -> (qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregLength => mapping(
            kind,
            Family::QubitRegister,
            "(qureg) -> (qureg, int<32>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregSplit => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, int<32>) -> (qureg, qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregJoin => mapping(
            kind,
            Family::QubitRegister,
            "(qureg, qureg) -> (qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::QuregCreate => mapping(
            kind,
            Family::QubitRegister,
            "(qubit...) -> (qureg)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntConst => mapping(
            kind,
            Family::Int,
            "() -> (int<payload width>)",
            Payload::IntegerConstant,
            NO_REGIONS,
        ),
        JeffOpKind::IntAdd
        | JeffOpKind::IntSub
        | JeffOpKind::IntMul
        | JeffOpKind::IntDivS
        | JeffOpKind::IntDivU
        | JeffOpKind::IntPow
        | JeffOpKind::IntBitAnd
        | JeffOpKind::IntBitOr
        | JeffOpKind::IntBitXor
        | JeffOpKind::IntMinS
        | JeffOpKind::IntMinU
        | JeffOpKind::IntMaxS
        | JeffOpKind::IntMaxU
        | JeffOpKind::IntRemS
        | JeffOpKind::IntRemU
        | JeffOpKind::IntShl
        | JeffOpKind::IntShr => mapping(
            kind,
            Family::Int,
            "(int<N>, int<N>) -> (int<N>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntDiv => alias(
            kind,
            Family::Int,
            "(int<N>, int<N>) -> (int<N>)",
            Payload::None,
            "jeff.int_divs",
        ),
        JeffOpKind::IntNot | JeffOpKind::IntAbs => mapping(
            kind,
            Family::Int,
            "(int<N>) -> (int<N>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntEq
        | JeffOpKind::IntLtS
        | JeffOpKind::IntLteS
        | JeffOpKind::IntLtU
        | JeffOpKind::IntLteU => mapping(
            kind,
            Family::Int,
            "(int<N>, int<N>) -> (int<1>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntCmp => alias(
            kind,
            Family::Int,
            "(int<N>, int<N>) -> (int<1>)",
            Payload::None,
            "jeff.int_eq",
        ),
        JeffOpKind::IntSelect => mapping(
            kind,
            Family::Int,
            "(int<1>, int<N>, int<N>) -> (int<N>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntExtS | JeffOpKind::IntExtU => mapping(
            kind,
            Family::Int,
            "(int<N>) -> (int<M>), M > N",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntTrunc => mapping(
            kind,
            Family::Int,
            "(int<N>) -> (int<M>), M < N",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntToFloatS | JeffOpKind::IntToFloatU => mapping(
            kind,
            Family::Int,
            "(int<N>) -> (float<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntArrayConst => mapping(
            kind,
            Family::IntArray,
            "() -> (int_array<B, payload length>)",
            Payload::IntegerArrayConstant,
            NO_REGIONS,
        ),
        JeffOpKind::IntArrayZero => mapping(
            kind,
            Family::IntArray,
            "(int<32>) -> (int_array<B, length input>)",
            Payload::IntegerArrayZero,
            NO_REGIONS,
        ),
        JeffOpKind::IntArrayGetIndex => mapping(
            kind,
            Family::IntArray,
            "(int_array<B, L>, int<32>) -> (int<B>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntArraySetIndex => mapping(
            kind,
            Family::IntArray,
            "(int_array<B, L>, int<32>, int<B>) -> (int_array<B, L>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntArrayLength => mapping(
            kind,
            Family::IntArray,
            "(int_array) -> (int<32>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::IntArrayCreate => mapping(
            kind,
            Family::IntArray,
            "(int<B>...) -> (int_array<B>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatConst => mapping(
            kind,
            Family::Float,
            "() -> (float<payload precision>)",
            Payload::FloatConstant,
            NO_REGIONS,
        ),
        JeffOpKind::FloatAdd
        | JeffOpKind::FloatSub
        | JeffOpKind::FloatMul
        | JeffOpKind::FloatDiv
        | JeffOpKind::FloatPow
        | JeffOpKind::FloatAtan2
        | JeffOpKind::FloatMax
        | JeffOpKind::FloatMin => mapping(
            kind,
            Family::Float,
            "(float<P>, float<P>) -> (float<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatSqrt
        | JeffOpKind::FloatAbs
        | JeffOpKind::FloatCeil
        | JeffOpKind::FloatFloor
        | JeffOpKind::FloatExp
        | JeffOpKind::FloatLog
        | JeffOpKind::FloatSin
        | JeffOpKind::FloatCos
        | JeffOpKind::FloatTan
        | JeffOpKind::FloatAsin
        | JeffOpKind::FloatAcos
        | JeffOpKind::FloatAtan
        | JeffOpKind::FloatSinh
        | JeffOpKind::FloatCosh
        | JeffOpKind::FloatTanh
        | JeffOpKind::FloatAsinh
        | JeffOpKind::FloatAcosh
        | JeffOpKind::FloatAtanh => mapping(
            kind,
            Family::Float,
            "(float<P>) -> (float<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatEq | JeffOpKind::FloatLt | JeffOpKind::FloatLte => mapping(
            kind,
            Family::Float,
            "(float<P>, float<P>) -> (int<1>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatCmp => alias(
            kind,
            Family::Float,
            "(float<P>, float<P>) -> (int<1>)",
            Payload::None,
            "jeff.float_eq",
        ),
        JeffOpKind::FloatIsNan | JeffOpKind::FloatIsInf => mapping(
            kind,
            Family::Float,
            "(float<P>) -> (int<1>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatSelect => mapping(
            kind,
            Family::Float,
            "(int<1>, float<P>, float<P>) -> (float<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatExt => mapping(
            kind,
            Family::Float,
            "(float<P>) -> (float<Q>), Q > P",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatTrunc => mapping(
            kind,
            Family::Float,
            "(float<P>) -> (float<Q>), Q < P",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatToSInt | JeffOpKind::FloatToUInt => mapping(
            kind,
            Family::Float,
            "(float<P>) -> (int<N>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArrayConst => mapping(
            kind,
            Family::FloatArray,
            "() -> (float_array<P, payload length>)",
            Payload::FloatArrayConstant,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArrayZero => mapping(
            kind,
            Family::FloatArray,
            "(int<32>) -> (float_array<P, length input>)",
            Payload::FloatArrayZero,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArrayGetIndex => mapping(
            kind,
            Family::FloatArray,
            "(float_array<P, L>, int<32>) -> (float<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArraySetIndex => mapping(
            kind,
            Family::FloatArray,
            "(float_array<P, L>, int<32>, float<P>) -> (float_array<P, L>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArrayLength => mapping(
            kind,
            Family::FloatArray,
            "(float_array) -> (int<32>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FloatArrayCreate => mapping(
            kind,
            Family::FloatArray,
            "(float<P>...) -> (float_array<P>)",
            Payload::None,
            NO_REGIONS,
        ),
        JeffOpKind::FuncCall => mapping(
            kind,
            Family::Function,
            "callee arguments -> callee results",
            Payload::FunctionCall,
            NO_REGIONS,
        ),
        JeffOpKind::ScfSwitch => mapping(
            kind,
            Family::StructuredControlFlow,
            "(selector, values...) -> (results...); every branch matches",
            Payload::Switch,
            SWITCH_REGIONS,
        ),
        JeffOpKind::ScfFor => mapping(
            kind,
            Family::StructuredControlFlow,
            "(start, stop, step, state...) -> (state...); body receives (iv, state)",
            Payload::For,
            FOR_REGIONS,
        ),
        JeffOpKind::ScfWhile => mapping(
            kind,
            Family::StructuredControlFlow,
            "(state...) -> (results...); before/after signatures are linked",
            Payload::While,
            WHILE_REGIONS,
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JeffSchemaMapping {
    pub jeff: &'static str,
    pub pliron: &'static str,
    pub representation: &'static str,
    pub invariant: &'static str,
}

pub const JEFF_SCHEMA_MAPPINGS: &[JeffSchemaMapping] = &[
    JeffSchemaMapping {
        jeff: "module",
        pliron: "builtin.module",
        representation: "module op with JEFF attributes and ordered function symbols",
        invariant: "verify exactly one JEFF entrypoint and unique function symbols",
    },
    JeffSchemaMapping {
        jeff: "module.version",
        pliron: "jeff.module_version",
        representation: "typed major/minor/patch attribute",
        invariant: "version is compatible with 0.3.x",
    },
    JeffSchemaMapping {
        jeff: "module.tool",
        pliron: "jeff.module_tool",
        representation: "typed string attribute; omitted tool remains distinct from empty text",
        invariant: "preserve text and presence",
    },
    JeffSchemaMapping {
        jeff: "module.toolVersion",
        pliron: "jeff.module_tool_version",
        representation: "typed string attribute; omitted version remains distinct from empty text",
        invariant: "preserve text and presence",
    },
    JeffSchemaMapping {
        jeff: "module.entrypoint",
        pliron: "jeff.module_entrypoint",
        representation: "function-symbol reference, not a display name or inferred first function",
        invariant: "reference resolves exactly once",
    },
    JeffSchemaMapping {
        jeff: "module.strings",
        pliron: "jeff.string_table",
        representation: "ordered duplicate-preserving string-list attribute",
        invariant: "all JEFF string indices retain their original values",
    },
    JeffSchemaMapping {
        jeff: "function.definition",
        pliron: "jeff.func_def",
        representation: "symbol operation with one function body region and typed function signature",
        invariant: "source/target values match the operation signature",
    },
    JeffSchemaMapping {
        jeff: "function.declaration",
        pliron: "jeff.func_decl",
        representation: "external symbol operation with typed input/output signature",
        invariant: "declarations have no body or value table",
    },
    JeffSchemaMapping {
        jeff: "function.values",
        pliron: "SSA value handles plus function-local JEFF-ID attribute map",
        representation: "one Pliron SSA value for each table entry",
        invariant: "IDs are unique, contiguous in JEFF order, and used by actual SSA handles",
    },
    JeffSchemaMapping {
        jeff: "region.sources / region.targets",
        pliron: "block arguments / jeff.yield operands",
        representation: "actual SSA handles at the region boundary plus source/target ID attributes",
        invariant: "ordered types and JEFF value identities match both boundaries",
    },
    JeffSchemaMapping {
        jeff: "region termination",
        pliron: "jeff.yield",
        representation: "Pliron terminator carrying the JEFF target values in order",
        invariant: "yield is structural Pliron IR and never becomes a JEFF operation",
    },
    JeffSchemaMapping {
        jeff: "type.qubit",
        pliron: "jeff.qubit",
        representation: "registered QubitType",
        invariant: "linear value use and verification follow JEFF semantics",
    },
    JeffSchemaMapping {
        jeff: "type.qureg",
        pliron: "jeff.qureg",
        representation: "registered QuregType with optional static length",
        invariant: "static length is positive; dynamic length has no numeric length",
    },
    JeffSchemaMapping {
        jeff: "type.int",
        pliron: "jeff.int",
        representation: "registered IntType with bit width",
        invariant: "width is one of 1, 8, 16, 32, or 64",
    },
    JeffSchemaMapping {
        jeff: "type.intArray",
        pliron: "jeff.intArray",
        representation: "registered IntArrayType with width and optional static length",
        invariant: "width is valid and static length is positive",
    },
    JeffSchemaMapping {
        jeff: "type.float",
        pliron: "jeff.float",
        representation: "registered FloatType with precision width",
        invariant: "precision is 32 or 64 bits",
    },
    JeffSchemaMapping {
        jeff: "type.floatArray",
        pliron: "jeff.floatArray",
        representation: "registered FloatArrayType with precision and optional static length",
        invariant: "precision is valid and static length is positive",
    },
    JeffSchemaMapping {
        jeff: "metadata entry",
        pliron: "jeff.metadata",
        representation: "ordered duplicate-preserving typed-list attribute",
        invariant: "name string IDs, order, duplicates, and opaque value payload remain distinguishable",
    },
    JeffSchemaMapping {
        jeff: "operation metadata",
        pliron: "jeff.metadata on the concrete operation",
        representation: "same ordered metadata list used at module/function/region/value scopes",
        invariant: "metadata remains attached to the exact schema owner",
    },
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const CANONICAL_KINDS: &[JeffOpKind] = &[
        JeffOpKind::QubitAlloc,
        JeffOpKind::QubitFree,
        JeffOpKind::QubitFreeZero,
        JeffOpKind::QubitMeasure,
        JeffOpKind::QubitMeasureNd,
        JeffOpKind::QubitReset,
        JeffOpKind::GPhase,
        JeffOpKind::I,
        JeffOpKind::X,
        JeffOpKind::Y,
        JeffOpKind::Z,
        JeffOpKind::S,
        JeffOpKind::T,
        JeffOpKind::R1,
        JeffOpKind::Rx,
        JeffOpKind::Ry,
        JeffOpKind::Rz,
        JeffOpKind::H,
        JeffOpKind::U,
        JeffOpKind::Swap,
        JeffOpKind::Ppr,
        JeffOpKind::Custom,
        JeffOpKind::QuregAlloc,
        JeffOpKind::QuregFree,
        JeffOpKind::QuregFreeZero,
        JeffOpKind::QuregExtractIndex,
        JeffOpKind::QuregInsertIndex,
        JeffOpKind::QuregExtractSlice,
        JeffOpKind::QuregInsertSlice,
        JeffOpKind::QuregLength,
        JeffOpKind::QuregSplit,
        JeffOpKind::QuregJoin,
        JeffOpKind::QuregCreate,
        JeffOpKind::IntConst,
        JeffOpKind::IntAdd,
        JeffOpKind::IntSub,
        JeffOpKind::IntMul,
        JeffOpKind::IntDivS,
        JeffOpKind::IntDivU,
        JeffOpKind::IntPow,
        JeffOpKind::IntBitAnd,
        JeffOpKind::IntBitOr,
        JeffOpKind::IntBitXor,
        JeffOpKind::IntSelect,
        JeffOpKind::FloatConst,
        JeffOpKind::FloatAdd,
        JeffOpKind::FloatMul,
        JeffOpKind::FloatEq,
        JeffOpKind::FloatLt,
        JeffOpKind::FloatLte,
        JeffOpKind::FuncCall,
        JeffOpKind::ScfSwitch,
        JeffOpKind::ScfFor,
        JeffOpKind::ScfWhile,
        JeffOpKind::IntNot,
        JeffOpKind::IntMinS,
        JeffOpKind::IntMinU,
        JeffOpKind::IntMaxS,
        JeffOpKind::IntMaxU,
        JeffOpKind::IntEq,
        JeffOpKind::IntLtS,
        JeffOpKind::IntLteS,
        JeffOpKind::IntLtU,
        JeffOpKind::IntLteU,
        JeffOpKind::IntAbs,
        JeffOpKind::IntRemS,
        JeffOpKind::IntRemU,
        JeffOpKind::IntShl,
        JeffOpKind::IntShr,
        JeffOpKind::IntExtS,
        JeffOpKind::IntExtU,
        JeffOpKind::IntTrunc,
        JeffOpKind::IntToFloatS,
        JeffOpKind::IntToFloatU,
        JeffOpKind::IntArrayConst,
        JeffOpKind::IntArrayZero,
        JeffOpKind::IntArrayGetIndex,
        JeffOpKind::IntArraySetIndex,
        JeffOpKind::IntArrayLength,
        JeffOpKind::IntArrayCreate,
        JeffOpKind::FloatSub,
        JeffOpKind::FloatDiv,
        JeffOpKind::FloatPow,
        JeffOpKind::FloatSqrt,
        JeffOpKind::FloatAbs,
        JeffOpKind::FloatCeil,
        JeffOpKind::FloatFloor,
        JeffOpKind::FloatIsNan,
        JeffOpKind::FloatIsInf,
        JeffOpKind::FloatExp,
        JeffOpKind::FloatLog,
        JeffOpKind::FloatSin,
        JeffOpKind::FloatCos,
        JeffOpKind::FloatTan,
        JeffOpKind::FloatAsin,
        JeffOpKind::FloatAcos,
        JeffOpKind::FloatAtan,
        JeffOpKind::FloatAtan2,
        JeffOpKind::FloatSinh,
        JeffOpKind::FloatCosh,
        JeffOpKind::FloatTanh,
        JeffOpKind::FloatAsinh,
        JeffOpKind::FloatAcosh,
        JeffOpKind::FloatAtanh,
        JeffOpKind::FloatMax,
        JeffOpKind::FloatMin,
        JeffOpKind::FloatSelect,
        JeffOpKind::FloatExt,
        JeffOpKind::FloatTrunc,
        JeffOpKind::FloatToSInt,
        JeffOpKind::FloatToUInt,
        JeffOpKind::FloatArrayConst,
        JeffOpKind::FloatArrayZero,
        JeffOpKind::FloatArrayGetIndex,
        JeffOpKind::FloatArraySetIndex,
        JeffOpKind::FloatArrayLength,
        JeffOpKind::FloatArrayCreate,
    ];

    #[test]
    fn every_canonical_jeff_variant_has_exactly_one_pliron_mapping() {
        let mut kinds = HashSet::new();
        let mut names = HashSet::new();

        for kind in CANONICAL_KINDS {
            assert!(kinds.insert(*kind), "duplicate kind in mapping test");
            let mapping = jeff_operation_mapping(*kind);
            assert!(mapping.is_wire_variant(), "{kind:?} is not a wire variant");
            let name = mapping.pliron_name.expect("wire variant needs an op name");
            assert_eq!(name, kind.semantic_name());
            assert!(names.insert(name), "duplicate Pliron operation name {name}");
            assert!(!mapping.signature.is_empty());
        }
    }

    #[test]
    fn compatibility_aliases_point_at_their_canonical_wire_operations() {
        let aliases = [
            (JeffOpKind::IntDiv, "jeff.int_divs"),
            (JeffOpKind::IntCmp, "jeff.int_eq"),
            (JeffOpKind::FloatCmp, "jeff.float_eq"),
        ];

        for (kind, canonical) in aliases {
            let mapping = jeff_operation_mapping(kind);
            assert!(mapping.compatibility_alias);
            assert_eq!(mapping.pliron_name, Some(canonical));
        }
    }
}
