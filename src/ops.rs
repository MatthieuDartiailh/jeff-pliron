use std::collections::HashMap;

use crate::{
    attributes::StringTable,
    error::{JeffPlironError, JeffResult},
    types::JeffType,
};
use pliron::derive::pliron_op;

pub type JeffValueId = usize;
pub type JeffFunctionId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JeffOpKind {
    QubitAlloc,
    QubitFree,
    QubitFreeZero,
    QubitMeasure,
    QubitMeasureNd,
    QubitReset,
    GPhase,
    I,
    X,
    Y,
    Z,
    S,
    T,
    R1,
    Rx,
    Ry,
    Rz,
    H,
    U,
    Swap,
    Ppr,
    Custom,
    QuregAlloc,
    QuregFree,
    QuregFreeZero,
    QuregExtractIndex,
    QuregInsertIndex,
    QuregExtractSlice,
    QuregInsertSlice,
    QuregLength,
    QuregSplit,
    QuregJoin,
    QuregCreate,
    IntConst,
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntCmp,
    IntBitAnd,
    IntBitOr,
    IntBitXor,
    IntSelect,
    FloatConst,
    FloatAdd,
    FloatMul,
    FloatCmp,
    FloatEq,
    FloatLt,
    FloatLte,
    FuncCall,
    ScfSwitch,
    ScfFor,
    ScfWhile,
    IntDivS,
    IntDivU,
    IntPow,
    IntNot,
    IntMinS,
    IntMinU,
    IntMaxS,
    IntMaxU,
    IntEq,
    IntLtS,
    IntLteS,
    IntLtU,
    IntLteU,
    IntAbs,
    IntRemS,
    IntRemU,
    IntShl,
    IntShr,
    IntExtS,
    IntExtU,
    IntTrunc,
    IntToFloatS,
    IntToFloatU,
    IntArrayConst,
    IntArrayZero,
    IntArrayGetIndex,
    IntArraySetIndex,
    IntArrayLength,
    IntArrayCreate,
    FloatSub,
    FloatDiv,
    FloatPow,
    FloatSqrt,
    FloatAbs,
    FloatCeil,
    FloatFloor,
    FloatIsNan,
    FloatIsInf,
    FloatExp,
    FloatLog,
    FloatSin,
    FloatCos,
    FloatTan,
    FloatAsin,
    FloatAcos,
    FloatAtan,
    FloatAtan2,
    FloatSinh,
    FloatCosh,
    FloatTanh,
    FloatAsinh,
    FloatAcosh,
    FloatAtanh,
    FloatMax,
    FloatMin,
    FloatSelect,
    FloatExt,
    FloatTrunc,
    FloatToSInt,
    FloatToUInt,
    FloatArrayConst,
    FloatArrayZero,
    FloatArrayGetIndex,
    FloatArraySetIndex,
    FloatArrayLength,
    FloatArrayCreate,
}

impl JeffOpKind {
    pub const fn semantic_name(&self) -> &'static str {
        match self {
            Self::QubitAlloc => "jeff.qubit_alloc",
            Self::QubitFree => "jeff.qubit_free",
            Self::QubitFreeZero => "jeff.qubit_free_zero",
            Self::QubitMeasure => "jeff.qubit_measure",
            Self::QubitMeasureNd => "jeff.qubit_measure_nd",
            Self::QubitReset => "jeff.qubit_reset",
            Self::GPhase => "jeff.gphase",
            Self::I => "jeff.i",
            Self::X => "jeff.x",
            Self::Y => "jeff.y",
            Self::Z => "jeff.z",
            Self::S => "jeff.s",
            Self::T => "jeff.t",
            Self::R1 => "jeff.r1",
            Self::Rx => "jeff.rx",
            Self::Ry => "jeff.ry",
            Self::Rz => "jeff.rz",
            Self::H => "jeff.h",
            Self::U => "jeff.u",
            Self::Swap => "jeff.swap",
            Self::Ppr => "jeff.ppr",
            Self::Custom => "jeff.custom",
            Self::QuregAlloc => "jeff.qureg_alloc",
            Self::QuregFree => "jeff.qureg_free",
            Self::QuregFreeZero => "jeff.qureg_free_zero",
            Self::QuregExtractIndex => "jeff.qureg_extract_index",
            Self::QuregInsertIndex => "jeff.qureg_insert_index",
            Self::QuregExtractSlice => "jeff.qureg_extract_slice",
            Self::QuregInsertSlice => "jeff.qureg_insert_slice",
            Self::QuregLength => "jeff.qureg_length",
            Self::QuregSplit => "jeff.qureg_split",
            Self::QuregJoin => "jeff.qureg_join",
            Self::QuregCreate => "jeff.qureg_create",
            Self::IntConst => "jeff.int_const",
            Self::IntAdd => "jeff.int_add",
            Self::IntSub => "jeff.int_sub",
            Self::IntMul => "jeff.int_mul",
            Self::IntDiv => "jeff.int_div",
            Self::IntCmp => "jeff.int_cmp",
            Self::IntBitAnd => "jeff.int_bitand",
            Self::IntBitOr => "jeff.int_bitor",
            Self::IntBitXor => "jeff.int_bitxor",
            Self::IntSelect => "jeff.int_select",
            Self::FloatConst => "jeff.float_const",
            Self::FloatAdd => "jeff.float_add",
            Self::FloatMul => "jeff.float_mul",
            Self::FloatCmp => "jeff.float_cmp",
            Self::FloatEq => "jeff.float_eq",
            Self::FloatLt => "jeff.float_lt",
            Self::FloatLte => "jeff.float_lte",
            Self::FuncCall => "jeff.func_call",
            Self::ScfSwitch => "jeff.scf_switch",
            Self::ScfFor => "jeff.scf_for",
            Self::ScfWhile => "jeff.scf_while",
            Self::IntDivS => "jeff.int_divs",
            Self::IntDivU => "jeff.int_divu",
            Self::IntPow => "jeff.int_pow",
            Self::IntNot => "jeff.int_not",
            Self::IntMinS => "jeff.int_mins",
            Self::IntMinU => "jeff.int_minu",
            Self::IntMaxS => "jeff.int_maxs",
            Self::IntMaxU => "jeff.int_maxu",
            Self::IntEq => "jeff.int_eq",
            Self::IntLtS => "jeff.int_lts",
            Self::IntLteS => "jeff.int_ltes",
            Self::IntLtU => "jeff.int_ltu",
            Self::IntLteU => "jeff.int_lteu",
            Self::IntAbs => "jeff.int_abs",
            Self::IntRemS => "jeff.int_rems",
            Self::IntRemU => "jeff.int_remu",
            Self::IntShl => "jeff.int_shl",
            Self::IntShr => "jeff.int_shr",
            Self::IntExtS => "jeff.int_exts",
            Self::IntExtU => "jeff.int_extu",
            Self::IntTrunc => "jeff.int_trunc",
            Self::IntToFloatS => "jeff.int_tofloats",
            Self::IntToFloatU => "jeff.int_tofloatu",
            Self::IntArrayConst => "jeff.int_array_const",
            Self::IntArrayZero => "jeff.int_array_zero",
            Self::IntArrayGetIndex => "jeff.int_array_get_index",
            Self::IntArraySetIndex => "jeff.int_array_set_index",
            Self::IntArrayLength => "jeff.int_array_length",
            Self::IntArrayCreate => "jeff.int_array_create",
            Self::FloatSub => "jeff.float_sub",
            Self::FloatDiv => "jeff.float_div",
            Self::FloatPow => "jeff.float_pow",
            Self::FloatSqrt => "jeff.float_sqrt",
            Self::FloatAbs => "jeff.float_abs",
            Self::FloatCeil => "jeff.float_ceil",
            Self::FloatFloor => "jeff.float_floor",
            Self::FloatIsNan => "jeff.float_is_nan",
            Self::FloatIsInf => "jeff.float_is_inf",
            Self::FloatExp => "jeff.float_exp",
            Self::FloatLog => "jeff.float_log",
            Self::FloatSin => "jeff.float_sin",
            Self::FloatCos => "jeff.float_cos",
            Self::FloatTan => "jeff.float_tan",
            Self::FloatAsin => "jeff.float_asin",
            Self::FloatAcos => "jeff.float_acos",
            Self::FloatAtan => "jeff.float_atan",
            Self::FloatAtan2 => "jeff.float_atan2",
            Self::FloatSinh => "jeff.float_sinh",
            Self::FloatCosh => "jeff.float_cosh",
            Self::FloatTanh => "jeff.float_tanh",
            Self::FloatAsinh => "jeff.float_asinh",
            Self::FloatAcosh => "jeff.float_acosh",
            Self::FloatAtanh => "jeff.float_atanh",
            Self::FloatMax => "jeff.float_max",
            Self::FloatMin => "jeff.float_min",
            Self::FloatSelect => "jeff.float_select",
            Self::FloatExt => "jeff.float_ext",
            Self::FloatTrunc => "jeff.float_trunc",
            Self::FloatToSInt => "jeff.float_to_sint",
            Self::FloatToUInt => "jeff.float_to_uint",
            Self::FloatArrayConst => "jeff.float_array_const",
            Self::FloatArrayZero => "jeff.float_array_zero",
            Self::FloatArrayGetIndex => "jeff.float_array_get_index",
            Self::FloatArraySetIndex => "jeff.float_array_set_index",
            Self::FloatArrayLength => "jeff.float_array_length",
            Self::FloatArrayCreate => "jeff.float_array_create",
        }
    }
}

#[pliron_op(name = "jeff.qubit_alloc", format, verifier = "succ")]
pub struct QubitAllocOp;

#[pliron_op(name = "jeff.qubit_free", format, verifier = "succ")]
pub struct QubitFreeOp;

#[pliron_op(name = "jeff.qubit_measure", format, verifier = "succ")]
pub struct QubitMeasureOp;

#[pliron_op(name = "jeff.qubit_gate", format, verifier = "succ")]
pub struct QubitGateOp;

#[pliron_op(name = "jeff.qureg_alloc", format, verifier = "succ")]
pub struct QuregAllocOp;

#[pliron_op(name = "jeff.qureg_length", format, verifier = "succ")]
pub struct QuregLengthOp;

#[pliron_op(name = "jeff.scf_switch", format, verifier = "succ")]
pub struct ScfSwitchOp;

#[pliron_op(name = "jeff.scf_for", format, verifier = "succ")]
pub struct ScfForOp;

#[pliron_op(name = "jeff.scf_while", format, verifier = "succ")]
pub struct ScfWhileOp;

#[pliron_op(name = "jeff.func_call", format, verifier = "succ")]
pub struct FuncCallOp;

#[pliron_op(name = "jeff.func_decl", format, verifier = "succ")]
pub struct FuncDeclOp;

#[pliron_op(name = "jeff.func_def", format, verifier = "succ")]
pub struct FuncDefOp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JeffValue {
    pub ty: JeffType,
    pub name: Option<String>,
    pub index: Option<usize>,
    pub metadata: Vec<crate::attributes::JeffMeta>,
    pub metadata_payload: Vec<crate::attributes::JeffMetaPayload>,
}

impl JeffValue {
    pub fn new(ty: JeffType) -> Self {
        Self {
            ty,
            name: None,
            index: None,
            metadata: Vec::new(),
            metadata_payload: Vec::new(),
        }
    }

    pub fn named(ty: JeffType, name: impl Into<String>) -> Self {
        Self {
            ty,
            name: Some(name.into()),
            index: None,
            metadata: Vec::new(),
            metadata_payload: Vec::new(),
        }
    }

    pub fn with_index(mut self, index: usize) -> Self {
        self.index = Some(index);
        self
    }

    pub fn with_metadata(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push(crate::attributes::JeffMeta {
            name: name.into(),
            value: value.into(),
        });
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct JeffValueTable {
    pub entries: Vec<JeffValue>,
}

impl JeffValueTable {
    pub fn get(&self, id: JeffValueId) -> Option<&JeffValue> {
        self.entries.get(id)
    }

    pub fn push(&mut self, value: JeffValue) -> JeffValueId {
        let id = self.entries.len();
        self.entries.push(value);
        id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JeffIntegerConstant {
    Const1(bool),
    Const8(u8),
    Const16(u16),
    Const32(u32),
    Const64(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JeffIntegerArrayConstant {
    Const1(Vec<bool>),
    Const8(Vec<u8>),
    Const16(Vec<u16>),
    Const32(Vec<u32>),
    Const64(Vec<u64>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JeffFloatConstant {
    Const32(u32),
    Const64(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JeffFloatArrayConstant {
    Const32(Vec<u32>),
    Const64(Vec<u64>),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum JeffOpPayload {
    #[default]
    None,
    Gate(crate::attributes::GateMetadata),
    IntegerConstant(JeffIntegerConstant),
    IntegerArrayConstant(JeffIntegerArrayConstant),
    IntegerArrayZero {
        bits: u8,
    },
    FloatConstant(JeffFloatConstant),
    FloatArrayConstant(JeffFloatArrayConstant),
    FloatArrayZero {
        precision: crate::types::FloatPrecision,
    },
    FunctionCall {
        function_id: JeffFunctionId,
    },
    Switch {
        branches: Vec<JeffRegion>,
        default_branch: Option<JeffRegion>,
    },
    For {
        region: JeffRegion,
    },
    While {
        before: JeffRegion,
        after: JeffRegion,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JeffOp {
    pub kind: JeffOpKind,
    pub name: Option<String>,
    pub inputs: Vec<JeffValue>,
    pub outputs: Vec<JeffValue>,
    pub metadata: Vec<crate::attributes::JeffMeta>,
    pub input_ids: Vec<JeffValueId>,
    pub output_ids: Vec<JeffValueId>,
    pub payload: JeffOpPayload,
    pub metadata_payload: Vec<crate::attributes::JeffMetaPayload>,
}

impl JeffOp {
    pub fn new(kind: JeffOpKind) -> Self {
        Self {
            kind,
            name: None,
            inputs: Vec::new(),
            outputs: Vec::new(),
            metadata: Vec::new(),
            input_ids: Vec::new(),
            output_ids: Vec::new(),
            payload: JeffOpPayload::None,
            metadata_payload: Vec::new(),
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_input(mut self, value: JeffValue) -> Self {
        if let Some(index) = value.index {
            self.input_ids.push(index);
        }
        self.inputs.push(value);
        self
    }

    pub fn with_output(mut self, value: JeffValue) -> Self {
        if let Some(index) = value.index {
            self.output_ids.push(index);
        }
        self.outputs.push(value);
        self
    }

    pub fn with_metadata(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push(crate::attributes::JeffMeta {
            name: name.into(),
            value: value.into(),
        });
        self
    }

    pub fn semantic_name(&self) -> &'static str {
        self.kind.semantic_name()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct JeffRegion {
    pub name: Option<String>,
    pub sources: Vec<JeffValueId>,
    pub targets: Vec<JeffValueId>,
    pub ops: Vec<JeffOp>,
    pub metadata: Vec<crate::attributes::JeffMeta>,
    pub metadata_payload: Vec<crate::attributes::JeffMetaPayload>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JeffFunctionKind {
    Declaration,
    Definition,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct JeffFunction {
    pub name: Option<String>,
    pub kind: Option<JeffFunctionKind>,
    pub values: JeffValueTable,
    pub arguments: Vec<JeffValue>,
    pub results: Vec<JeffValue>,
    pub regions: Vec<JeffRegion>,
    pub metadata: Vec<crate::attributes::JeffMeta>,
    pub metadata_payload: Vec<crate::attributes::JeffMetaPayload>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JeffModule {
    pub name: Option<String>,
    pub strings: StringTable,
    pub functions: Vec<JeffFunction>,
    pub metadata: Vec<crate::attributes::JeffMeta>,
    pub version: Option<semver::Version>,
    pub entrypoint: Option<JeffFunctionId>,
    pub tool: Option<String>,
    pub tool_version: Option<String>,
    pub metadata_payload: Vec<crate::attributes::JeffMetaPayload>,
}

impl Default for JeffModule {
    fn default() -> Self {
        Self {
            name: None,
            strings: StringTable::new(),
            functions: Vec::new(),
            metadata: Vec::new(),
            version: None,
            entrypoint: None,
            tool: None,
            tool_version: None,
            metadata_payload: Vec::new(),
        }
    }
}

impl JeffModule {
    pub fn with_function(mut self, function: JeffFunction) -> Self {
        self.functions.push(function);
        self
    }

    pub fn with_metadata(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push(crate::attributes::JeffMeta {
            name: name.into(),
            value: value.into(),
        });
        self
    }
}

impl JeffFunction {
    pub fn with_region(mut self, region: JeffRegion) -> Self {
        self.regions.push(region);
        self
    }

    pub fn with_metadata(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push(crate::attributes::JeffMeta {
            name: name.into(),
            value: value.into(),
        });
        self
    }
}

impl JeffRegion {
    pub fn with_op(mut self, op: JeffOp) -> Self {
        self.ops.push(op);
        self
    }

    pub fn with_metadata(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.push(crate::attributes::JeffMeta {
            name: name.into(),
            value: value.into(),
        });
        self
    }
}

impl JeffModule {
    /// Validate JEFF types, stable value IDs, region boundaries, entrypoints,
    /// and function-call targets without requiring binary conversion or another
    /// dialect.
    pub fn validate(&self) -> JeffResult<()> {
        if self.functions.len() > u16::MAX as usize {
            return Err(JeffPlironError::InvalidFunctionShape(format!(
                "module has {} functions but JEFF supports at most {}",
                self.functions.len(),
                u16::MAX
            )));
        }
        if self.strings.entries.len() > u16::MAX as usize {
            return Err(JeffPlironError::InvalidRepresentability(
                "module string table".to_string(),
                format!(
                    "{} entries exceed JEFF's {} entry limit",
                    self.strings.entries.len(),
                    u16::MAX
                ),
            ));
        }
        if let Some(version) = &self.version
            && (version.major > u32::MAX as u64
                || version.minor > u32::MAX as u64
                || version.patch > u32::MAX as u64)
        {
            return Err(JeffPlironError::InvalidRepresentability(
                "JEFF module version".to_string(),
                format!("version {version} cannot be represented by u32 fields"),
            ));
        }
        if let Some(entrypoint) = self.entrypoint
            && u16::try_from(entrypoint).is_err()
        {
            return Err(JeffPlironError::InvalidFunctionId {
                function_id: entrypoint,
                function_count: self.functions.len(),
            });
        }
        if let Some(entrypoint) = self.entrypoint
            && entrypoint as usize >= self.functions.len()
        {
            return Err(JeffPlironError::InvalidFunctionId {
                function_id: entrypoint,
                function_count: self.functions.len(),
            });
        }
        if self.entrypoint.is_none() && !self.functions.is_empty() {
            // A None entrypoint is accepted for compatibility and is normalized
            // to the first function by serialization.
        }

        for (function_id, function) in self.functions.iter().enumerate() {
            let function_name = function
                .name
                .clone()
                .unwrap_or_else(|| format!("func{function_id}"));

            if function.values.entries.len() > u32::MAX as usize {
                return Err(JeffPlironError::InvalidRepresentability(
                    "JEFF function value table".to_string(),
                    format!(
                        "{} values exceed JEFF's {} value limit",
                        function.values.entries.len(),
                        u32::MAX
                    ),
                ));
            }
            let effective_kind = match function.kind {
                Some(kind) => kind,
                None => {
                    if function.regions.is_empty() {
                        JeffFunctionKind::Declaration
                    } else {
                        JeffFunctionKind::Definition
                    }
                }
            };
            match effective_kind {
                JeffFunctionKind::Declaration => {
                    if !function.regions.is_empty() {
                        return Err(JeffPlironError::InvalidFunctionShape(format!(
                            "declaration {function_name} contains regions"
                        )));
                    }
                    if !function.values.entries.is_empty() {
                        return Err(JeffPlironError::InvalidFunctionShape(format!(
                            "declaration {function_name} contains a value table"
                        )));
                    }
                }
                JeffFunctionKind::Definition => {
                    if function.regions.len() != 1 {
                        return Err(JeffPlironError::InvalidFunctionShape(format!(
                            "definition {function_name} has {} regions; JEFF requires exactly one",
                            function.regions.len()
                        )));
                    }
                    if function.values.entries.is_empty() {
                        validate_tableless_bridge_definition(function, &function_name)?;
                    }
                }
            }

            for (value_id, value) in function.values.entries.iter().enumerate() {
                if value.index != Some(value_id) {
                    return Err(JeffPlironError::InvalidValueId {
                        function: function_name.clone(),
                        value_id,
                        value_count: function.values.entries.len(),
                    });
                }
                if !value.ty.validate() {
                    return Err(JeffPlironError::InvalidType(value.ty.to_string()));
                }
            }
            for value in function.arguments.iter().chain(&function.results) {
                if !value.ty.validate() {
                    return Err(JeffPlironError::InvalidType(value.ty.to_string()));
                }
            }
            validate_function_argument_value_snapshot(function, &function_name)?;
            validate_inferred_value_snapshots(function, &function_name)?;

            for region in &function.regions {
                validate_jeff_region(region, function, &function_name, self.functions.len())?;
            }
        }
        Ok(())
    }
}

fn validate_tableless_bridge_definition(
    function: &JeffFunction,
    function_name: &str,
) -> JeffResult<()> {
    let mut named_types = HashMap::<String, JeffType>::new();
    let mut unnamed_count = 0usize;

    let mut visit_snapshot = |value: &JeffValue| -> JeffResult<()> {
        if let Some(index) = value.index {
            return Err(JeffPlironError::ValueSnapshotMismatch {
                function: function_name.to_string(),
                value_id: index,
                reason: "explicit snapshot IDs require a canonical value table".to_string(),
            });
        }
        if let Some(name) = &value.name {
            if let Some(existing) = named_types.get(name)
                && existing != &value.ty
            {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: 0,
                    reason: format!(
                        "tableless snapshot name {name} has conflicting types {existing} and {}",
                        value.ty
                    ),
                });
            }
            named_types.insert(name.clone(), value.ty.clone());
        } else {
            unnamed_count += 1;
            if unnamed_count > 1 {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: 0,
                    reason: "tableless unnamed snapshots are ambiguous".to_string(),
                });
            }
        }
        Ok(())
    };

    for value in function.arguments.iter().chain(&function.results) {
        visit_snapshot(value)?;
    }

    visit_tableless_region(function_name, &function.regions, &mut visit_snapshot)?;
    Ok(())
}

fn visit_tableless_region(
    function_name: &str,
    regions: &[JeffRegion],
    visit_snapshot: &mut impl FnMut(&JeffValue) -> JeffResult<()>,
) -> JeffResult<()> {
    for region in regions {
        if !region.sources.is_empty() || !region.targets.is_empty() {
            return Err(JeffPlironError::ValueSnapshotMismatch {
                function: function_name.to_string(),
                value_id: 0,
                reason: "region value IDs require a canonical value table".to_string(),
            });
        }
        for op in &region.ops {
            if !op.input_ids.is_empty() || !op.output_ids.is_empty() {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: 0,
                    reason: "operation value IDs require a canonical value table".to_string(),
                });
            }
            for value in op.inputs.iter().chain(&op.outputs) {
                visit_snapshot(value)?;
            }
            match &op.payload {
                JeffOpPayload::Switch {
                    branches,
                    default_branch,
                } => {
                    visit_tableless_region(function_name, branches, visit_snapshot)?;
                    if let Some(branch) = default_branch {
                        visit_tableless_region(
                            function_name,
                            std::slice::from_ref(branch),
                            visit_snapshot,
                        )?;
                    }
                }
                JeffOpPayload::For { region } => {
                    visit_tableless_region(
                        function_name,
                        std::slice::from_ref(region),
                        visit_snapshot,
                    )?;
                }
                JeffOpPayload::While { before, after } => {
                    visit_tableless_region(
                        function_name,
                        std::slice::from_ref(before),
                        visit_snapshot,
                    )?;
                    visit_tableless_region(
                        function_name,
                        std::slice::from_ref(after),
                        visit_snapshot,
                    )?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn validate_function_argument_value_snapshot(
    function: &JeffFunction,
    function_name: &str,
) -> JeffResult<()> {
    if function.values.entries.is_empty() {
        let mut referenced = HashMap::<usize, &JeffValue>::new();
        for value in function.arguments.iter().chain(&function.results) {
            if let Some(index) = value.index {
                if let Some(existing) = referenced.get(&index)
                    && existing.ty != value.ty
                {
                    return Err(JeffPlironError::ValueSnapshotMismatch {
                        function: function_name.to_string(),
                        value_id: index,
                        reason: format!(
                            "tableless snapshots use conflicting types {} and {}",
                            existing.ty, value.ty
                        ),
                    });
                }
                referenced.insert(index, value);
            }
        }
        if !referenced.is_empty() {
            let mut indexes: Vec<_> = referenced.keys().copied().collect();
            indexes.sort_unstable();
            for (position, index) in indexes.iter().enumerate() {
                if *index != position {
                    return Err(JeffPlironError::ValueSnapshotMismatch {
                        function: function_name.to_string(),
                        value_id: *index,
                        reason: "tableless snapshot IDs must be contiguous from zero".to_string(),
                    });
                }
            }
        }
        return Ok(());
    }

    for value in function.arguments.iter().chain(&function.results) {
        if let Some(index) = value.index {
            let Some(table_value) = function.values.entries.get(index) else {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: index,
                    reason: "argument/result ID is outside the canonical value table".to_string(),
                });
            };
            validate_canonical_value_snapshot(
                function_name,
                "argument/result",
                index,
                value,
                table_value,
            )?;
        } else {
            return Err(JeffPlironError::ValueSnapshotMismatch {
                function: function_name.to_string(),
                value_id: 0,
                reason: "argument/result is missing a canonical value ID".to_string(),
            });
        }
    }
    Ok(())
}

fn validate_canonical_value_snapshot(
    function_name: &str,
    role: &str,
    id: usize,
    snapshot: &JeffValue,
    table_value: &JeffValue,
) -> JeffResult<()> {
    if snapshot.index.is_some_and(|snapshot_id| snapshot_id != id) {
        return Err(JeffPlironError::ValueSnapshotMismatch {
            function: function_name.to_string(),
            value_id: id,
            reason: format!("{role} snapshot index conflicts with authoritative canonical ID"),
        });
    }
    if table_value.ty != snapshot.ty {
        return Err(JeffPlironError::ValueSnapshotMismatch {
            function: function_name.to_string(),
            value_id: id,
            reason: format!(
                "{role} snapshot type {} conflicts with table type {}",
                snapshot.ty, table_value.ty
            ),
        });
    }
    if snapshot.name != table_value.name {
        return Err(JeffPlironError::ValueSnapshotMismatch {
            function: function_name.to_string(),
            value_id: id,
            reason: format!(
                "{role} snapshot name {:?} conflicts with table name {:?}",
                snapshot.name, table_value.name
            ),
        });
    }
    if snapshot.metadata != table_value.metadata
        || snapshot.metadata_payload != table_value.metadata_payload
    {
        return Err(JeffPlironError::ValueSnapshotMismatch {
            function: function_name.to_string(),
            value_id: id,
            reason: format!("{role} snapshot metadata conflicts with canonical table metadata"),
        });
    }
    Ok(())
}

fn validate_inferred_value_snapshots(
    function: &JeffFunction,
    function_name: &str,
) -> JeffResult<()> {
    if !function.values.entries.is_empty() {
        return Ok(());
    }

    let mut inferred_types = HashMap::<usize, JeffType>::new();
    let mut visit_value = |value: &JeffValue| -> JeffResult<()> {
        if let Some(index) = value.index {
            if let Some(existing) = inferred_types.get(&index)
                && existing != &value.ty
            {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: index,
                    reason: format!(
                        "inferred snapshots use conflicting types {} and {}",
                        existing, value.ty
                    ),
                });
            }
            inferred_types.insert(index, value.ty.clone());
        }
        Ok(())
    };

    for value in function.arguments.iter().chain(&function.results) {
        visit_value(value)?;
    }
    for region in &function.regions {
        validate_inferred_region_snapshots(region, &mut visit_value)?;
    }
    let mut indexes: Vec<_> = inferred_types.keys().copied().collect();
    indexes.sort_unstable();
    for (position, index) in indexes.iter().enumerate() {
        if *index != position {
            return Err(JeffPlironError::ValueSnapshotMismatch {
                function: function_name.to_string(),
                value_id: *index,
                reason: "tableless snapshot IDs must be contiguous from zero".to_string(),
            });
        }
    }
    Ok(())
}

fn validate_inferred_region_snapshots(
    region: &JeffRegion,
    visit_value: &mut impl FnMut(&JeffValue) -> JeffResult<()>,
) -> JeffResult<()> {
    for op in &region.ops {
        for value in op.inputs.iter().chain(&op.outputs) {
            visit_value(value)?;
        }
        match &op.payload {
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                for branch in branches {
                    validate_inferred_region_snapshots(branch, visit_value)?;
                }
                if let Some(default) = default_branch {
                    validate_inferred_region_snapshots(default, visit_value)?;
                }
            }
            JeffOpPayload::For { region } => {
                validate_inferred_region_snapshots(region, visit_value)?;
            }
            JeffOpPayload::While { before, after } => {
                validate_inferred_region_snapshots(before, visit_value)?;
                validate_inferred_region_snapshots(after, visit_value)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn jeff_function_value_count(function: &JeffFunction) -> usize {
    if !function.values.entries.is_empty() {
        return function.values.entries.len();
    }
    let mut count = 0usize;
    for value in function.arguments.iter().chain(&function.results) {
        if let Some(index) = value.index {
            count = count.max(index + 1);
        }
    }
    for region in &function.regions {
        count = region_value_count(region, count);
    }
    count
}

fn region_value_count(region: &JeffRegion, mut count: usize) -> usize {
    for op in &region.ops {
        for id in op.input_ids.iter().chain(&op.output_ids) {
            count = count.max(*id + 1);
        }
        for value in op.inputs.iter().chain(&op.outputs) {
            if let Some(index) = value.index {
                count = count.max(index + 1);
            }
        }
        match &op.payload {
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                for branch in branches {
                    count = region_value_count(branch, count);
                }
                if let Some(default) = default_branch {
                    count = region_value_count(default, count);
                }
            }
            JeffOpPayload::For { region } => {
                count = region_value_count(region, count);
            }
            JeffOpPayload::While { before, after } => {
                count = region_value_count(before, count);
                count = region_value_count(after, count);
            }
            _ => {}
        }
    }
    count
}

fn validate_constant_payload(op: &JeffOp) -> JeffResult<()> {
    let kind = op.kind.semantic_name();
    match &op.payload {
        JeffOpPayload::IntegerConstant(constant) => {
            let bits = match constant {
                JeffIntegerConstant::Const1(_) => 1,
                JeffIntegerConstant::Const8(_) => 8,
                JeffIntegerConstant::Const16(_) => 16,
                JeffIntegerConstant::Const32(_) => 32,
                JeffIntegerConstant::Const64(_) => 64,
            };
            if op.outputs.len() != 1
                || !matches!(op.outputs.first(), Some(JeffValue { ty: JeffType::Int { bits: output_bits }, .. }) if *output_bits == bits)
            {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: format!("integer constant width {bits} does not match result type"),
                });
            }
        }
        JeffOpPayload::IntegerArrayConstant(constant) => {
            let (bits, len) = match constant {
                JeffIntegerArrayConstant::Const1(values) => (1, values.len()),
                JeffIntegerArrayConstant::Const8(values) => (8, values.len()),
                JeffIntegerArrayConstant::Const16(values) => (16, values.len()),
                JeffIntegerArrayConstant::Const32(values) => (32, values.len()),
                JeffIntegerArrayConstant::Const64(values) => (64, values.len()),
            };
            if op.outputs.len() != 1 {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "integer-array constant requires exactly one result".to_string(),
                });
            }
            match op.outputs.first() {
                Some(JeffValue {
                    ty:
                        JeffType::IntArray {
                            bits: output_bits,
                            length,
                        },
                    ..
                }) if *output_bits == bits
                    && length.is_none_or(|expected| expected as usize == len) => {}
                _ => {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: format!(
                            "integer-array constant width {bits} and length {len} do not match result type"
                        ),
                    });
                }
            }
        }
        JeffOpPayload::IntegerArrayZero { bits } => {
            if !crate::types::is_valid_int_width(*bits) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "integer-array zero uses an invalid bit width".to_string(),
                });
            }
            if op.outputs.len() != 1
                || !matches!(
                    op.outputs.first(),
                    Some(JeffValue {
                        ty: JeffType::IntArray { bits: output_bits, .. },
                        ..
                    }) if *output_bits == *bits
                )
            {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: format!("integer-array zero width {bits} does not match result type"),
                });
            }
        }
        JeffOpPayload::FloatConstant(constant) => {
            let precision = match constant {
                JeffFloatConstant::Const32(_) => crate::types::FloatPrecision::Float32,
                JeffFloatConstant::Const64(_) => crate::types::FloatPrecision::Float64,
            };
            if op.outputs.len() != 1
                || !matches!(
                    op.outputs.first(),
                    Some(JeffValue {
                        ty: JeffType::Float { precision: output_precision },
                        ..
                    }) if *output_precision == precision
                )
            {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: format!(
                        "float constant precision {} does not match result type",
                        precision
                    ),
                });
            }
        }
        JeffOpPayload::FloatArrayConstant(constant) => {
            let (precision, len) = match constant {
                JeffFloatArrayConstant::Const32(values) => {
                    (crate::types::FloatPrecision::Float32, values.len())
                }
                JeffFloatArrayConstant::Const64(values) => {
                    (crate::types::FloatPrecision::Float64, values.len())
                }
            };
            if op.outputs.len() != 1 {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "float-array constant requires exactly one result".to_string(),
                });
            }
            match op.outputs.first() {
                Some(JeffValue {
                    ty:
                        JeffType::FloatArray {
                            precision: output_precision,
                            length,
                        },
                    ..
                }) if *output_precision == precision
                    && length.is_none_or(|expected| expected as usize == len) => {}
                _ => {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: format!(
                            "float-array constant precision {} and length {len} do not match result type",
                            precision
                        ),
                    });
                }
            }
        }
        JeffOpPayload::FloatArrayZero { precision }
            if op.outputs.len() == 1
                && matches!(
                    op.outputs.first(),
                    Some(JeffValue {
                        ty: JeffType::FloatArray {
                            precision: output_precision,
                            ..
                        },
                        ..
                    }) if *output_precision == *precision
                ) => {}
        JeffOpPayload::FloatArrayZero { precision } => {
            return Err(JeffPlironError::InvalidOpPayload {
                kind: kind.to_string(),
                reason: format!(
                    "float-array zero precision {} does not match result type",
                    precision
                ),
            });
        }
        _ => {}
    }
    Ok(())
}

fn validate_op_payload(op: &JeffOp, function_count: usize) -> JeffResult<()> {
    let kind = op.kind.semantic_name();
    validate_constant_payload(op)?;
    if matches!(
        op.kind,
        JeffOpKind::GPhase
            | JeffOpKind::I
            | JeffOpKind::X
            | JeffOpKind::Y
            | JeffOpKind::Z
            | JeffOpKind::S
            | JeffOpKind::T
            | JeffOpKind::R1
            | JeffOpKind::Rx
            | JeffOpKind::Ry
            | JeffOpKind::Rz
            | JeffOpKind::H
            | JeffOpKind::U
            | JeffOpKind::Swap
            | JeffOpKind::Custom
            | JeffOpKind::Ppr
    ) && let JeffOpPayload::Gate(gate) = &op.payload
    {
        if gate.control_count > u8::MAX as usize {
            return Err(JeffPlironError::InvalidRepresentability(
                "JEFF gate control count".to_string(),
                gate.control_count.to_string(),
            ));
        }
        if let Some(power) = gate.power
            && !(0..=u8::MAX as i32).contains(&power)
        {
            return Err(JeffPlironError::InvalidRepresentability(
                "JEFF gate power".to_string(),
                power.to_string(),
            ));
        }
    }
    match op.kind {
        JeffOpKind::IntConst => {
            if !matches!(op.payload, JeffOpPayload::IntegerConstant(_)) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "integer constant payload is required".to_string(),
                });
            }
        }
        JeffOpKind::IntArrayConst => {
            if !matches!(op.payload, JeffOpPayload::IntegerArrayConstant(_)) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "integer-array constant payload is required".to_string(),
                });
            }
        }
        JeffOpKind::IntArrayZero => {
            if !matches!(op.payload, JeffOpPayload::IntegerArrayZero { .. }) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "integer-array zero bit-width payload is required".to_string(),
                });
            }
        }
        JeffOpKind::FloatConst => {
            if !matches!(op.payload, JeffOpPayload::FloatConstant(_)) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "float constant payload is required".to_string(),
                });
            }
        }
        JeffOpKind::FloatArrayConst => {
            if !matches!(op.payload, JeffOpPayload::FloatArrayConstant(_)) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "float-array constant payload is required".to_string(),
                });
            }
        }
        JeffOpKind::FloatArrayZero => {
            if !matches!(op.payload, JeffOpPayload::FloatArrayZero { .. }) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "float-array zero precision payload is required".to_string(),
                });
            }
        }
        JeffOpKind::FuncCall => {
            let Some(function_id) = (match &op.payload {
                JeffOpPayload::FunctionCall { function_id } => Some(*function_id),
                _ => None,
            }) else {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "function-call target payload is required".to_string(),
                });
            };
            if u16::try_from(function_id).is_err() {
                return Err(JeffPlironError::InvalidRepresentability(
                    "JEFF function call target".to_string(),
                    format!("{function_id} cannot be represented by u16"),
                ));
            }
            if function_id as usize >= function_count {
                return Err(JeffPlironError::InvalidFunctionId {
                    function_id,
                    function_count,
                });
            }
        }
        JeffOpKind::ScfSwitch => {
            if !matches!(op.payload, JeffOpPayload::Switch { .. }) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "switch branch payload is required".to_string(),
                });
            }
        }
        JeffOpKind::ScfFor => {
            if !matches!(op.payload, JeffOpPayload::For { .. }) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "for-loop region payload is required".to_string(),
                });
            }
        }
        JeffOpKind::ScfWhile => {
            if !matches!(op.payload, JeffOpPayload::While { .. }) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "while-loop before/after payload is required".to_string(),
                });
            }
        }
        JeffOpKind::Custom | JeffOpKind::Ppr => {
            let Some(gate) = (match &op.payload {
                JeffOpPayload::Gate(gate) => Some(gate),
                _ => None,
            }) else {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "gate payload is required".to_string(),
                });
            };
            if gate.control_count > u8::MAX as usize {
                return Err(JeffPlironError::InvalidRepresentability(
                    "JEFF gate control count".to_string(),
                    gate.control_count.to_string(),
                ));
            }
            if let Some(power) = gate.power
                && !(0..=u8::MAX as i32).contains(&power)
            {
                return Err(JeffPlironError::InvalidRepresentability(
                    "JEFF gate power".to_string(),
                    power.to_string(),
                ));
            }
            if op.kind == JeffOpKind::Custom {
                if gate.custom.is_empty() && gate.gate_name.is_none() {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "custom gate name is required".to_string(),
                    });
                }
                if !gate.custom.is_empty() && gate.custom.len() != 3 {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "custom gate payload must contain name, qubit count, and parameter count".to_string(),
                    });
                }
                if gate.custom.len() >= 2 && gate.custom[1].parse::<u8>().is_err() {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "custom gate qubit count is not u8".to_string(),
                    });
                }
                if gate.custom.len() >= 3 && gate.custom[2].parse::<u8>().is_err() {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "custom gate parameter count is not u8".to_string(),
                    });
                }
            }
            if op.kind == JeffOpKind::Ppr {
                let paulis = gate
                    .pauli_string
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches("PauliString(")
                    .trim_end_matches(')');
                if paulis.is_empty() {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "PPR Pauli string is required".to_string(),
                    });
                }
                if paulis.len() > u32::MAX as usize {
                    return Err(JeffPlironError::InvalidRepresentability(
                        "JEFF PPR Pauli string".to_string(),
                        "Pauli string exceeds u32 length".to_string(),
                    ));
                }
                if paulis
                    .chars()
                    .any(|pauli| !matches!(pauli, 'I' | 'X' | 'Y' | 'Z'))
                {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "PPR Pauli string contains an invalid operator".to_string(),
                    });
                }
            }
        }
        _ => {
            let well_known_gate = matches!(
                op.kind,
                JeffOpKind::GPhase
                    | JeffOpKind::I
                    | JeffOpKind::X
                    | JeffOpKind::Y
                    | JeffOpKind::Z
                    | JeffOpKind::S
                    | JeffOpKind::T
                    | JeffOpKind::R1
                    | JeffOpKind::Rx
                    | JeffOpKind::Ry
                    | JeffOpKind::Rz
                    | JeffOpKind::H
                    | JeffOpKind::U
                    | JeffOpKind::Swap
            );
            if well_known_gate {
                if !matches!(op.payload, JeffOpPayload::None | JeffOpPayload::Gate(_)) {
                    return Err(JeffPlironError::InvalidOpPayload {
                        kind: kind.to_string(),
                        reason: "well-known gate payload is invalid".to_string(),
                    });
                }
            } else if !matches!(op.payload, JeffOpPayload::None) {
                return Err(JeffPlironError::InvalidOpPayload {
                    kind: kind.to_string(),
                    reason: "operation kind does not accept a payload".to_string(),
                });
            }
        }
    }

    let representable_value_count = op.inputs.len().max(op.outputs.len());
    if representable_value_count > u32::MAX as usize {
        return Err(JeffPlironError::InvalidRepresentability(
            "JEFF operation boundary".to_string(),
            format!("{representable_value_count} ports exceed u32"),
        ));
    }
    Ok(())
}

fn validate_op_snapshot(
    op: &JeffOp,
    function: &JeffFunction,
    function_name: &str,
    outputs: bool,
) -> JeffResult<()> {
    let ids = if outputs {
        &op.output_ids
    } else {
        &op.input_ids
    };
    let snapshots = if outputs { &op.outputs } else { &op.inputs };
    if !ids.is_empty() && ids.len() != snapshots.len() {
        return Err(JeffPlironError::ValueSnapshotMismatch {
            function: function_name.to_string(),
            value_id: 0,
            reason: format!(
                "{} ID count {} does not match snapshot count {}",
                if outputs { "output" } else { "input" },
                ids.len(),
                snapshots.len()
            ),
        });
    }

    let value_count = jeff_function_value_count(function);
    for (position, snapshot) in snapshots.iter().enumerate() {
        let id = if !ids.is_empty() {
            Some(ids[position])
        } else {
            snapshot.index
        };
        if let Some(id) = id {
            if id >= value_count {
                return Err(JeffPlironError::InvalidValueId {
                    function: function_name.to_string(),
                    value_id: id,
                    value_count,
                });
            }
            if !ids.is_empty()
                && let Some(snapshot_id) = snapshot.index
                && snapshot_id != id
            {
                return Err(JeffPlironError::ValueSnapshotMismatch {
                    function: function_name.to_string(),
                    value_id: id,
                    reason: format!(
                        "{} snapshot index {snapshot_id} conflicts with authoritative ID {id}",
                        if outputs { "output" } else { "input" }
                    ),
                });
            }
            if let Some(table_value) = function.values.entries.get(id) {
                validate_canonical_value_snapshot(
                    function_name,
                    if outputs { "output" } else { "input" },
                    id,
                    snapshot,
                    table_value,
                )?;
            }
        } else if !function.values.entries.is_empty() {
            return Err(JeffPlironError::ValueSnapshotMismatch {
                function: function_name.to_string(),
                value_id: position,
                reason: "operation snapshot is missing a canonical value ID".to_string(),
            });
        }
    }
    Ok(())
}

fn validate_jeff_region(
    region: &JeffRegion,
    function: &JeffFunction,
    function_name: &str,
    function_count: usize,
) -> JeffResult<()> {
    if region.sources.len() > u32::MAX as usize
        || region.targets.len() > u32::MAX as usize
        || region.ops.len() > u32::MAX as usize
    {
        return Err(JeffPlironError::InvalidRepresentability(
            "JEFF region".to_string(),
            "sources, targets, or operations exceed u32 limits".to_string(),
        ));
    }
    let value_count = jeff_function_value_count(function);
    for id in region.sources.iter().chain(&region.targets) {
        if *id >= value_count {
            return Err(JeffPlironError::InvalidValueId {
                function: function_name.to_string(),
                value_id: *id,
                value_count,
            });
        }
    }

    for op in &region.ops {
        if op.inputs.len() > u32::MAX as usize || op.outputs.len() > u32::MAX as usize {
            return Err(JeffPlironError::InvalidRepresentability(
                "JEFF operation boundary".to_string(),
                "input or output port count exceeds u32".to_string(),
            ));
        }
        validate_op_payload(op, function_count)?;
        validate_op_snapshot(op, function, function_name, false)?;
        validate_op_snapshot(op, function, function_name, true)?;

        for value in op.inputs.iter().chain(&op.outputs) {
            if !value.ty.validate() {
                return Err(JeffPlironError::InvalidType(value.ty.to_string()));
            }
        }
        let ids = op.input_ids.iter().chain(&op.output_ids).copied().chain(
            op.inputs
                .iter()
                .chain(&op.outputs)
                .filter_map(|value| value.index),
        );
        for id in ids {
            if id >= value_count {
                return Err(JeffPlironError::InvalidValueId {
                    function: function_name.to_string(),
                    value_id: id,
                    value_count,
                });
            }
        }

        if let JeffOpPayload::FunctionCall { function_id } = &op.payload {
            let function_id = *function_id;
            if function_id as usize >= function_count {
                return Err(JeffPlironError::InvalidFunctionId {
                    function_id,
                    function_count,
                });
            }
        }
        match &op.payload {
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                for branch in branches {
                    validate_jeff_region(branch, function, function_name, function_count)?;
                }
                if let Some(default) = default_branch {
                    validate_jeff_region(default, function, function_name, function_count)?;
                }
            }
            JeffOpPayload::For { region } => {
                validate_jeff_region(region, function, function_name, function_count)?;
            }
            JeffOpPayload::While { before, after } => {
                validate_jeff_region(before, function, function_name, function_count)?;
                validate_jeff_region(after, function, function_name, function_count)?;
            }
            _ => {}
        }
    }
    Ok(())
}
