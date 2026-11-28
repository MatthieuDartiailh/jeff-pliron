use crate::{
    attributes::StringTable,
    error::{JeffPlironError, JeffResult},
    types::JeffType,
};
use pliron::derive::pliron_op;

pub type JeffValueId = usize;
pub type JeffFunctionId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub fn semantic_name(&self) -> &'static str {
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
    /// Validate cross-references and stable IDs without requiring JEFF binary
    /// conversion or another dialect.
    pub fn validate(&self) -> JeffResult<()> {
        if let Some(entrypoint) = self.entrypoint
            && entrypoint as usize >= self.functions.len()
        {
            return Err(JeffPlironError::InvalidFunctionId {
                function_id: entrypoint,
                function_count: self.functions.len(),
            });
        }

        for (function_id, function) in self.functions.iter().enumerate() {
            let function_name = function
                .name
                .clone()
                .unwrap_or_else(|| format!("func{function_id}"));

            for (value_id, value) in function.values.entries.iter().enumerate() {
                if let Some(index) = value.index
                    && index != value_id
                {
                    return Err(JeffPlironError::InvalidValueId {
                        function: function_name.clone(),
                        value_id: index,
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

            for region in &function.regions {
                validate_jeff_region(region, function, &function_name, self.functions.len())?;
            }
        }
        Ok(())
    }
}

fn jeff_function_value_count(function: &JeffFunction) -> usize {
    let mut count = function.values.entries.len();
    for value in function.arguments.iter().chain(&function.results) {
        if let Some(index) = value.index {
            count = count.max(index + 1);
        }
    }
    for region in &function.regions {
        count = count.max(region_source_count(region));
    }
    count
}

fn region_source_count(region: &JeffRegion) -> usize {
    let mut count = 0usize;
    for id in region.sources.iter().chain(&region.targets) {
        count = count.max(*id + 1);
    }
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
                    count = count.max(region_source_count(branch));
                }
                if let Some(default) = default_branch {
                    count = count.max(region_source_count(default));
                }
            }
            JeffOpPayload::For { region } => {
                count = count.max(region_source_count(region));
            }
            JeffOpPayload::While { before, after } => {
                count = count.max(region_source_count(before));
                count = count.max(region_source_count(after));
            }
            _ => {}
        }
    }
    count
}

fn validate_jeff_region(
    region: &JeffRegion,
    function: &JeffFunction,
    function_name: &str,
    function_count: usize,
) -> JeffResult<()> {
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
