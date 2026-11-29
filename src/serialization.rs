use std::{collections::HashMap, fs, path::Path};

use crate::{
    attributes::{JeffMeta, JeffMetaPayload, JeffMetaValue, StringTable},
    error::{JeffPlironError, JeffResult},
    ops::{
        JeffFloatArrayConstant, JeffFloatConstant, JeffFunction, JeffFunctionKind,
        JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule, JeffOp, JeffOpKind,
        JeffOpPayload, JeffRegion, JeffValue,
    },
    types::JeffType,
};

#[derive(Clone, Debug, Default)]
struct SerializationContext {
    pub string_table: StringTable,
    pub value_to_id: HashMap<String, usize>,
    pub value_order: Vec<String>,
    pub op_to_id: HashMap<String, usize>,
    pub region_to_id: HashMap<String, usize>,
    pub function_to_id: HashMap<String, usize>,
    pub module_metadata: Vec<crate::attributes::JeffMeta>,

    pub value_map: HashMap<String, usize>,
    pub function_map: HashMap<String, usize>,
    pub op_map: HashMap<String, usize>,
    pub region_map: HashMap<String, usize>,
}

impl SerializationContext {
    fn sync_aliases(&mut self) {
        self.value_map = self.value_to_id.clone();
        self.function_map = self.function_to_id.clone();
        self.op_map = self.op_to_id.clone();
        self.region_map = self.region_to_id.clone();
    }
}

fn canonicalize_value_name(value: &JeffValue, fallback: usize) -> String {
    value.name.clone().unwrap_or_else(|| format!("v{fallback}"))
}

fn canonicalize_op_name(op: &JeffOp, fallback: usize) -> String {
    op.name.clone().unwrap_or_else(|| format!("op{fallback}"))
}

fn canonicalize_region_name(region: &JeffRegion, fallback: usize) -> String {
    region
        .name
        .clone()
        .unwrap_or_else(|| format!("region{fallback}"))
}

fn canonicalize_function_name(function: &JeffFunction, fallback: usize) -> String {
    function
        .name
        .clone()
        .unwrap_or_else(|| format!("func{fallback}"))
}

#[deprecated(note = "use serialize_to_bytes for JEFF binary output")]
pub fn serialize_module(module: &JeffModule) -> JeffResult<JeffModule> {
    let mut ctx = SerializationContext::default();
    let mut lowered = module.clone();

    lowered.strings = serialize_string_table(&module.strings)?;
    ctx.string_table = lowered.strings.clone();
    lowered.metadata = serialize_metadata(&module.metadata)?;
    ctx.module_metadata = lowered.metadata.clone();

    if lowered.name.is_none() {
        lowered.name = Some("module".to_string());
    }

    for (function_idx, function) in lowered.functions.iter_mut().enumerate() {
        let function_key = canonicalize_function_name(function, function_idx);
        if function.name.is_none() {
            function.name = Some(function_key.clone());
        }
        ctx.function_to_id
            .insert(function_key.clone(), function_idx);
        ctx.function_map.insert(function_key.clone(), function_idx);

        for (region_idx, region) in function.regions.iter_mut().enumerate() {
            let region_key = canonicalize_region_name(region, region_idx);
            if region.name.is_none() {
                region.name = Some(region_key.clone());
            }
            ctx.region_to_id.insert(region_key.clone(), region_idx);
            ctx.region_map.insert(region_key.clone(), region_idx);

            for (op_idx, op) in region.ops.iter_mut().enumerate() {
                let op_key = canonicalize_op_name(op, op_idx);
                if op.name.is_none() {
                    op.name = Some(op_key.clone());
                }
                ctx.op_to_id.insert(op_key.clone(), op_idx);
                ctx.op_map.insert(op_key.clone(), op_idx);

                for value in &mut op.inputs {
                    let key = canonicalize_value_name(value, ctx.value_order.len());
                    if value.name.is_none() {
                        value.name = Some(key.clone());
                    }
                    serialize_value_index(value, &mut ctx)?;
                }

                for value in &mut op.outputs {
                    let key = canonicalize_value_name(value, ctx.value_order.len());
                    if value.name.is_none() {
                        value.name = Some(key.clone());
                    }
                    serialize_value_index(value, &mut ctx)?;
                }
                op.input_ids = op.inputs.iter().filter_map(|value| value.index).collect();
                op.output_ids = op.outputs.iter().filter_map(|value| value.index).collect();
            }
        }

        for (value_idx, value) in function.arguments.iter_mut().enumerate() {
            let key = canonicalize_value_name(value, value_idx + ctx.value_order.len());
            if value.name.is_none() {
                value.name = Some(key.clone());
            }
            serialize_value_index(value, &mut ctx)?;
        }

        for (value_idx, value) in function.results.iter_mut().enumerate() {
            let key = canonicalize_value_name(
                value,
                value_idx + function.arguments.len() + ctx.value_order.len(),
            );
            if value.name.is_none() {
                value.name = Some(key.clone());
            }
            serialize_value_index(value, &mut ctx)?;
        }
    }

    ctx.sync_aliases();
    lowered.strings = ctx.string_table.clone();
    lowered.metadata = ctx.module_metadata.clone();
    Ok(lowered)
}

/// Serialize a JEFF semantic module to a JEFF 0.3.x binary buffer.
#[deprecated(note = "use serialize_to_bytes for JEFF binary output")]
pub fn serialize_jeff_module(module: &JeffModule) -> JeffResult<Vec<u8>> {
    serialize_to_bytes(module)
}

/// Serialize a JEFF semantic module to a JEFF 0.3.x binary buffer.
pub fn serialize_to_bytes(module: &JeffModule) -> JeffResult<Vec<u8>> {
    module.validate()?;
    let mut strings = collect_strings(module);
    validate_final_string_table(&strings)?;

    let mut message = capnp::message::Builder::new_default();
    let mut root = message.init_root::<jeff::jeff_capnp::module::Builder>();

    let version = module.version.clone().unwrap_or(jeff::SCHEMA_VERSION);
    root.set_version(version.major as u32);
    root.set_version_minor(version.minor as u32);
    root.set_version_patch(version.patch as u32);
    root.set_entrypoint(u16::try_from(module.entrypoint.unwrap_or(0)).map_err(|_| {
        JeffPlironError::InvalidFunctionId {
            function_id: module.entrypoint.unwrap_or(0),
            function_count: module.functions.len(),
        }
    })?);

    if let Some(tool) = &module.tool {
        root.set_tool(tool.as_str());
    }
    if let Some(tool_version) = &module.tool_version {
        root.set_tool_version(tool_version.as_str());
    }

    {
        let mut raw_strings = root.reborrow().init_strings(strings.entries.len() as u32);
        for (index, value) in strings.entries.iter().enumerate() {
            raw_strings.set(index as u32, value.as_str());
        }
    }

    let entries = merged_metadata_entries(&module.metadata, &module.metadata_payload);
    build_metadata_list(
        root.reborrow().init_metadata(entries.len() as u32),
        &mut strings,
        &entries,
    )?;

    {
        let mut raw_functions = root
            .reborrow()
            .init_functions(module.functions.len() as u32);
        for (function_index, function) in module.functions.iter().enumerate() {
            build_function(
                raw_functions.reborrow().get(function_index as u32),
                function,
                function_index,
                &mut strings,
            )?;
        }
    }

    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message)
        .map_err(|error| JeffPlironError::SerializationFailed(error.to_string()))?;
    Ok(bytes)
}

/// Serialize a JEFF semantic module and write the JEFF binary to `path`.
pub fn serialize_to_file(module: &JeffModule, path: impl AsRef<Path>) -> JeffResult<()> {
    let path = path.as_ref();
    let bytes = serialize_to_bytes(module)?;
    fs::write(path, bytes).map_err(|error| crate::error::JeffPlironError::WriteFileFailed {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    Ok(())
}

fn collect_strings(module: &JeffModule) -> StringTable {
    let mut strings = serialize_string_table(&module.strings).unwrap_or_default();

    collect_metadata_strings(&mut strings, &module.metadata, &module.metadata_payload);

    for (function_index, function) in module.functions.iter().enumerate() {
        if let Some(name) = &function.name {
            strings.intern(name);
        } else {
            strings.intern(format!("func{function_index}"));
        }
        collect_metadata_strings(&mut strings, &function.metadata, &function.metadata_payload);
        for value in function
            .values
            .entries
            .iter()
            .chain(&function.arguments)
            .chain(&function.results)
        {
            collect_metadata_strings(&mut strings, &value.metadata, &value.metadata_payload);
        }
        for region in &function.regions {
            collect_region_strings(&mut strings, region);
        }
    }
    strings
}

fn validate_final_string_table(strings: &StringTable) -> JeffResult<()> {
    if strings.entries.len() > u16::MAX as usize {
        return Err(JeffPlironError::InvalidRepresentability(
            "JEFF final string table".to_string(),
            format!(
                "{} entries exceed JEFF's {} entry limit",
                strings.entries.len(),
                u16::MAX
            ),
        ));
    }
    for (index, value) in strings.entries.iter().enumerate() {
        if value.len() > u32::MAX as usize {
            return Err(JeffPlironError::InvalidRepresentability(
                "JEFF string entry".to_string(),
                format!(
                    "string table entry {index} has {} bytes and exceeds u32",
                    value.len()
                ),
            ));
        }
    }
    Ok(())
}

fn lookup_string_id(strings: &StringTable, value: &str) -> JeffResult<u16> {
    let index = strings
        .entries
        .iter()
        .position(|entry| entry == value)
        .ok_or_else(|| {
            JeffPlironError::SerializationFailed(format!(
                "collected string table does not contain {value:?}"
            ))
        })?;
    u16::try_from(index).map_err(|_| {
        JeffPlironError::InvalidRepresentability(
            "JEFF string table index".to_string(),
            format!("{index} cannot be represented by u16"),
        )
    })
}

fn collect_region_strings(strings: &mut StringTable, region: &JeffRegion) {
    collect_metadata_strings(strings, &region.metadata, &region.metadata_payload);
    for op in &region.ops {
        collect_metadata_strings(strings, &op.metadata, &op.metadata_payload);
        for value in op.inputs.iter().chain(&op.outputs) {
            collect_metadata_strings(strings, &value.metadata, &value.metadata_payload);
        }
        match &op.payload {
            JeffOpPayload::Gate(gate) => {
                if let Some(name) = &gate.gate_name {
                    strings.intern(name);
                }
                if let Some(name) = gate.custom.first() {
                    strings.intern(name);
                }
                collect_metadata_strings(strings, &gate.metadata, &[]);
            }
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                for branch in branches {
                    collect_region_strings(strings, branch);
                }
                if let Some(branch) = default_branch {
                    collect_region_strings(strings, branch);
                }
            }
            JeffOpPayload::For { region } => collect_region_strings(strings, region),
            JeffOpPayload::While { before, after } => {
                collect_region_strings(strings, before);
                collect_region_strings(strings, after);
            }
            _ => {}
        }
    }
}

fn collect_metadata_strings(
    strings: &mut StringTable,
    metadata: &[JeffMeta],
    payload: &[JeffMetaPayload],
) {
    for entry in metadata {
        strings.intern(entry.name.clone());
    }
    for entry in payload {
        strings.intern(entry.name.clone());
    }
}

fn build_metadata_list(
    mut list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    strings: &mut StringTable,
    entries: &[(String, Option<JeffMetaValue>)],
) -> JeffResult<()> {
    if entries.len() != list.len() as usize {
        return Err(JeffPlironError::SerializationFailed(format!(
            "metadata entry count {} does not match allocated list size {}",
            entries.len(),
            list.len()
        )));
    }

    for (index, (name, value)) in entries.iter().enumerate() {
        let mut entry = list.reborrow().get(index as u32);
        entry.set_name(lookup_string_id(strings, name)?);
        if let Some(value) = value {
            build_meta_value(entry.reborrow().init_value(), value)?;
        }
    }
    Ok(())
}

fn build_meta_value(
    pointer: capnp::any_pointer::Builder<'_>,
    value: &JeffMetaValue,
) -> JeffResult<()> {
    match value {
        JeffMetaValue::Text(text) => {
            let text_len = u32::try_from(text.len()).map_err(|_| {
                JeffPlironError::InvalidRepresentability(
                    "JEFF metadata text payload".to_string(),
                    format!("{} bytes exceed u32", text.len()),
                )
            })?;
            let mut builder = pointer.initn_as::<capnp::text::Builder>(text_len);
            builder.push_str(text);
        }
        JeffMetaValue::Bool(_)
        | JeffMetaValue::I64(_)
        | JeffMetaValue::U64(_)
        | JeffMetaValue::F32(_)
        | JeffMetaValue::F64(_)
        | JeffMetaValue::Bytes(_) => {
            if let Some(encoded) = crate::attributes::encode_tagged_metadata(value) {
                let encoded_len = u32::try_from(encoded.len()).map_err(|_| {
                    JeffPlironError::InvalidRepresentability(
                        "JEFF metadata binary payload".to_string(),
                        format!("{} bytes exceed u32", encoded.len()),
                    )
                })?;
                let builder = pointer.initn_as::<capnp::data::Builder>(encoded_len);
                builder.copy_from_slice(&encoded);
            } else {
                return Err(JeffPlironError::InvalidMetadataPayload {
                    name: "JEFF metadata".to_string(),
                    reason: "scalar metadata could not be tagged".to_string(),
                });
            }
        }
        JeffMetaValue::Null => {}
        JeffMetaValue::Unsupported(reason) => {
            return Err(JeffPlironError::InvalidMetadataPayload {
                name: "JEFF metadata".to_string(),
                reason: reason.clone(),
            });
        }
    }
    Ok(())
}

fn merged_metadata_entries(
    metadata: &[JeffMeta],
    payload: &[JeffMetaPayload],
) -> Vec<(String, Option<JeffMetaValue>)> {
    let mut entries = Vec::<(String, Option<JeffMetaValue>)>::new();
    for entry in payload {
        entries.push((entry.name.clone(), Some(entry.value.clone())));
    }
    let payload_names: Vec<&str> = payload.iter().map(|entry| entry.name.as_str()).collect();
    for entry in metadata {
        if !payload_names.contains(&entry.name.as_str()) {
            entries.push((
                entry.name.clone(),
                Some(JeffMetaValue::Text(entry.value.clone())),
            ));
        }
    }
    entries
}

fn build_function(
    mut raw_function: jeff::jeff_capnp::function::Builder<'_>,
    function: &JeffFunction,
    function_index: usize,
    strings: &mut StringTable,
) -> JeffResult<()> {
    let name = function
        .name
        .clone()
        .unwrap_or_else(|| format!("func{function_index}"));
    raw_function.set_name(lookup_string_id(strings, &name)?);
    let entries = merged_metadata_entries(&function.metadata, &function.metadata_payload);
    build_metadata_list(
        raw_function.reborrow().init_metadata(entries.len() as u32),
        strings,
        &entries,
    )?;

    let kind = function.kind.unwrap_or({
        if function.regions.is_empty() {
            JeffFunctionKind::Declaration
        } else {
            JeffFunctionKind::Definition
        }
    });

    match kind {
        JeffFunctionKind::Declaration => {
            let mut declaration = raw_function.init_declaration();
            let mut inputs = declaration
                .reborrow()
                .init_inputs(function.arguments.len() as u32);
            for (index, value) in function.arguments.iter().enumerate() {
                build_value(inputs.reborrow().get(index as u32), value, strings)?;
            }
            let mut outputs = declaration
                .reborrow()
                .init_outputs(function.results.len() as u32);
            for (index, value) in function.results.iter().enumerate() {
                build_value(outputs.reborrow().get(index as u32), value, strings)?;
            }
        }
        JeffFunctionKind::Definition => {
            if function.regions.len() != 1 {
                return Err(JeffPlironError::InvalidFunctionShape(format!(
                    "definition {} has {} regions",
                    function
                        .name
                        .clone()
                        .unwrap_or_else(|| "anonymous".to_string()),
                    function.regions.len()
                )));
            }
            let prepared = prepare_function_values(function)?;
            let mut definition = raw_function.init_definition();
            {
                let mut raw_values = definition.reborrow().init_values(prepared.len() as u32);
                for (index, value) in prepared.iter().enumerate() {
                    build_value(raw_values.reborrow().get(index as u32), value, strings)?;
                }
            }

            let mut body = definition.reborrow().init_body();
            let region = function.regions.first().cloned().unwrap_or_default();
            let mut sources = region.sources.clone();
            if sources.is_empty() {
                sources = resolve_prepared_value_ids(&prepared, &function.arguments, 0);
            }
            let mut targets = region.targets.clone();
            if targets.is_empty() {
                targets = resolve_prepared_value_ids(
                    &prepared,
                    &function.results,
                    function.arguments.len(),
                );
            }
            build_region(
                body.reborrow(),
                &region,
                &sources,
                &targets,
                &prepared,
                strings,
            )?;
        }
    }

    Ok(())
}

fn resolve_prepared_value_ids(
    prepared: &[JeffValue],
    snapshots: &[JeffValue],
    preferred_start: usize,
) -> Vec<usize> {
    let mut ids = Vec::with_capacity(snapshots.len());
    for (snapshot_offset, snapshot) in snapshots.iter().enumerate() {
        if let Some(name) = &snapshot.name
            && let Some((index, _)) = prepared
                .iter()
                .enumerate()
                .find(|(_, value)| value.name.as_ref() == Some(name))
        {
            ids.push(index);
            continue;
        }
        let sequential = preferred_start + snapshot_offset;
        if let Some(value) = prepared.get(sequential)
            && value.ty == snapshot.ty
        {
            ids.push(sequential);
        }
    }
    ids
}

fn prepare_function_values(function: &JeffFunction) -> JeffResult<Vec<JeffValue>> {
    if !function.values.entries.is_empty() {
        return Ok(function.values.entries.clone());
    }
    let mut values: Vec<JeffValue> = Vec::new();
    let mut placed_names = HashMap::<String, usize>::new();

    let mut place = |value: &JeffValue| -> JeffResult<usize> {
        if let Some(name) = &value.name {
            if let Some(&index) = placed_names.get(name) {
                let placed = &mut values[index];
                if placed.ty != value.ty
                    || placed.metadata != value.metadata
                    || placed.metadata_payload != value.metadata_payload
                {
                    return Err(JeffPlironError::ValueSnapshotMismatch {
                        function: function
                            .name
                            .clone()
                            .unwrap_or_else(|| "anonymous".to_string()),
                        value_id: index,
                        reason: format!("tableless snapshot name {name} is ambiguous"),
                    });
                }
                return Ok(index);
            }
            let index = values.len();
            let mut placed = value.clone();
            placed.index = Some(index);
            values.push(placed);
            placed_names.insert(name.clone(), index);
            return Ok(index);
        }
        let index = values.len();
        let mut placed = value.clone();
        placed.index = Some(index);
        values.push(placed);
        Ok(index)
    };

    for value in &function.arguments {
        place(value)?;
    }
    for value in &function.results {
        place(value)?;
    }
    for region in &function.regions {
        place_region_values(region, &mut place)?;
    }

    Ok(values)
}

fn place_region_values(
    region: &JeffRegion,
    place: &mut impl FnMut(&JeffValue) -> JeffResult<usize>,
) -> JeffResult<()> {
    for op in &region.ops {
        for value in op.inputs.iter().chain(&op.outputs) {
            place(value)?;
        }
        match &op.payload {
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                for branch in branches {
                    place_region_values(branch, place)?;
                }
                if let Some(branch) = default_branch {
                    place_region_values(branch, place)?;
                }
            }
            JeffOpPayload::For { region } => place_region_values(region, place)?,
            JeffOpPayload::While { before, after } => {
                place_region_values(before, place)?;
                place_region_values(after, place)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn build_value(
    mut raw_value: jeff::jeff_capnp::value::Builder<'_>,
    value: &JeffValue,
    strings: &mut StringTable,
) -> JeffResult<()> {
    build_type(raw_value.reborrow().init_type(), &value.ty)?;
    let entries = merged_metadata_entries(&value.metadata, &value.metadata_payload);
    build_metadata_list(
        raw_value.reborrow().init_metadata(entries.len() as u32),
        strings,
        &entries,
    )
}

fn build_type(mut raw_type: jeff::jeff_capnp::type_::Builder<'_>, ty: &JeffType) -> JeffResult<()> {
    match ty {
        JeffType::Qubit => raw_type.set_qubit(()),
        JeffType::Qureg { length } => {
            let mut qureg = raw_type.init_qureg();
            match length {
                Some(length) => qureg.set_static(*length),
                None => qureg.set_dynamic(()),
            }
        }
        JeffType::Int { bits } => raw_type.set_int(*bits),
        JeffType::IntArray { bits, length } => {
            let mut array = raw_type.init_int_array();
            array.set_bitwidth(*bits);
            let mut array_length = array.init_length();
            match length {
                Some(length) => array_length.set_static(*length),
                None => array_length.set_dynamic(()),
            }
        }
        JeffType::Float { precision } => {
            raw_type.set_float(match precision {
                crate::types::FloatPrecision::Float32 => jeff::jeff_capnp::FloatPrecision::Float32,
                crate::types::FloatPrecision::Float64 => jeff::jeff_capnp::FloatPrecision::Float64,
            });
        }
        JeffType::FloatArray { precision, length } => {
            let mut array = raw_type.init_float_array();
            array.set_precision(match precision {
                crate::types::FloatPrecision::Float32 => jeff::jeff_capnp::FloatPrecision::Float32,
                crate::types::FloatPrecision::Float64 => jeff::jeff_capnp::FloatPrecision::Float64,
            });
            let mut array_length = array.init_length();
            match length {
                Some(length) => array_length.set_static(*length),
                None => array_length.set_dynamic(()),
            }
        }
    }
    Ok(())
}

fn build_region(
    mut raw_region: jeff::jeff_capnp::region::Builder<'_>,
    region: &JeffRegion,
    sources: &[usize],
    targets: &[usize],
    values: &[JeffValue],
    strings: &mut StringTable,
) -> JeffResult<()> {
    {
        let mut raw_sources = raw_region.reborrow().init_sources(sources.len() as u32);
        for (index, value_id) in sources.iter().enumerate() {
            raw_sources.set(index as u32, *value_id as u32);
        }
    }
    {
        let mut raw_targets = raw_region.reborrow().init_targets(targets.len() as u32);
        for (index, value_id) in targets.iter().enumerate() {
            raw_targets.set(index as u32, *value_id as u32);
        }
    }
    let entries = merged_metadata_entries(&region.metadata, &region.metadata_payload);
    build_metadata_list(
        raw_region.reborrow().init_metadata(entries.len() as u32),
        strings,
        &entries,
    )?;
    {
        let mut raw_ops = raw_region
            .reborrow()
            .init_operations(region.ops.len() as u32);
        for (index, op) in region.ops.iter().enumerate() {
            build_op(raw_ops.reborrow().get(index as u32), op, values, strings)?;
        }
    }
    Ok(())
}

fn op_value_id(op: &JeffOp, kind: bool, position: usize, values: &[JeffValue]) -> usize {
    let ids = if kind { &op.output_ids } else { &op.input_ids };
    if let Some(&id) = ids.get(position) {
        return id;
    }
    let snapshots = if kind { &op.outputs } else { &op.inputs };
    if let Some(value) = snapshots.get(position)
        && let Some(index) = value.index
    {
        return index;
    }
    if let Some(value) = snapshots.get(position)
        && let Some(name) = &value.name
        && let Some(index) = values
            .iter()
            .position(|candidate| candidate.name.as_ref() == Some(name))
    {
        return index;
    }
    position
}

fn build_op(
    mut raw_op: jeff::jeff_capnp::op::Builder<'_>,
    op: &JeffOp,
    values: &[JeffValue],
    strings: &mut StringTable,
) -> JeffResult<()> {
    let mut input_ids = Vec::new();
    for position in 0..op.inputs.len() {
        let id = op_value_id(op, false, position, values);
        if id >= values.len()
            && let Some(name) = op
                .inputs
                .get(position)
                .and_then(|value| value.name.as_ref())
            && let Some(index) = values
                .iter()
                .position(|candidate| candidate.name.as_ref() == Some(name))
        {
            input_ids.push(index);
            continue;
        }
        input_ids.push(id);
    }
    let mut output_ids = Vec::new();
    for position in 0..op.outputs.len() {
        let id = op_value_id(op, true, position, values);
        if id >= values.len()
            && let Some(name) = op
                .outputs
                .get(position)
                .and_then(|value| value.name.as_ref())
            && let Some(index) = values
                .iter()
                .position(|candidate| candidate.name.as_ref() == Some(name))
        {
            output_ids.push(index);
            continue;
        }
        output_ids.push(id);
    }

    {
        let mut inputs = raw_op.reborrow().init_inputs(input_ids.len() as u32);
        for (index, value_id) in input_ids.iter().enumerate() {
            if *value_id >= values.len() {
                return Err(JeffPlironError::InvalidValueId {
                    function: "JEFF operation".to_string(),
                    value_id: *value_id,
                    value_count: values.len(),
                });
            }
            inputs.set(index as u32, *value_id as u32);
        }
    }
    {
        let mut outputs = raw_op.reborrow().init_outputs(output_ids.len() as u32);
        for (index, value_id) in output_ids.iter().enumerate() {
            if *value_id >= values.len() {
                return Err(JeffPlironError::InvalidValueId {
                    function: "JEFF operation".to_string(),
                    value_id: *value_id,
                    value_count: values.len(),
                });
            }
            outputs.set(index as u32, *value_id as u32);
        }
    }

    let gate_meta = match &op.payload {
        JeffOpPayload::Gate(gate) => gate.metadata.clone(),
        _ => Vec::new(),
    };
    let mut combined_metadata = gate_meta;
    combined_metadata.extend(op.metadata.clone());
    let entries = merged_metadata_entries(&combined_metadata, &op.metadata_payload);
    build_metadata_list(
        raw_op.reborrow().init_metadata(entries.len() as u32),
        strings,
        &entries,
    )?;

    build_instruction(raw_op.init_instruction(), op, values, strings)
}

fn build_gate(
    mut gate: jeff::jeff_capnp::qubit_gate::Builder<'_>,
    kind: &JeffOpKind,
    payload: &JeffOpPayload,
    strings: &mut StringTable,
) -> JeffResult<()> {
    if let JeffOpPayload::Gate(gate_metadata) = payload {
        gate.set_control_qubits(gate_metadata.control_count as u8);
        gate.set_adjoint(gate_metadata.adjoint);
        gate.set_power(gate_metadata.power.unwrap_or(1) as u8);

        match kind {
            JeffOpKind::Custom => {
                let name = gate_metadata
                    .gate_name
                    .clone()
                    .or_else(|| gate_metadata.custom.first().cloned())
                    .ok_or_else(|| {
                        JeffPlironError::UnsupportedOp("custom JEFF gate has no name".to_string())
                    })?;
                let num_qubits = gate_metadata
                    .custom
                    .get(1)
                    .map(|v| v.parse::<u8>())
                    .transpose()
                    .map_err(|_| JeffPlironError::InvalidOpPayload {
                        kind: kind.semantic_name().to_string(),
                        reason: "custom gate qubit count is not u8".to_string(),
                    })?
                    .unwrap_or(0);
                let num_params = gate_metadata
                    .custom
                    .get(2)
                    .map(|v| v.parse::<u8>())
                    .transpose()
                    .map_err(|_| JeffPlironError::InvalidOpPayload {
                        kind: kind.semantic_name().to_string(),
                        reason: "custom gate parameter count is not u8".to_string(),
                    })?
                    .unwrap_or(0);
                let mut custom = gate.init_custom();
                custom.set_name(lookup_string_id(strings, &name)?);
                custom.set_num_qubits(num_qubits);
                custom.set_num_params(num_params);
            }
            JeffOpKind::Ppr => {
                let pauli_string = gate_metadata
                    .pauli_string
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches("PauliString(")
                    .trim_end_matches(')')
                    .trim();
                let mut paulis = gate.init_ppr().init_pauli_string(pauli_string.len() as u32);
                for (index, pauli) in pauli_string.chars().enumerate() {
                    let pauli = match pauli {
                        'I' => jeff::jeff_capnp::Pauli::I,
                        'X' => jeff::jeff_capnp::Pauli::X,
                        'Y' => jeff::jeff_capnp::Pauli::Y,
                        'Z' => jeff::jeff_capnp::Pauli::Z,
                        _ => {
                            return Err(JeffPlironError::UnsupportedOp(format!(
                                "invalid Pauli string: {pauli_string}"
                            )));
                        }
                    };
                    paulis.set(index as u32, pauli);
                }
            }
            well_known => set_well_known_gate(&mut gate, well_known)?,
        }
    } else {
        gate.set_control_qubits(0);
        gate.set_adjoint(false);
        gate.set_power(1);
        set_well_known_gate(&mut gate, kind)?;
    }
    Ok(())
}

fn set_well_known_gate(
    gate: &mut jeff::jeff_capnp::qubit_gate::Builder<'_>,
    kind: &JeffOpKind,
) -> JeffResult<()> {
    let well_known = match kind {
        JeffOpKind::GPhase => jeff::jeff_capnp::WellKnownGate::Gphase,
        JeffOpKind::I => jeff::jeff_capnp::WellKnownGate::I,
        JeffOpKind::X => jeff::jeff_capnp::WellKnownGate::X,
        JeffOpKind::Y => jeff::jeff_capnp::WellKnownGate::Y,
        JeffOpKind::Z => jeff::jeff_capnp::WellKnownGate::Z,
        JeffOpKind::S => jeff::jeff_capnp::WellKnownGate::S,
        JeffOpKind::T => jeff::jeff_capnp::WellKnownGate::T,
        JeffOpKind::R1 => jeff::jeff_capnp::WellKnownGate::R1,
        JeffOpKind::Rx => jeff::jeff_capnp::WellKnownGate::Rx,
        JeffOpKind::Ry => jeff::jeff_capnp::WellKnownGate::Ry,
        JeffOpKind::Rz => jeff::jeff_capnp::WellKnownGate::Rz,
        JeffOpKind::H => jeff::jeff_capnp::WellKnownGate::H,
        JeffOpKind::U => jeff::jeff_capnp::WellKnownGate::U,
        JeffOpKind::Swap => jeff::jeff_capnp::WellKnownGate::Swap,
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF gate kind: {:?}",
                kind
            )));
        }
    };
    gate.set_well_known(well_known);
    Ok(())
}

fn build_instruction(
    instruction: jeff::jeff_capnp::op::instruction::Builder<'_>,
    op: &JeffOp,
    values: &[JeffValue],
    strings: &mut StringTable,
) -> JeffResult<()> {
    match op.kind {
        JeffOpKind::QubitAlloc
        | JeffOpKind::QubitFree
        | JeffOpKind::QubitFreeZero
        | JeffOpKind::QubitMeasure
        | JeffOpKind::QubitMeasureNd
        | JeffOpKind::QubitReset
        | JeffOpKind::GPhase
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
        | JeffOpKind::Ppr
        | JeffOpKind::Custom => {
            let mut qubit = instruction.init_qubit();
            match op.kind {
                JeffOpKind::QubitAlloc => qubit.set_alloc(()),
                JeffOpKind::QubitFree => qubit.set_free(()),
                JeffOpKind::QubitFreeZero => qubit.set_free_zero(()),
                JeffOpKind::QubitMeasure => qubit.set_measure(()),
                JeffOpKind::QubitMeasureNd => qubit.set_measure_nd(()),
                JeffOpKind::QubitReset => qubit.set_reset(()),
                _ => build_gate(qubit.init_gate(), &op.kind, &op.payload, strings)?,
            }
        }
        JeffOpKind::QuregAlloc
        | JeffOpKind::QuregFree
        | JeffOpKind::QuregFreeZero
        | JeffOpKind::QuregExtractIndex
        | JeffOpKind::QuregInsertIndex
        | JeffOpKind::QuregExtractSlice
        | JeffOpKind::QuregInsertSlice
        | JeffOpKind::QuregLength
        | JeffOpKind::QuregSplit
        | JeffOpKind::QuregJoin
        | JeffOpKind::QuregCreate => {
            let mut qureg = instruction.init_qureg();
            match op.kind {
                JeffOpKind::QuregAlloc => qureg.set_alloc(()),
                JeffOpKind::QuregFree => qureg.set_free(()),
                JeffOpKind::QuregFreeZero => qureg.set_free_zero(()),
                JeffOpKind::QuregExtractIndex => qureg.set_extract_index(()),
                JeffOpKind::QuregInsertIndex => qureg.set_insert_index(()),
                JeffOpKind::QuregExtractSlice => qureg.set_extract_slice(()),
                JeffOpKind::QuregInsertSlice => qureg.set_insert_slice(()),
                JeffOpKind::QuregLength => qureg.set_length(()),
                JeffOpKind::QuregSplit => qureg.set_split(()),
                JeffOpKind::QuregJoin => qureg.set_join(()),
                JeffOpKind::QuregCreate => qureg.set_create(()),
                _ => unreachable!(),
            }
        }
        kind @ (JeffOpKind::IntConst
        | JeffOpKind::IntAdd
        | JeffOpKind::IntSub
        | JeffOpKind::IntMul
        | JeffOpKind::IntDiv
        | JeffOpKind::IntCmp
        | JeffOpKind::IntBitAnd
        | JeffOpKind::IntBitOr
        | JeffOpKind::IntBitXor
        | JeffOpKind::IntSelect
        | JeffOpKind::IntDivS
        | JeffOpKind::IntDivU
        | JeffOpKind::IntPow
        | JeffOpKind::IntNot
        | JeffOpKind::IntMinS
        | JeffOpKind::IntMinU
        | JeffOpKind::IntMaxS
        | JeffOpKind::IntMaxU
        | JeffOpKind::IntEq
        | JeffOpKind::IntLtS
        | JeffOpKind::IntLteS
        | JeffOpKind::IntLtU
        | JeffOpKind::IntLteU
        | JeffOpKind::IntAbs
        | JeffOpKind::IntRemS
        | JeffOpKind::IntRemU
        | JeffOpKind::IntShl
        | JeffOpKind::IntShr
        | JeffOpKind::IntExtS
        | JeffOpKind::IntExtU
        | JeffOpKind::IntTrunc
        | JeffOpKind::IntToFloatS
        | JeffOpKind::IntToFloatU) => {
            build_int_instruction(instruction.init_int(), kind, &op.payload)?;
        }
        kind @ (JeffOpKind::IntArrayConst
        | JeffOpKind::IntArrayZero
        | JeffOpKind::IntArrayGetIndex
        | JeffOpKind::IntArraySetIndex
        | JeffOpKind::IntArrayLength
        | JeffOpKind::IntArrayCreate) => {
            build_int_array_instruction(instruction.init_int_array(), kind, &op.payload)?;
        }
        kind @ (JeffOpKind::FloatConst
        | JeffOpKind::FloatAdd
        | JeffOpKind::FloatMul
        | JeffOpKind::FloatCmp
        | JeffOpKind::FloatSub
        | JeffOpKind::FloatDiv
        | JeffOpKind::FloatPow
        | JeffOpKind::FloatEq
        | JeffOpKind::FloatLt
        | JeffOpKind::FloatLte
        | JeffOpKind::FloatSqrt
        | JeffOpKind::FloatAbs
        | JeffOpKind::FloatCeil
        | JeffOpKind::FloatFloor
        | JeffOpKind::FloatIsNan
        | JeffOpKind::FloatIsInf
        | JeffOpKind::FloatExp
        | JeffOpKind::FloatLog
        | JeffOpKind::FloatSin
        | JeffOpKind::FloatCos
        | JeffOpKind::FloatTan
        | JeffOpKind::FloatAsin
        | JeffOpKind::FloatAcos
        | JeffOpKind::FloatAtan
        | JeffOpKind::FloatAtan2
        | JeffOpKind::FloatSinh
        | JeffOpKind::FloatCosh
        | JeffOpKind::FloatTanh
        | JeffOpKind::FloatAsinh
        | JeffOpKind::FloatAcosh
        | JeffOpKind::FloatAtanh
        | JeffOpKind::FloatMax
        | JeffOpKind::FloatMin
        | JeffOpKind::FloatSelect
        | JeffOpKind::FloatExt
        | JeffOpKind::FloatTrunc
        | JeffOpKind::FloatToSInt
        | JeffOpKind::FloatToUInt) => {
            build_float_instruction(instruction.init_float(), kind, &op.payload)?;
        }
        kind @ (JeffOpKind::FloatArrayConst
        | JeffOpKind::FloatArrayZero
        | JeffOpKind::FloatArrayGetIndex
        | JeffOpKind::FloatArraySetIndex
        | JeffOpKind::FloatArrayLength
        | JeffOpKind::FloatArrayCreate) => {
            build_float_array_instruction(instruction.init_float_array(), kind, &op.payload)?;
        }
        kind @ (JeffOpKind::ScfSwitch | JeffOpKind::ScfFor | JeffOpKind::ScfWhile) => {
            build_scf_instruction(instruction.init_scf(), kind, &op.payload, values, strings)?;
        }
        JeffOpKind::FuncCall => {
            if let JeffOpPayload::FunctionCall { function_id } = &op.payload {
                let function_id = u16::try_from(*function_id).map_err(|_| {
                    JeffPlironError::InvalidRepresentability(
                        "JEFF function call target".to_string(),
                        format!("{function_id} cannot be represented by u16"),
                    )
                })?;
                instruction.init_func().set_func_call(function_id);
            } else {
                return Err(JeffPlironError::UnsupportedOp(
                    "function call JEFF operation has no target".to_string(),
                ));
            }
        }
    }
    Ok(())
}

fn build_int_instruction(
    mut int: jeff::jeff_capnp::int_op::Builder<'_>,
    kind: JeffOpKind,
    payload: &JeffOpPayload,
) -> JeffResult<()> {
    match kind {
        JeffOpKind::IntConst => match payload {
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const1(value)) => {
                int.set_const1(*value)
            }
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(value)) => {
                int.set_const8(*value)
            }
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const16(value)) => {
                int.set_const16(*value)
            }
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(value)) => {
                int.set_const32(*value)
            }
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const64(value)) => {
                int.set_const64(*value)
            }
            _ => {
                return Err(JeffPlironError::SerializationFailed(
                    "integer constant operation has no integer payload".to_string(),
                ));
            }
        },
        JeffOpKind::IntAdd => int.set_add(()),
        JeffOpKind::IntSub => int.set_sub(()),
        JeffOpKind::IntMul => int.set_mul(()),
        JeffOpKind::IntDiv | JeffOpKind::IntDivS => int.set_div_s(()),
        JeffOpKind::IntDivU => int.set_div_u(()),
        JeffOpKind::IntPow => int.set_pow(()),
        JeffOpKind::IntBitAnd => int.set_and(()),
        JeffOpKind::IntBitOr => int.set_or(()),
        JeffOpKind::IntBitXor => int.set_xor(()),
        JeffOpKind::IntNot => int.set_not(()),
        JeffOpKind::IntMinS => int.set_min_s(()),
        JeffOpKind::IntMinU => int.set_min_u(()),
        JeffOpKind::IntMaxS => int.set_max_s(()),
        JeffOpKind::IntMaxU => int.set_max_u(()),
        JeffOpKind::IntCmp | JeffOpKind::IntEq => int.set_eq(()),
        JeffOpKind::IntLtS => int.set_lt_s(()),
        JeffOpKind::IntLteS => int.set_lte_s(()),
        JeffOpKind::IntLtU => int.set_lt_u(()),
        JeffOpKind::IntLteU => int.set_lte_u(()),
        JeffOpKind::IntAbs => int.set_abs(()),
        JeffOpKind::IntRemS => int.set_rem_s(()),
        JeffOpKind::IntRemU => int.set_rem_u(()),
        JeffOpKind::IntShl => int.set_shl(()),
        JeffOpKind::IntShr => int.set_shr(()),
        JeffOpKind::IntSelect => int.set_select(()),
        JeffOpKind::IntExtS => int.set_ext_s(()),
        JeffOpKind::IntExtU => int.set_ext_u(()),
        JeffOpKind::IntTrunc => int.set_trunc(()),
        JeffOpKind::IntToFloatS => int.set_to_float_s(()),
        JeffOpKind::IntToFloatU => int.set_to_float_u(()),
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF integer operation: {:?}",
                kind
            )));
        }
    }
    Ok(())
}

fn build_int_array_instruction(
    mut array: jeff::jeff_capnp::int_array_op::Builder<'_>,
    kind: JeffOpKind,
    payload: &JeffOpPayload,
) -> JeffResult<()> {
    match kind {
        JeffOpKind::IntArrayConst => match payload {
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const1(values)) => {
                let mut list = array.init_const1(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, *value);
                }
            }
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const8(values)) => {
                let mut list = array.init_const8(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, *value);
                }
            }
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const16(values)) => {
                let mut list = array.init_const16(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, *value);
                }
            }
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const32(values)) => {
                let mut list = array.init_const32(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, *value);
                }
            }
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const64(values)) => {
                let mut list = array.init_const64(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, *value);
                }
            }
            _ => {
                return Err(JeffPlironError::SerializationFailed(
                    "integer-array constant has no array payload".to_string(),
                ));
            }
        },
        JeffOpKind::IntArrayZero => {
            if let JeffOpPayload::IntegerArrayZero { bits } = payload {
                array.set_zero(*bits);
            } else {
                return Err(JeffPlironError::SerializationFailed(
                    "integer-array zero operation has no bit-width payload".to_string(),
                ));
            }
        }
        JeffOpKind::IntArrayGetIndex => array.set_get_index(()),
        JeffOpKind::IntArraySetIndex => array.set_set_index(()),
        JeffOpKind::IntArrayLength => array.set_length(()),
        JeffOpKind::IntArrayCreate => array.set_create(()),
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF integer-array operation: {:?}",
                kind
            )));
        }
    }
    Ok(())
}

fn build_float_instruction(
    mut float: jeff::jeff_capnp::float_op::Builder<'_>,
    kind: JeffOpKind,
    payload: &JeffOpPayload,
) -> JeffResult<()> {
    match kind {
        JeffOpKind::FloatConst => match payload {
            JeffOpPayload::FloatConstant(JeffFloatConstant::Const32(value)) => {
                float.set_const32(f32::from_bits(*value));
            }
            JeffOpPayload::FloatConstant(JeffFloatConstant::Const64(value)) => {
                float.set_const64(f64::from_bits(*value));
            }
            _ => {
                return Err(JeffPlironError::SerializationFailed(
                    "float constant operation has no float payload".to_string(),
                ));
            }
        },
        JeffOpKind::FloatAdd => float.set_add(()),
        JeffOpKind::FloatSub => float.set_sub(()),
        JeffOpKind::FloatMul => float.set_mul(()),
        JeffOpKind::FloatDiv => float.set_div(()),
        JeffOpKind::FloatPow => float.set_pow(()),
        JeffOpKind::FloatCmp | JeffOpKind::FloatEq => float.set_eq(()),
        JeffOpKind::FloatLt => float.set_lt(()),
        JeffOpKind::FloatLte => float.set_lte(()),
        JeffOpKind::FloatSqrt => float.set_sqrt(()),
        JeffOpKind::FloatAbs => float.set_abs(()),
        JeffOpKind::FloatCeil => float.set_ceil(()),
        JeffOpKind::FloatFloor => float.set_floor(()),
        JeffOpKind::FloatIsNan => float.set_is_nan(()),
        JeffOpKind::FloatIsInf => float.set_is_inf(()),
        JeffOpKind::FloatExp => float.set_exp(()),
        JeffOpKind::FloatLog => float.set_log(()),
        JeffOpKind::FloatSin => float.set_sin(()),
        JeffOpKind::FloatCos => float.set_cos(()),
        JeffOpKind::FloatTan => float.set_tan(()),
        JeffOpKind::FloatAsin => float.set_asin(()),
        JeffOpKind::FloatAcos => float.set_acos(()),
        JeffOpKind::FloatAtan => float.set_atan(()),
        JeffOpKind::FloatAtan2 => float.set_atan2(()),
        JeffOpKind::FloatSinh => float.set_sinh(()),
        JeffOpKind::FloatCosh => float.set_cosh(()),
        JeffOpKind::FloatTanh => float.set_tanh(()),
        JeffOpKind::FloatAsinh => float.set_asinh(()),
        JeffOpKind::FloatAcosh => float.set_acosh(()),
        JeffOpKind::FloatAtanh => float.set_atanh(()),
        JeffOpKind::FloatMax => float.set_max(()),
        JeffOpKind::FloatMin => float.set_min(()),
        JeffOpKind::FloatSelect => float.set_select(()),
        JeffOpKind::FloatExt => float.set_ext(()),
        JeffOpKind::FloatTrunc => float.set_trunc(()),
        JeffOpKind::FloatToSInt => float.set_to_s_int(()),
        JeffOpKind::FloatToUInt => float.set_to_u_int(()),
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF float operation: {:?}",
                kind
            )));
        }
    }
    Ok(())
}

fn build_float_array_instruction(
    mut array: jeff::jeff_capnp::float_array_op::Builder<'_>,
    kind: JeffOpKind,
    payload: &JeffOpPayload,
) -> JeffResult<()> {
    match kind {
        JeffOpKind::FloatArrayConst => match payload {
            JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const32(values)) => {
                let mut list = array.init_const32(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, f32::from_bits(*value));
                }
            }
            JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const64(values)) => {
                let mut list = array.init_const64(values.len() as u32);
                for (index, value) in values.iter().enumerate() {
                    list.set(index as u32, f64::from_bits(*value));
                }
            }
            _ => {
                return Err(JeffPlironError::SerializationFailed(
                    "float-array constant has no array payload".to_string(),
                ));
            }
        },
        JeffOpKind::FloatArrayZero => {
            if let JeffOpPayload::FloatArrayZero { precision } = payload {
                array.set_zero(match precision {
                    crate::types::FloatPrecision::Float32 => {
                        jeff::jeff_capnp::FloatPrecision::Float32
                    }
                    crate::types::FloatPrecision::Float64 => {
                        jeff::jeff_capnp::FloatPrecision::Float64
                    }
                });
            } else {
                return Err(JeffPlironError::SerializationFailed(
                    "float-array zero operation has no precision payload".to_string(),
                ));
            }
        }
        JeffOpKind::FloatArrayGetIndex => array.set_get_index(()),
        JeffOpKind::FloatArraySetIndex => array.set_set_index(()),
        JeffOpKind::FloatArrayLength => array.set_length(()),
        JeffOpKind::FloatArrayCreate => array.set_create(()),
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF float-array operation: {:?}",
                kind
            )));
        }
    }
    Ok(())
}

fn build_scf_instruction(
    scf: jeff::jeff_capnp::scf_op::Builder<'_>,
    kind: JeffOpKind,
    payload: &JeffOpPayload,
    values: &[JeffValue],
    strings: &mut StringTable,
) -> JeffResult<()> {
    match kind {
        JeffOpKind::ScfSwitch => {
            if let JeffOpPayload::Switch {
                branches,
                default_branch,
            } = payload
            {
                let mut switch = scf.init_switch();
                {
                    let mut raw_branches = switch.reborrow().init_branches(branches.len() as u32);
                    for (index, branch) in branches.iter().enumerate() {
                        build_region(
                            raw_branches.reborrow().get(index as u32),
                            branch,
                            &branch.sources,
                            &branch.targets,
                            values,
                            strings,
                        )?;
                    }
                }
                if let Some(default) = default_branch {
                    build_region(
                        switch.reborrow().init_default(),
                        default,
                        &default.sources,
                        &default.targets,
                        values,
                        strings,
                    )?;
                }
            } else {
                return Err(JeffPlironError::SerializationFailed(
                    "switch operation has no branch payload".to_string(),
                ));
            }
        }
        JeffOpKind::ScfFor => {
            if let JeffOpPayload::For { region } = payload {
                build_region(
                    scf.init_for(),
                    region,
                    &region.sources,
                    &region.targets,
                    values,
                    strings,
                )?;
            } else {
                return Err(JeffPlironError::SerializationFailed(
                    "for operation has no region payload".to_string(),
                ));
            }
        }
        JeffOpKind::ScfWhile => {
            if let JeffOpPayload::While { before, after } = payload {
                let mut while_op = scf.init_while();
                build_region(
                    while_op.reborrow().init_before(),
                    before,
                    &before.sources,
                    &before.targets,
                    values,
                    strings,
                )?;
                build_region(
                    while_op.reborrow().init_after(),
                    after,
                    &after.sources,
                    &after.targets,
                    values,
                    strings,
                )?;
            } else {
                return Err(JeffPlironError::SerializationFailed(
                    "while operation has no region payload".to_string(),
                ));
            }
        }
        _ => {
            return Err(JeffPlironError::UnsupportedOp(format!(
                "unsupported JEFF control-flow operation: {:?}",
                kind
            )));
        }
    }
    Ok(())
}

pub fn serialize_type(ty: &JeffType) -> JeffResult<JeffType> {
    Ok(ty.clone())
}

pub fn serialize_value(value: &JeffValue) -> JeffResult<JeffValue> {
    let mut lowered = value.clone();
    if lowered.index.is_none() {
        lowered.index = Some(0);
    }
    Ok(lowered)
}

pub fn serialize_op(op: &JeffOp) -> JeffResult<JeffOp> {
    let mut lowered = op.clone();
    if lowered.name.is_none() {
        lowered.name = Some(format!(
            "op{}",
            lowered.inputs.len() + lowered.outputs.len()
        ));
    }
    for (idx, value) in lowered.inputs.iter_mut().enumerate() {
        if value.index.is_none() {
            value.index = Some(idx);
        }
    }
    for (idx, value) in lowered.outputs.iter_mut().enumerate() {
        if value.index.is_none() {
            value.index = Some(idx + lowered.inputs.len());
        }
    }
    lowered.input_ids = lowered
        .inputs
        .iter()
        .filter_map(|value| value.index)
        .collect();
    lowered.output_ids = lowered
        .outputs
        .iter()
        .filter_map(|value| value.index)
        .collect();
    Ok(lowered)
}

fn serialize_value_index(
    value: &mut JeffValue,
    ctx: &mut SerializationContext,
) -> JeffResult<usize> {
    let key = value
        .name
        .clone()
        .unwrap_or_else(|| format!("v{}", ctx.value_order.len()));
    let idx = match ctx.value_to_id.get(&key) {
        Some(&idx) => idx,
        None => {
            let idx = ctx.value_order.len();
            ctx.value_order.push(key.clone());
            ctx.value_to_id.insert(key.clone(), idx);
            ctx.value_map.insert(key.clone(), idx);
            idx
        }
    };
    if value.index.is_none() {
        value.index = Some(idx);
    }
    Ok(idx)
}

pub fn serialize_metadata(
    metadata: &[crate::attributes::JeffMeta],
) -> JeffResult<Vec<crate::attributes::JeffMeta>> {
    Ok(metadata.to_vec())
}

pub fn serialize_string_table(strings: &StringTable) -> JeffResult<StringTable> {
    let mut table = StringTable::new();
    for entry in &strings.entries {
        table.intern(entry.clone());
    }
    Ok(table)
}

pub fn serialize_function(function: &JeffFunction) -> JeffResult<JeffFunction> {
    let mut lowered = function.clone();
    lowered.metadata = serialize_metadata(&function.metadata)?;
    if lowered.name.is_none() {
        lowered.name = Some(format!(
            "func{}",
            lowered.arguments.len() + lowered.results.len()
        ));
    }
    for (idx, value) in lowered.arguments.iter_mut().enumerate() {
        if value.name.is_none() {
            value.name = Some(format!("arg{idx}"));
        }
        if value.index.is_none() {
            value.index = Some(idx);
        }
    }
    for (idx, value) in lowered.results.iter_mut().enumerate() {
        if value.name.is_none() {
            value.name = Some(format!("res{idx}"));
        }
        if value.index.is_none() {
            value.index = Some(idx + lowered.arguments.len());
        }
    }
    Ok(lowered)
}

pub fn serialize_region(region: &JeffRegion) -> JeffResult<JeffRegion> {
    let mut lowered = region.clone();
    lowered.metadata = serialize_metadata(&region.metadata)?;
    if lowered.name.is_none() {
        lowered.name = Some(format!("region{}", lowered.ops.len()));
    }
    for (idx, op) in lowered.ops.iter_mut().enumerate() {
        if op.name.is_none() {
            op.name = Some(format!("op{idx}"));
        }
    }
    Ok(lowered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ops::{JeffOp, JeffOpKind},
        types::FloatPrecision,
    };

    #[test]
    fn serialize_value_assigns_default_index_without_dropping_semantics() {
        let value = JeffValue::named(
            JeffType::Float {
                precision: FloatPrecision::Float64,
            },
            "theta",
        );

        let lowered = serialize_value(&value).unwrap();
        assert_eq!(lowered.name.as_deref(), Some("theta"));
        assert_eq!(lowered.index, Some(0));
        assert_eq!(
            lowered.ty,
            JeffType::Float {
                precision: FloatPrecision::Float64,
            }
        );
    }

    #[test]
    fn serialize_module_fills_missing_names_and_preserves_metadata() {
        let module = JeffModule {
            name: Some("demo".to_string()),
            strings: StringTable::new(),
            functions: vec![JeffFunction {
                name: None,
                kind: None,
                values: {
                    let mut values = crate::ops::JeffValueTable::default();
                    values.push(JeffValue::new(JeffType::Qubit).with_index(0));
                    values.push(JeffValue::new(JeffType::Qubit).with_index(1));
                    values
                },
                arguments: vec![JeffValue::new(JeffType::Qubit).with_index(0)],
                results: vec![JeffValue::new(JeffType::Qubit).with_index(1)],
                regions: vec![JeffRegion {
                    name: None,
                    sources: Vec::new(),
                    targets: Vec::new(),
                    ops: vec![JeffOp::new(JeffOpKind::QubitAlloc)],
                    metadata: vec![crate::attributes::JeffMeta {
                        name: "region.meta".to_string(),
                        value: "alpha".to_string(),
                    }],
                    metadata_payload: Vec::new(),
                }],
                metadata: vec![crate::attributes::JeffMeta {
                    name: "function.meta".to_string(),
                    value: "beta".to_string(),
                }],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![crate::attributes::JeffMeta {
                name: "module.meta".to_string(),
                value: "gamma".to_string(),
            }],
            metadata_payload: Vec::new(),
            version: None,
            entrypoint: None,
            tool: None,
            tool_version: None,
        };

        let bytes = serialize_to_bytes(&module).unwrap();
        let lowered = crate::deserialization::deserialize_from_bytes(&bytes).unwrap();
        assert_eq!(lowered.name, None);
        assert_eq!(lowered.functions[0].name.as_deref(), Some("func0"));
        assert_eq!(lowered.functions[0].regions[0].name, None);
        assert_eq!(lowered.functions[0].regions[0].ops[0].name, None);
        assert_eq!(lowered.metadata[0].value, "gamma");
        assert_eq!(lowered.functions[0].metadata[0].value, "beta");
        assert_eq!(lowered.functions[0].regions[0].metadata[0].value, "alpha");
        assert_eq!(lowered.functions[0].arguments[0].index, Some(0));
        assert_eq!(lowered.functions[0].results[0].index, Some(1));
    }
}
