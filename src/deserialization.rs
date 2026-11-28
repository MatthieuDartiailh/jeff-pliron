use std::{fs, path::Path};

use jeff::reader::optype::{
    ControlFlowOp, FuncOp, GateOp, GateOpType, OpType, QubitOp, QubitRegisterOp, WellKnownGate,
};
use jeff::reader::{
    Function as UpstreamFunction, FunctionIOValue as UpstreamFunctionIOValue,
    Module as UpstreamModule, Operation as UpstreamOperation, Region as UpstreamRegion,
    WireValue as UpstreamWireValue,
};
use jeff::types::Type as UpstreamType;
use jeff::{Jeff, reader::ReadJeff};

use crate::{
    attributes::{GateMetadata, JeffMeta, JeffMetaPayload, JeffMetaValue},
    error::{JeffPlironError, JeffResult},
    ops::{
        JeffFloatArrayConstant, JeffFloatConstant, JeffFunction, JeffFunctionKind,
        JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule, JeffOp, JeffOpKind,
        JeffOpPayload, JeffRegion, JeffValue, JeffValueTable,
    },
    types::JeffType,
};

#[deprecated(note = "use deserialize_from_bytes for JEFF binary input")]
pub fn deserialize_module(module: &JeffModule) -> JeffResult<JeffModule> {
    module.validate()?;
    let mut rebuilt = module.clone();
    for function in &mut rebuilt.functions {
        if let Some(kind) = function.kind
            && kind == JeffFunctionKind::Definition
            && function.regions.len() != 1
        {
            return Err(JeffPlironError::InvalidFunctionShape(format!(
                "definition {} has {} regions",
                function
                    .name
                    .clone()
                    .unwrap_or_else(|| "anonymous".to_string()),
                function.regions.len()
            )));
        }
    }
    Ok(rebuilt)
}

#[deprecated(
    note = "use deserialize_module for in-memory normalization or deserialize_from_bytes for JEFF binaries"
)]
pub fn deserialize_jeff_module(module: &JeffModule) -> JeffResult<JeffModule> {
    module.validate()?;
    Ok(module.clone())
}

/// Read and import a JEFF binary file.
pub fn deserialize_from_file(path: impl AsRef<Path>) -> JeffResult<JeffModule> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|error| JeffPlironError::ReadFileFailed {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    deserialize_from_bytes(&bytes)
}

/// Read and import a JEFF binary buffer.
pub fn deserialize_from_bytes(bytes: &[u8]) -> JeffResult<JeffModule> {
    let mut slice = bytes;
    let message = capnp::serialize::read_message_from_flat_slice(
        &mut slice,
        capnp::message::ReaderOptions::new(),
    )
    .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    let raw = message
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    validate_raw_module(raw).map_err(|error| JeffPlironError::MalformedJeff {
        context: "module".to_string(),
        reason: error,
    })?;

    let jeff = Jeff::read(bytes)?;
    let module = jeff.module();
    let mut converted = deserialize_module_from_upstream(&module)?;

    let mut slice = bytes;
    let message = capnp::serialize::read_message_from_flat_slice(
        &mut slice,
        capnp::message::ReaderOptions::new(),
    )
    .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    let raw = message
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    enrich_module_metadata(raw, &mut converted)?;

    converted.validate().map(|_| converted)
}

fn validate_raw_module(raw: jeff::jeff_capnp::module::Reader<'_>) -> Result<(), String> {
    let strings = raw
        .get_strings()
        .map_err(|error| format!("module string table: {error}"))?;
    validate_raw_metadata(
        strings,
        raw.get_metadata()
            .map_err(|error| format!("module metadata: {error}"))?,
        "module",
    )?;

    let function_count = raw
        .get_functions()
        .map_err(|error| format!("module functions: {error}"))?
        .len() as usize;
    let entrypoint = raw.get_entrypoint();
    if function_count == 0 {
        if entrypoint != 0 {
            return Err(format!(
                "module entrypoint {entrypoint} is set but module has no functions"
            ));
        }
    } else if entrypoint as usize >= function_count {
        return Err(format!(
            "module entrypoint {entrypoint} is outside function table of size {function_count}"
        ));
    }

    let functions = raw
        .get_functions()
        .map_err(|error| format!("module functions: {error}"))?;
    for (function_index, function) in functions.iter().enumerate() {
        let context = format!("function {function_index}");
        let name_index = function.get_name();
        if name_index as usize >= strings.len() as usize {
            return Err(format!(
                "{context} name index {name_index} is outside string table of size {}",
                strings.len()
            ));
        }
        validate_raw_metadata(
            strings,
            function
                .get_metadata()
                .map_err(|error| format!("{context} metadata: {error}"))?,
            &context,
        )?;

        match function
            .which()
            .map_err(|error| format!("{context} union: {error}"))?
        {
            jeff::jeff_capnp::function::Which::Declaration(declaration) => {
                let inputs = declaration
                    .get_inputs()
                    .map_err(|error| format!("{context} declaration inputs: {error}"))?;
                for (index, value) in inputs.iter().enumerate() {
                    validate_raw_value(
                        strings,
                        value,
                        &format!("{context} declaration input {index}"),
                    )?;
                }
                let outputs = declaration
                    .get_outputs()
                    .map_err(|error| format!("{context} declaration outputs: {error}"))?;
                for (index, value) in outputs.iter().enumerate() {
                    validate_raw_value(
                        strings,
                        value,
                        &format!("{context} declaration output {index}"),
                    )?;
                }
            }
            jeff::jeff_capnp::function::Which::Definition(definition) => {
                let values = definition
                    .get_values()
                    .map_err(|error| format!("{context} value table: {error}"))?;
                let value_count = values.len() as usize;
                for (index, value) in values.iter().enumerate() {
                    validate_raw_value(strings, value, &format!("{context} value {index}"))?;
                }
                let body = definition
                    .get_body()
                    .map_err(|error| format!("{context} body: {error}"))?;
                validate_raw_region(
                    strings,
                    body,
                    value_count,
                    function_count,
                    &format!("{context} body"),
                )?;
            }
        }
    }
    Ok(())
}

fn validate_raw_metadata(
    strings: capnp::text_list::Reader<'_>,
    entries: capnp::struct_list::Reader<'_, jeff::jeff_capnp::meta::Owned>,
    context: &str,
) -> Result<(), String> {
    let string_count = strings.len();
    for (index, entry) in entries.iter().enumerate() {
        let name_index = entry.get_name();
        if name_index as usize >= string_count as usize {
            return Err(format!(
                "{context} metadata entry {index} references string index {name_index}, but table has {string_count} entries"
            ));
        }
        let name = strings
            .get(name_index as u32)
            .map_err(|error| format!("{context} metadata name {name_index}: {error}"))?
            .to_str()
            .map_err(|error| format!("{context} metadata name {name_index}: {error}"))?;
        let _ = name;
    }
    Ok(())
}

fn validate_raw_value(
    strings: capnp::text_list::Reader<'_>,
    value: jeff::jeff_capnp::value::Reader<'_>,
    context: &str,
) -> Result<(), String> {
    let ty = value
        .get_type()
        .map_err(|error| format!("{context} type: {error}"))?;
    match ty
        .which()
        .map_err(|error| format!("{context} type union: {error}"))?
    {
        jeff::jeff_capnp::type_::Which::Qubit(_) => {}
        jeff::jeff_capnp::type_::Which::Qureg(qureg) => {
            match qureg
                .which()
                .map_err(|error| format!("{context} qureg length: {error}"))?
            {
                jeff::jeff_capnp::type_::qureg::Which::Static(length) => {
                    if length == 0 {
                        return Err(format!("{context} has zero static qureg length"));
                    }
                }
                jeff::jeff_capnp::type_::qureg::Which::Dynamic(_) => {}
            }
        }
        jeff::jeff_capnp::type_::Which::Int(bits) => {
            if !matches!(bits, 1 | 8 | 16 | 32 | 64) {
                return Err(format!("{context} has invalid integer width {bits}"));
            }
        }
        jeff::jeff_capnp::type_::Which::IntArray(array) => {
            if !matches!(array.get_bitwidth(), 1 | 8 | 16 | 32 | 64) {
                return Err(format!(
                    "{context} has invalid integer-array width {}",
                    array.get_bitwidth()
                ));
            }
            match array
                .get_length()
                .which()
                .map_err(|error| format!("{context} integer-array length: {error}"))?
            {
                jeff::jeff_capnp::type_::int_array::length::Which::Static(length) => {
                    if length == 0 {
                        return Err(format!("{context} has zero static integer-array length"));
                    }
                }
                jeff::jeff_capnp::type_::int_array::length::Which::Dynamic(_) => {}
            }
        }
        jeff::jeff_capnp::type_::Which::Float(precision) => {
            let precision = precision.map_err(|error| format!("{context} float type: {error}"))?;
            match precision {
                jeff::jeff_capnp::FloatPrecision::Float32
                | jeff::jeff_capnp::FloatPrecision::Float64 => {}
            }
        }
        jeff::jeff_capnp::type_::Which::FloatArray(array) => {
            match array
                .get_length()
                .which()
                .map_err(|error| format!("{context} float-array length: {error}"))?
            {
                jeff::jeff_capnp::type_::float_array::length::Which::Static(length) => {
                    if length == 0 {
                        return Err(format!("{context} has zero static float-array length"));
                    }
                }
                jeff::jeff_capnp::type_::float_array::length::Which::Dynamic(_) => {}
            }
        }
    }
    validate_raw_metadata(
        strings,
        value
            .get_metadata()
            .map_err(|error| format!("{context} metadata: {error}"))?,
        context,
    )
}

fn validate_raw_region(
    strings: capnp::text_list::Reader<'_>,
    region: jeff::jeff_capnp::region::Reader<'_>,
    value_count: usize,
    function_count: usize,
    context: &str,
) -> Result<(), String> {
    validate_raw_metadata(
        strings,
        region
            .get_metadata()
            .map_err(|error| format!("{context} metadata: {error}"))?,
        context,
    )?;

    let sources = region
        .get_sources()
        .map_err(|error| format!("{context} sources: {error}"))?;
    for (index, value_id) in sources.iter().enumerate() {
        if value_id as usize >= value_count {
            return Err(format!(
                "{context} source {index} references value {value_id}, but value table has {value_count} entries"
            ));
        }
    }
    let targets = region
        .get_targets()
        .map_err(|error| format!("{context} targets: {error}"))?;
    for (index, value_id) in targets.iter().enumerate() {
        if value_id as usize >= value_count {
            return Err(format!(
                "{context} target {index} references value {value_id}, but value table has {value_count} entries"
            ));
        }
    }
    let operations = region
        .get_operations()
        .map_err(|error| format!("{context} operations: {error}"))?;
    for (index, op) in operations.iter().enumerate() {
        validate_raw_operation(
            strings,
            op,
            value_count,
            function_count,
            &format!("{context} operation {index}"),
        )?;
    }
    Ok(())
}

fn validate_raw_operation(
    strings: capnp::text_list::Reader<'_>,
    op: jeff::jeff_capnp::op::Reader<'_>,
    value_count: usize,
    function_count: usize,
    context: &str,
) -> Result<(), String> {
    validate_raw_metadata(
        strings,
        op.get_metadata()
            .map_err(|error| format!("{context} metadata: {error}"))?,
        context,
    )?;
    let inputs = op
        .get_inputs()
        .map_err(|error| format!("{context} inputs: {error}"))?;
    for (index, value_id) in inputs.iter().enumerate() {
        if value_id as usize >= value_count {
            return Err(format!(
                "{context} input {index} references value {value_id}, but value table has {value_count} entries"
            ));
        }
    }
    let outputs = op
        .get_outputs()
        .map_err(|error| format!("{context} outputs: {error}"))?;
    for (index, value_id) in outputs.iter().enumerate() {
        if value_id as usize >= value_count {
            return Err(format!(
                "{context} output {index} references value {value_id}, but value table has {value_count} entries"
            ));
        }
    }

    let instruction = op.get_instruction();
    match instruction
        .which()
        .map_err(|error| format!("{context} instruction union: {error}"))?
    {
        jeff::jeff_capnp::op::instruction::Which::Qubit(qubit) => {
            let qubit = qubit.map_err(|error| format!("{context} qubit instruction: {error}"))?;
            if let jeff::jeff_capnp::qubit_op::Which::Gate(gate) = qubit
                .which()
                .map_err(|error| format!("{context} qubit union: {error}"))?
            {
                let gate = gate.map_err(|error| format!("{context} gate: {error}"))?;
                match gate
                    .which()
                    .map_err(|error| format!("{context} gate union: {error}"))?
                {
                    jeff::jeff_capnp::qubit_gate::Which::WellKnown(well_known) => {
                        let _ = well_known.map_err(|error| {
                            format!("{context} unknown well-known gate: {error}")
                        })?;
                    }
                    jeff::jeff_capnp::qubit_gate::Which::Custom(custom) => {
                        let name_index = custom.get_name();
                        if name_index as usize >= strings.len() as usize {
                            return Err(format!(
                                "{context} custom gate name index {name_index} outside string table of size {}",
                                strings.len()
                            ));
                        }
                        let name = strings
                            .get(name_index as u32)
                            .map_err(|error| format!("{context} custom gate name: {error}"))?
                            .to_str()
                            .map_err(|error| format!("{context} custom gate name: {error}"))?;
                        if name.is_empty() {
                            return Err(format!("{context} custom gate name is empty"));
                        }
                    }
                    jeff::jeff_capnp::qubit_gate::Which::Ppr(ppr) => {
                        let paulis = ppr
                            .get_pauli_string()
                            .map_err(|error| format!("{context} PPR string: {error}"))?;
                        for (index, pauli) in paulis.iter().enumerate() {
                            pauli.map_err(|error| {
                                format!("{context} PPR Pauli at {index}: {error}")
                            })?;
                        }
                    }
                }
            }
        }
        jeff::jeff_capnp::op::instruction::Which::Qureg(qureg) => {
            let qureg = qureg.map_err(|error| format!("{context} qureg instruction: {error}"))?;
            qureg
                .which()
                .map_err(|error| format!("{context} qureg union: {error}"))?;
        }
        jeff::jeff_capnp::op::instruction::Which::Int(int_op) => {
            let int_op = int_op.map_err(|error| format!("{context} int instruction: {error}"))?;
            int_op
                .which()
                .map_err(|error| format!("{context} int union: {error}"))?;
        }
        jeff::jeff_capnp::op::instruction::Which::IntArray(int_array) => {
            let int_array =
                int_array.map_err(|error| format!("{context} int-array instruction: {error}"))?;
            match int_array
                .which()
                .map_err(|error| format!("{context} int-array union: {error}"))?
            {
                jeff::jeff_capnp::int_array_op::Which::Const1(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} int1 array constant: {error}"))?;
                }
                jeff::jeff_capnp::int_array_op::Which::Const8(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} int8 array constant: {error}"))?;
                }
                jeff::jeff_capnp::int_array_op::Which::Const16(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} int16 array constant: {error}"))?;
                }
                jeff::jeff_capnp::int_array_op::Which::Const32(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} int32 array constant: {error}"))?;
                }
                jeff::jeff_capnp::int_array_op::Which::Const64(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} int64 array constant: {error}"))?;
                }
                jeff::jeff_capnp::int_array_op::Which::Zero(bits)
                    if !matches!(bits, 1 | 8 | 16 | 32 | 64) =>
                {
                    return Err(format!(
                        "{context} int-array zero has invalid bit width {bits}"
                    ));
                }
                jeff::jeff_capnp::int_array_op::Which::Zero(_) => {}
                _ => {}
            }
        }
        jeff::jeff_capnp::op::instruction::Which::Float(float_op) => {
            let float_op =
                float_op.map_err(|error| format!("{context} float instruction: {error}"))?;
            float_op
                .which()
                .map_err(|error| format!("{context} float union: {error}"))?;
        }
        jeff::jeff_capnp::op::instruction::Which::FloatArray(float_array) => {
            let float_array = float_array
                .map_err(|error| format!("{context} float-array instruction: {error}"))?;
            match float_array
                .which()
                .map_err(|error| format!("{context} float-array union: {error}"))?
            {
                jeff::jeff_capnp::float_array_op::Which::Const32(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} float32 array constant: {error}"))?;
                }
                jeff::jeff_capnp::float_array_op::Which::Const64(values) => {
                    let _ = values
                        .map_err(|error| format!("{context} float64 array constant: {error}"))?;
                }
                jeff::jeff_capnp::float_array_op::Which::Zero(precision) => {
                    let _ = precision.map_err(|error| {
                        format!("{context} float-array zero precision: {error}")
                    })?;
                }
                _ => {}
            }
        }
        jeff::jeff_capnp::op::instruction::Which::Scf(scf) => {
            let scf = scf.map_err(|error| format!("{context} SCF instruction: {error}"))?;
            match scf
                .which()
                .map_err(|error| format!("{context} SCF union: {error}"))?
            {
                jeff::jeff_capnp::scf_op::Which::Switch(switch) => {
                    let branches = switch
                        .get_branches()
                        .map_err(|error| format!("{context} switch branches: {error}"))?;
                    for (index, branch) in branches.iter().enumerate() {
                        validate_raw_region(
                            strings,
                            branch,
                            value_count,
                            function_count,
                            &format!("{context} switch branch {index}"),
                        )?;
                    }
                    if switch.has_default() {
                        let default = switch
                            .get_default()
                            .map_err(|error| format!("{context} switch default: {error}"))?;
                        validate_raw_region(
                            strings,
                            default,
                            value_count,
                            function_count,
                            &format!("{context} switch default"),
                        )?;
                    }
                }
                jeff::jeff_capnp::scf_op::Which::For(region) => {
                    let region =
                        region.map_err(|error| format!("{context} for region: {error}"))?;
                    validate_raw_region(
                        strings,
                        region,
                        value_count,
                        function_count,
                        &format!("{context} for region"),
                    )?;
                }
                jeff::jeff_capnp::scf_op::Which::While(while_op) => {
                    let before = while_op
                        .get_before()
                        .map_err(|error| format!("{context} while before: {error}"))?;
                    let after = while_op
                        .get_after()
                        .map_err(|error| format!("{context} while after: {error}"))?;
                    validate_raw_region(
                        strings,
                        before,
                        value_count,
                        function_count,
                        &format!("{context} while before"),
                    )?;
                    validate_raw_region(
                        strings,
                        after,
                        value_count,
                        function_count,
                        &format!("{context} while after"),
                    )?;
                }
            }
        }
        jeff::jeff_capnp::op::instruction::Which::Func(func) => {
            let func = func.map_err(|error| format!("{context} function call: {error}"))?;
            let target = func.get_func_call();
            if target as usize >= function_count {
                return Err(format!(
                    "{context} calls function {target}, but module has {function_count} functions"
                ));
            }
        }
    }
    Ok(())
}

fn deserialize_upstream_value_like<V>(value: &V) -> JeffResult<JeffValue>
where
    V: UpstreamValueLike,
{
    let ty = JeffType::from(value.jeff_type());
    if !ty.validate() {
        return Err(JeffPlironError::InvalidType(ty.to_string()));
    }
    let mut result = JeffValue {
        ty,
        name: None,
        index: value.jeff_id(),
        metadata: Vec::new(),
        metadata_payload: Vec::new(),
    };
    if let Some(id) = value.jeff_id() {
        result.index = Some(id);
    }
    Ok(result)
}

trait UpstreamValueLike {
    fn jeff_type(&self) -> UpstreamType;
    fn jeff_id(&self) -> Option<usize>;
}

impl<'a> UpstreamValueLike for UpstreamWireValue<'a> {
    fn jeff_type(&self) -> UpstreamType {
        self.ty()
    }

    fn jeff_id(&self) -> Option<usize> {
        Some(self.id() as usize)
    }
}

impl<'a> UpstreamValueLike for UpstreamFunctionIOValue<'a> {
    fn jeff_type(&self) -> UpstreamType {
        self.ty()
    }

    fn jeff_id(&self) -> Option<usize> {
        None
    }
}

pub(crate) fn deserialize_module_from_upstream(
    module: &UpstreamModule<'_>,
) -> JeffResult<JeffModule> {
    let mut strings = crate::attributes::StringTable::new();
    let upstream_strings = module.strings();
    for idx in 0..upstream_strings.len() {
        let value = upstream_strings
            .get(idx as u16, "module string")
            .map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))?;
        strings.intern(value);
    }

    let metadata = Vec::new();
    let metadata_payload = Vec::new();

    let functions = module
        .functions()
        .map(|function| deserialize_upstream_function(&function))
        .collect::<Result<Vec<_>, _>>()?;
    let entrypoint = if functions.is_empty() {
        None
    } else {
        Some(module.entrypoint_id())
    };
    Ok(JeffModule {
        name: None,
        strings,
        functions,
        metadata,
        metadata_payload,
        version: Some(module.version()),
        entrypoint,
        tool: {
            let tool = module.tool();
            (!tool.is_empty()).then(|| tool.to_string())
        },
        tool_version: {
            let tool_version = module.tool_version();
            (!tool_version.is_empty()).then(|| tool_version.to_string())
        },
    })
}

fn deserialize_upstream_function_io(value: UpstreamFunctionIOValue<'_>) -> JeffResult<JeffValue> {
    deserialize_upstream_value_like(&value)
}

fn deserialize_upstream_gate(gate: GateOp<'_>) -> JeffResult<(JeffOpKind, JeffOpPayload)> {
    let kind = match gate.gate_type {
        GateOpType::WellKnown(WellKnownGate::GPhase) => JeffOpKind::GPhase,
        GateOpType::WellKnown(WellKnownGate::I) => JeffOpKind::I,
        GateOpType::WellKnown(WellKnownGate::X) => JeffOpKind::X,
        GateOpType::WellKnown(WellKnownGate::Y) => JeffOpKind::Y,
        GateOpType::WellKnown(WellKnownGate::Z) => JeffOpKind::Z,
        GateOpType::WellKnown(WellKnownGate::S) => JeffOpKind::S,
        GateOpType::WellKnown(WellKnownGate::T) => JeffOpKind::T,
        GateOpType::WellKnown(WellKnownGate::R1) => JeffOpKind::R1,
        GateOpType::WellKnown(WellKnownGate::Rx) => JeffOpKind::Rx,
        GateOpType::WellKnown(WellKnownGate::Ry) => JeffOpKind::Ry,
        GateOpType::WellKnown(WellKnownGate::Rz) => JeffOpKind::Rz,
        GateOpType::WellKnown(WellKnownGate::H) => JeffOpKind::H,
        GateOpType::WellKnown(WellKnownGate::U) => JeffOpKind::U,
        GateOpType::WellKnown(WellKnownGate::Swap) => JeffOpKind::Swap,
        GateOpType::WellKnown(_) => {
            return Err(JeffPlironError::UnsupportedOp(
                "unknown well-known JEFF gate variant".to_string(),
            ));
        }
        GateOpType::Custom { .. } => JeffOpKind::Custom,
        GateOpType::PauliProdRotation { .. } => JeffOpKind::Ppr,
    };

    let gate_name = match gate.gate_type {
        GateOpType::WellKnown(well_known) => Some(well_known.to_string()),
        GateOpType::Custom { name, .. } => Some(name.to_string()),
        GateOpType::PauliProdRotation { .. } => Some("ppr".to_string()),
    };
    let custom = match gate.gate_type {
        GateOpType::Custom {
            name,
            num_qubits,
            num_params,
        } => vec![
            name.to_string(),
            num_qubits.to_string(),
            num_params.to_string(),
        ],
        _ => Vec::new(),
    };
    let pauli_string = match gate.gate_type {
        GateOpType::PauliProdRotation { pauli_string } => Some(pauli_string.to_string()),
        _ => None,
    };
    let payload = JeffOpPayload::Gate(GateMetadata {
        gate_name,
        adjoint: gate.adjoint,
        power: Some(gate.power as i32),
        control_count: gate.control_qubits as usize,
        custom,
        metadata: Vec::new(),
        pauli_string,
    });

    Ok((kind, payload))
}

fn deserialize_upstream_op(op: &UpstreamOperation<'_>) -> JeffResult<JeffOp> {
    let mut payload = JeffOpPayload::None;
    let kind = match op.op_type() {
        OpType::QubitOp(qubit_op) => match qubit_op {
            QubitOp::Alloc => JeffOpKind::QubitAlloc,
            QubitOp::Free => JeffOpKind::QubitFree,
            QubitOp::FreeZero => JeffOpKind::QubitFreeZero,
            QubitOp::Measure => JeffOpKind::QubitMeasure,
            QubitOp::MeasureNd => JeffOpKind::QubitMeasureNd,
            QubitOp::Reset => JeffOpKind::QubitReset,
            QubitOp::Gate(gate) => {
                let (kind, gate_payload) = deserialize_upstream_gate(gate)?;
                payload = gate_payload;
                kind
            }
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF qubit operation variant".to_string(),
                ));
            }
        },
        OpType::QubitRegisterOp(qureg_op) => match qureg_op {
            QubitRegisterOp::Alloc => JeffOpKind::QuregAlloc,
            QubitRegisterOp::Free => JeffOpKind::QuregFree,
            QubitRegisterOp::FreeZero => JeffOpKind::QuregFreeZero,
            QubitRegisterOp::ExtractIndex => JeffOpKind::QuregExtractIndex,
            QubitRegisterOp::InsertIndex => JeffOpKind::QuregInsertIndex,
            QubitRegisterOp::ExtractSlice => JeffOpKind::QuregExtractSlice,
            QubitRegisterOp::InsertSlice => JeffOpKind::QuregInsertSlice,
            QubitRegisterOp::Length => JeffOpKind::QuregLength,
            QubitRegisterOp::Split => JeffOpKind::QuregSplit,
            QubitRegisterOp::Join => JeffOpKind::QuregJoin,
            QubitRegisterOp::Create => JeffOpKind::QuregCreate,
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF qubit-register operation variant".to_string(),
                ));
            }
        },
        OpType::IntOp(int_op) => match int_op {
            jeff::reader::optype::IntOp::Const1(value) => {
                payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const1(value));
                JeffOpKind::IntConst
            }
            jeff::reader::optype::IntOp::Const8(value) => {
                payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(value));
                JeffOpKind::IntConst
            }
            jeff::reader::optype::IntOp::Const16(value) => {
                payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const16(value));
                JeffOpKind::IntConst
            }
            jeff::reader::optype::IntOp::Const32(value) => {
                payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(value));
                JeffOpKind::IntConst
            }
            jeff::reader::optype::IntOp::Const64(value) => {
                payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const64(value));
                JeffOpKind::IntConst
            }
            jeff::reader::optype::IntOp::Add => JeffOpKind::IntAdd,
            jeff::reader::optype::IntOp::Sub => JeffOpKind::IntSub,
            jeff::reader::optype::IntOp::Mul => JeffOpKind::IntMul,
            jeff::reader::optype::IntOp::DivS => JeffOpKind::IntDivS,
            jeff::reader::optype::IntOp::DivU => JeffOpKind::IntDivU,
            jeff::reader::optype::IntOp::Pow => JeffOpKind::IntPow,
            jeff::reader::optype::IntOp::And => JeffOpKind::IntBitAnd,
            jeff::reader::optype::IntOp::Or => JeffOpKind::IntBitOr,
            jeff::reader::optype::IntOp::Xor => JeffOpKind::IntBitXor,
            jeff::reader::optype::IntOp::Not => JeffOpKind::IntNot,
            jeff::reader::optype::IntOp::MinS => JeffOpKind::IntMinS,
            jeff::reader::optype::IntOp::MinU => JeffOpKind::IntMinU,
            jeff::reader::optype::IntOp::MaxS => JeffOpKind::IntMaxS,
            jeff::reader::optype::IntOp::MaxU => JeffOpKind::IntMaxU,
            jeff::reader::optype::IntOp::Eq => JeffOpKind::IntEq,
            jeff::reader::optype::IntOp::LtS => JeffOpKind::IntLtS,
            jeff::reader::optype::IntOp::LteS => JeffOpKind::IntLteS,
            jeff::reader::optype::IntOp::LtU => JeffOpKind::IntLtU,
            jeff::reader::optype::IntOp::LteU => JeffOpKind::IntLteU,
            jeff::reader::optype::IntOp::Abs => JeffOpKind::IntAbs,
            jeff::reader::optype::IntOp::RemS => JeffOpKind::IntRemS,
            jeff::reader::optype::IntOp::RemU => JeffOpKind::IntRemU,
            jeff::reader::optype::IntOp::Shl => JeffOpKind::IntShl,
            jeff::reader::optype::IntOp::Shr => JeffOpKind::IntShr,
            jeff::reader::optype::IntOp::Select => JeffOpKind::IntSelect,
            jeff::reader::optype::IntOp::ExtS => JeffOpKind::IntExtS,
            jeff::reader::optype::IntOp::ExtU => JeffOpKind::IntExtU,
            jeff::reader::optype::IntOp::Trunc => JeffOpKind::IntTrunc,
            jeff::reader::optype::IntOp::ToFloatS => JeffOpKind::IntToFloatS,
            jeff::reader::optype::IntOp::ToFloatU => JeffOpKind::IntToFloatU,
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF integer operation variant".to_string(),
                ));
            }
        },
        OpType::IntArrayOp(int_array_op) => match int_array_op {
            jeff::reader::optype::IntArrayOp::ConstArray1(values) => {
                payload = JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const1(
                    values.values().collect(),
                ));
                JeffOpKind::IntArrayConst
            }
            jeff::reader::optype::IntArrayOp::ConstArray8(values) => {
                payload = JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const8(
                    values.values().collect(),
                ));
                JeffOpKind::IntArrayConst
            }
            jeff::reader::optype::IntArrayOp::ConstArray16(values) => {
                payload = JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const16(
                    values.values().collect(),
                ));
                JeffOpKind::IntArrayConst
            }
            jeff::reader::optype::IntArrayOp::ConstArray32(values) => {
                payload = JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const32(
                    values.values().collect(),
                ));
                JeffOpKind::IntArrayConst
            }
            jeff::reader::optype::IntArrayOp::ConstArray64(values) => {
                payload = JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const64(
                    values.values().collect(),
                ));
                JeffOpKind::IntArrayConst
            }
            jeff::reader::optype::IntArrayOp::Zero { bits } => {
                payload = JeffOpPayload::IntegerArrayZero { bits };
                JeffOpKind::IntArrayZero
            }
            jeff::reader::optype::IntArrayOp::GetIndex => JeffOpKind::IntArrayGetIndex,
            jeff::reader::optype::IntArrayOp::SetIndex => JeffOpKind::IntArraySetIndex,
            jeff::reader::optype::IntArrayOp::Length => JeffOpKind::IntArrayLength,
            jeff::reader::optype::IntArrayOp::Create => JeffOpKind::IntArrayCreate,
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF integer-array operation variant".to_string(),
                ));
            }
        },
        OpType::FloatOp(float_op) => match float_op {
            jeff::reader::optype::FloatOp::Const32(value) => {
                payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const32(value.to_bits()));
                JeffOpKind::FloatConst
            }
            jeff::reader::optype::FloatOp::Const64(value) => {
                payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const64(value.to_bits()));
                JeffOpKind::FloatConst
            }
            jeff::reader::optype::FloatOp::Add => JeffOpKind::FloatAdd,
            jeff::reader::optype::FloatOp::Sub => JeffOpKind::FloatSub,
            jeff::reader::optype::FloatOp::Mul => JeffOpKind::FloatMul,
            jeff::reader::optype::FloatOp::Div => JeffOpKind::FloatDiv,
            jeff::reader::optype::FloatOp::Pow => JeffOpKind::FloatPow,
            jeff::reader::optype::FloatOp::Eq => JeffOpKind::FloatEq,
            jeff::reader::optype::FloatOp::Lt => JeffOpKind::FloatLt,
            jeff::reader::optype::FloatOp::Lte => JeffOpKind::FloatLte,
            jeff::reader::optype::FloatOp::Sqrt => JeffOpKind::FloatSqrt,
            jeff::reader::optype::FloatOp::Abs => JeffOpKind::FloatAbs,
            jeff::reader::optype::FloatOp::Ceil => JeffOpKind::FloatCeil,
            jeff::reader::optype::FloatOp::Floor => JeffOpKind::FloatFloor,
            jeff::reader::optype::FloatOp::IsNan => JeffOpKind::FloatIsNan,
            jeff::reader::optype::FloatOp::IsInf => JeffOpKind::FloatIsInf,
            jeff::reader::optype::FloatOp::Exp => JeffOpKind::FloatExp,
            jeff::reader::optype::FloatOp::Log => JeffOpKind::FloatLog,
            jeff::reader::optype::FloatOp::Sin => JeffOpKind::FloatSin,
            jeff::reader::optype::FloatOp::Cos => JeffOpKind::FloatCos,
            jeff::reader::optype::FloatOp::Tan => JeffOpKind::FloatTan,
            jeff::reader::optype::FloatOp::Asin => JeffOpKind::FloatAsin,
            jeff::reader::optype::FloatOp::Acos => JeffOpKind::FloatAcos,
            jeff::reader::optype::FloatOp::Atan => JeffOpKind::FloatAtan,
            jeff::reader::optype::FloatOp::Atan2 => JeffOpKind::FloatAtan2,
            jeff::reader::optype::FloatOp::Sinh => JeffOpKind::FloatSinh,
            jeff::reader::optype::FloatOp::Cosh => JeffOpKind::FloatCosh,
            jeff::reader::optype::FloatOp::Tanh => JeffOpKind::FloatTanh,
            jeff::reader::optype::FloatOp::Asinh => JeffOpKind::FloatAsinh,
            jeff::reader::optype::FloatOp::Acosh => JeffOpKind::FloatAcosh,
            jeff::reader::optype::FloatOp::Atanh => JeffOpKind::FloatAtanh,
            jeff::reader::optype::FloatOp::Max => JeffOpKind::FloatMax,
            jeff::reader::optype::FloatOp::Min => JeffOpKind::FloatMin,
            jeff::reader::optype::FloatOp::Select => JeffOpKind::FloatSelect,
            jeff::reader::optype::FloatOp::Ext => JeffOpKind::FloatExt,
            jeff::reader::optype::FloatOp::Trunc => JeffOpKind::FloatTrunc,
            jeff::reader::optype::FloatOp::ToSInt => JeffOpKind::FloatToSInt,
            jeff::reader::optype::FloatOp::ToUInt => JeffOpKind::FloatToUInt,
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF float operation variant".to_string(),
                ));
            }
        },
        OpType::FloatArrayOp(float_array_op) => match float_array_op {
            jeff::reader::optype::FloatArrayOp::Const32(values) => {
                payload = JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const32(
                    values.values().map(|value| value.to_bits()).collect(),
                ));
                JeffOpKind::FloatArrayConst
            }
            jeff::reader::optype::FloatArrayOp::Const64(values) => {
                payload = JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const64(
                    values.values().map(|value| value.to_bits()).collect(),
                ));
                JeffOpKind::FloatArrayConst
            }
            jeff::reader::optype::FloatArrayOp::Zero { precision } => {
                payload = JeffOpPayload::FloatArrayZero {
                    precision: precision.into(),
                };
                JeffOpKind::FloatArrayZero
            }
            jeff::reader::optype::FloatArrayOp::GetIndex => JeffOpKind::FloatArrayGetIndex,
            jeff::reader::optype::FloatArrayOp::SetIndex => JeffOpKind::FloatArraySetIndex,
            jeff::reader::optype::FloatArrayOp::Length => JeffOpKind::FloatArrayLength,
            jeff::reader::optype::FloatArrayOp::Create => JeffOpKind::FloatArrayCreate,
            _ => {
                return Err(JeffPlironError::UnsupportedOp(
                    "unknown JEFF float-array operation variant".to_string(),
                ));
            }
        },
        OpType::ControlFlowOp(control_flow) => match *control_flow {
            ControlFlowOp::Switch(switch) => {
                let branches = switch
                    .branches()
                    .map(|region| deserialize_upstream_region(&region))
                    .collect::<JeffResult<Vec<_>>>()?;
                let default_branch = switch
                    .default_branch()
                    .map(|region| deserialize_upstream_region(&region))
                    .transpose()?;
                payload = JeffOpPayload::Switch {
                    branches,
                    default_branch,
                };
                JeffOpKind::ScfSwitch
            }
            ControlFlowOp::For { region } => {
                payload = JeffOpPayload::For {
                    region: deserialize_upstream_region(&region)?,
                };
                JeffOpKind::ScfFor
            }
            ControlFlowOp::While { before, after } => {
                payload = JeffOpPayload::While {
                    before: deserialize_upstream_region(&before)?,
                    after: deserialize_upstream_region(&after)?,
                };
                JeffOpKind::ScfWhile
            }
        },
        OpType::FuncOp(FuncOp { func_idx }) => {
            payload = JeffOpPayload::FunctionCall {
                function_id: func_idx as u32,
            };
            JeffOpKind::FuncCall
        }
        _ => {
            return Err(JeffPlironError::UnsupportedOp(
                "unknown JEFF operation-family variant".to_string(),
            ));
        }
    };

    let mut inputs = Vec::new();
    for value in op.inputs() {
        let value = value.map_err(|err| JeffPlironError::InvalidValueMapping(err.to_string()))?;
        inputs.push(deserialize_upstream_value_like(&value)?);
    }

    let mut outputs = Vec::new();
    for value in op.outputs() {
        let value = value.map_err(|err| JeffPlironError::InvalidValueMapping(err.to_string()))?;
        outputs.push(deserialize_upstream_value_like(&value)?);
    }

    let input_ids = inputs.iter().filter_map(|value| value.index).collect();
    let output_ids = outputs.iter().filter_map(|value| value.index).collect();
    let metadata = Vec::new();
    let metadata_payload = Vec::new();

    Ok(JeffOp {
        kind,
        name: None,
        inputs,
        outputs,
        metadata,
        input_ids,
        output_ids,
        payload,
        metadata_payload,
    })
}

fn deserialize_upstream_function(function: &UpstreamFunction<'_>) -> JeffResult<JeffFunction> {
    let name = Some(function.name().to_string());
    let mut arguments = Vec::new();
    let mut results = Vec::new();
    let mut regions = Vec::new();
    let mut values = JeffValueTable::default();
    let metadata = Vec::new();
    let metadata_payload = Vec::new();

    let kind;

    match function {
        UpstreamFunction::Declaration(decl) => {
            kind = JeffFunctionKind::Declaration;
            for (index, value) in decl.input_types().enumerate() {
                let value =
                    value.map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))?;
                let mut value = deserialize_upstream_function_io(value)?;
                value.index = Some(index);
                arguments.push(value);
            }
            for (index, value) in decl.output_types().enumerate() {
                let value =
                    value.map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))?;
                let mut value = deserialize_upstream_function_io(value)?;
                value.index = Some(arguments.len() + index);
                results.push(value);
            }
        }
        UpstreamFunction::Definition(def) => {
            kind = JeffFunctionKind::Definition;
            for value in def.body().sources() {
                let value =
                    value.map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))?;
                arguments.push(deserialize_upstream_value_like(&value)?);
            }
            for value in def.body().targets() {
                let value =
                    value.map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))?;
                results.push(deserialize_upstream_value_like(&value)?);
            }
            for (id, value) in def.values().iter() {
                let mut value = deserialize_upstream_value_like(&value)?;
                value.index = Some(id as usize);
                values.push(value);
            }
            regions.push(deserialize_upstream_region(&def.body())?);
        }
    }

    Ok(JeffFunction {
        name,
        kind: Some(kind),
        values,
        arguments,
        results,
        regions,
        metadata,
        metadata_payload,
    })
}

fn deserialize_upstream_region(region: &UpstreamRegion<'_>) -> JeffResult<JeffRegion> {
    let sources = region
        .sources()
        .map(|value| {
            value
                .map(|value| value.id() as usize)
                .map_err(|err| JeffPlironError::InvalidValueMapping(err.to_string()))
        })
        .collect::<JeffResult<Vec<_>>>()?;
    let targets = region
        .targets()
        .map(|value| {
            value
                .map(|value| value.id() as usize)
                .map_err(|err| JeffPlironError::InvalidValueMapping(err.to_string()))
        })
        .collect::<JeffResult<Vec<_>>>()?;
    let ops = region
        .operations()
        .map(|op| {
            deserialize_upstream_op(&op)
                .map_err(|err| JeffPlironError::DeserializationFailed(err.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let metadata = Vec::new();
    let metadata_payload = Vec::new();
    Ok(JeffRegion {
        name: None,
        sources,
        targets,
        ops,
        metadata,
        metadata_payload,
    })
}

fn raw_metadata(
    strings: capnp::text_list::Reader<'_>,
    entries: capnp::struct_list::Reader<'_, jeff::jeff_capnp::meta::Owned>,
) -> JeffResult<(Vec<JeffMeta>, Vec<JeffMetaPayload>)> {
    let mut metadata = Vec::new();
    let mut payload = Vec::new();

    for entry in entries.iter() {
        let name_idx = entry.get_name();
        let name = strings
            .get(name_idx as u32)
            .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?
            .to_str()
            .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?
            .to_string();

        let pointer = entry.get_value();
        let value = if pointer.is_null() {
            JeffMetaValue::Null
        } else if let Ok(data) = pointer.get_as::<capnp::data::Reader>() {
            if let Some(tagged) = crate::attributes::decode_tagged_metadata(data) {
                tagged
            } else if let Ok(text) = pointer.get_as::<capnp::text::Reader>() {
                match text.to_str() {
                    Ok(value) => JeffMetaValue::Text(value.to_string()),
                    Err(error) => JeffMetaValue::Unsupported(format!(
                        "JEFF metadata text payload is not valid UTF-8: {error}"
                    )),
                }
            } else {
                JeffMetaValue::Bytes(data.to_vec())
            }
        } else if let Ok(text) = pointer.get_as::<capnp::text::Reader>() {
            match text.to_str() {
                Ok(value) => JeffMetaValue::Text(value.to_string()),
                Err(error) => JeffMetaValue::Unsupported(format!(
                    "JEFF metadata text payload is not valid UTF-8: {error}"
                )),
            }
        } else {
            match pointer.target_size() {
                Ok(size) => JeffMetaValue::Unsupported(format!(
                    "unsupported JEFF metadata payload ({} words)",
                    size.word_count
                )),
                Err(error) => JeffMetaValue::Unsupported(format!(
                    "JEFF metadata payload could not be inspected: {error}"
                )),
            }
        };

        payload.push(JeffMetaPayload {
            name: name.clone(),
            value: value.clone(),
        });
        metadata.push(JeffMeta {
            name,
            value: match value {
                JeffMetaValue::Text(value) => value,
                JeffMetaValue::Bytes(bytes) => format!("{bytes:?}"),
                JeffMetaValue::Bool(value) => value.to_string(),
                JeffMetaValue::I64(value) => value.to_string(),
                JeffMetaValue::U64(value) => value.to_string(),
                JeffMetaValue::F32(value) => format!("{value:#010x}"),
                JeffMetaValue::F64(value) => format!("{value:#018x}"),
                JeffMetaValue::Null => "null".to_string(),
                JeffMetaValue::Unsupported(value) => value,
            },
        });
    }

    Ok((metadata, payload))
}

fn raw_value_metadata(
    strings: capnp::text_list::Reader<'_>,
    value: jeff::jeff_capnp::value::Reader<'_>,
) -> JeffResult<(Vec<JeffMeta>, Vec<JeffMetaPayload>)> {
    raw_metadata(strings, value.get_metadata()?)
        .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))
}

fn enrich_region_metadata(
    strings: capnp::text_list::Reader<'_>,
    raw_region: jeff::jeff_capnp::region::Reader<'_>,
    raw_values: Option<capnp::struct_list::Reader<'_, jeff::jeff_capnp::value::Owned>>,
    region: &mut JeffRegion,
) -> JeffResult<()> {
    let (metadata, payload) = raw_metadata(strings, raw_region.get_metadata()?)?;
    region.metadata = metadata;
    region.metadata_payload = payload;

    let raw_ops = raw_region.get_operations()?;
    for (index, raw_op) in raw_ops.iter().enumerate() {
        let Some(op) = region.ops.get_mut(index) else {
            break;
        };
        let (metadata, payload) = raw_metadata(strings, raw_op.get_metadata()?)?;
        op.metadata = metadata;
        op.metadata_payload = payload;

        if let Some(raw_values) = raw_values {
            let input_ids = raw_op.get_inputs()?;
            for (position, value_id) in input_ids.iter().enumerate() {
                if let Some(raw_value) = raw_values.try_get(value_id) {
                    let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                    if let Some(value) = op.inputs.get_mut(position) {
                        value.metadata = metadata;
                        value.metadata_payload = payload;
                    }
                }
            }
            let output_ids = raw_op.get_outputs()?;
            for (position, value_id) in output_ids.iter().enumerate() {
                if let Some(raw_value) = raw_values.try_get(value_id) {
                    let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                    if let Some(value) = op.outputs.get_mut(position) {
                        value.metadata = metadata;
                        value.metadata_payload = payload;
                    }
                }
            }
        }

        enrich_nested_region_metadata(strings, raw_op, raw_values, op)?;
    }

    Ok(())
}

fn enrich_nested_region_metadata(
    strings: capnp::text_list::Reader<'_>,
    raw_op: jeff::jeff_capnp::op::Reader<'_>,
    raw_values: Option<capnp::struct_list::Reader<'_, jeff::jeff_capnp::value::Owned>>,
    op: &mut JeffOp,
) -> JeffResult<()> {
    let instruction = raw_op.get_instruction();
    let scf = match instruction.which() {
        Ok(jeff::jeff_capnp::op::instruction::Which::Scf(scf)) => scf,
        Ok(_) | Err(_) => return Ok(()),
    };
    match scf?.which() {
        Ok(jeff::jeff_capnp::scf_op::Which::Switch(switch)) => {
            if let JeffOpPayload::Switch {
                branches,
                default_branch,
            } = &mut op.payload
            {
                let raw_branches = switch.get_branches()?;
                for (index, raw_branch) in raw_branches.iter().enumerate() {
                    if let Some(branch) = branches.get_mut(index) {
                        enrich_region_metadata(strings, raw_branch, raw_values, branch)?;
                    }
                }
                if let Ok(raw_default) = switch.get_default()
                    && let Some(default) = default_branch.as_mut()
                {
                    enrich_region_metadata(strings, raw_default, raw_values, default)?;
                }
            }
        }
        Ok(jeff::jeff_capnp::scf_op::Which::For(raw_region)) => {
            let raw_region = raw_region
                .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
            if let JeffOpPayload::For { region } = &mut op.payload {
                enrich_region_metadata(strings, raw_region, raw_values, region)?;
            }
        }
        Ok(jeff::jeff_capnp::scf_op::Which::While(while_op)) => {
            if let JeffOpPayload::While { before, after } = &mut op.payload {
                enrich_region_metadata(strings, while_op.get_before()?, raw_values, before)?;
                enrich_region_metadata(strings, while_op.get_after()?, raw_values, after)?;
            }
        }
        Err(error) => {
            return Err(JeffPlironError::DeserializationFailed(error.to_string()));
        }
    }

    Ok(())
}

fn enrich_module_metadata(
    raw: jeff::jeff_capnp::module::Reader<'_>,
    converted: &mut JeffModule,
) -> JeffResult<()> {
    let strings = raw.get_strings()?;
    let (metadata, payload) = raw_metadata(strings, raw.get_metadata()?)?;
    converted.metadata = metadata;
    converted.metadata_payload = payload;

    let raw_functions = raw.get_functions()?;
    for (function_index, raw_function) in raw_functions.iter().enumerate() {
        let Some(function) = converted.functions.get_mut(function_index) else {
            break;
        };
        let (metadata, payload) = raw_metadata(strings, raw_function.get_metadata()?)?;
        function.metadata = metadata;
        function.metadata_payload = payload;

        match raw_function.which() {
            Ok(jeff::jeff_capnp::function::Definition(definition)) => {
                let raw_values = definition.get_values()?;
                for (value_index, raw_value) in raw_values.iter().enumerate() {
                    let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                    if let Some(value) = function.values.entries.get_mut(value_index) {
                        value.metadata = metadata;
                        value.metadata_payload = payload;
                    }
                }
                let raw_body = definition.get_body()?;
                let raw_sources = raw_body.get_sources()?;
                for (position, value_id) in raw_sources.iter().enumerate() {
                    if let Some(raw_value) = raw_values.try_get(value_id) {
                        let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                        if let Some(argument) = function.arguments.get_mut(position) {
                            argument.metadata = metadata;
                            argument.metadata_payload = payload;
                        }
                    }
                }
                let raw_targets = raw_body.get_targets()?;
                for (position, value_id) in raw_targets.iter().enumerate() {
                    if let Some(raw_value) = raw_values.try_get(value_id) {
                        let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                        if let Some(result) = function.results.get_mut(position) {
                            result.metadata = metadata;
                            result.metadata_payload = payload;
                        }
                    }
                }
                if let Some(region) = function.regions.first_mut() {
                    enrich_region_metadata(strings, raw_body, Some(raw_values), region)?;
                }
            }
            Ok(jeff::jeff_capnp::function::Declaration(declaration)) => {
                let raw_inputs = declaration.get_inputs()?;
                for (index, raw_value) in raw_inputs.iter().enumerate() {
                    let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                    if let Some(value) = function.arguments.get_mut(index) {
                        value.metadata = metadata;
                        value.metadata_payload = payload;
                    }
                }
                let raw_outputs = declaration.get_outputs()?;
                for (index, raw_value) in raw_outputs.iter().enumerate() {
                    let (metadata, payload) = raw_value_metadata(strings, raw_value)?;
                    if let Some(value) = function.results.get_mut(index) {
                        value.metadata = metadata;
                        value.metadata_payload = payload;
                    }
                }
            }
            Err(error) => {
                return Err(JeffPlironError::DeserializationFailed(error.to_string()));
            }
        }
    }

    Ok(())
}

pub fn deserialize_value(value: &JeffValue) -> JeffResult<JeffValue> {
    Ok(value.clone())
}

pub fn deserialize_op(op: &JeffOp) -> JeffResult<JeffOp> {
    let rebuilt = op.clone();
    if rebuilt.input_ids.len() != rebuilt.inputs.len() && !rebuilt.input_ids.is_empty() {
        return Err(JeffPlironError::InvalidValueMapping(format!(
            "operation {} input ID count {} does not match input snapshot count {}",
            rebuilt
                .name
                .clone()
                .unwrap_or_else(|| "anonymous".to_string()),
            rebuilt.input_ids.len(),
            rebuilt.inputs.len()
        )));
    }
    if rebuilt.output_ids.len() != rebuilt.outputs.len() && !rebuilt.output_ids.is_empty() {
        return Err(JeffPlironError::InvalidValueMapping(format!(
            "operation {} output ID count {} does not match output snapshot count {}",
            rebuilt
                .name
                .clone()
                .unwrap_or_else(|| "anonymous".to_string()),
            rebuilt.output_ids.len(),
            rebuilt.outputs.len()
        )));
    }
    Ok(rebuilt)
}

pub fn deserialize_type(ty: &JeffType) -> JeffResult<JeffType> {
    Ok(ty.clone())
}

pub fn deserialize_function(function: &JeffFunction) -> JeffResult<JeffFunction> {
    let mut rebuilt = function.clone();
    if let Some(kind) = rebuilt.kind
        && kind == JeffFunctionKind::Definition
        && rebuilt.regions.len() != 1
    {
        return Err(JeffPlironError::InvalidFunctionShape(format!(
            "definition {} has {} regions",
            rebuilt
                .name
                .clone()
                .unwrap_or_else(|| "anonymous".to_string()),
            rebuilt.regions.len()
        )));
    }
    for (idx, region) in rebuilt.regions.iter_mut().enumerate() {
        if region.name.is_none() {
            region.name = Some(format!("region{idx}"));
        }
        for (op_idx, op) in region.ops.iter_mut().enumerate() {
            if op.name.is_none() {
                op.name = Some(format!("op{op_idx}"));
            }
            let rebuilt_op = deserialize_op(op)?;
            *op = rebuilt_op;
        }
    }
    Ok(rebuilt)
}

pub fn deserialize_region(region: &JeffRegion) -> JeffResult<JeffRegion> {
    let mut rebuilt = region.clone();
    for (idx, op) in rebuilt.ops.iter_mut().enumerate() {
        if op.name.is_none() {
            op.name = Some(format!("op{idx}"));
        }
        let rebuilt_op = deserialize_op(op)?;
        *op = rebuilt_op;
    }
    Ok(rebuilt)
}
