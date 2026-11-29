use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use capnp::message::ReaderOptions;
use pliron::{
    attribute::{AttrObj, Attribute},
    basic_block::BasicBlock,
    builtin::{
        attributes::{
            BoolAttr, FPDoubleAttr, FPSingleAttr, IntegerAttr, StringAttr, TypeAttr, VecAttr,
        },
        op_interfaces::SymbolOpInterface,
        ops::ModuleOp,
        types::{FunctionType, IntegerType, Signedness},
    },
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::{Operation, verify_operation},
    r#type::{TypeHandle, TypedHandle},
    utils::apint::{APInt, bw},
    value::Value,
};

use crate::{
    dialect::register_jeff_dialect,
    error::{JeffPlironError, JeffResult},
    ops::{
        JeffFloatArrayConstant, JeffFloatConstant, JeffFunction, JeffIntegerArrayConstant,
        JeffIntegerConstant, JeffModule, JeffOp, JeffOpKind, JeffOpPayload, JeffRegion,
    },
    pliron_ops::{
        ATTR_ARRAY_ZERO_PRECISION, ATTR_ARRAY_ZERO_WIDTH, ATTR_CONSTANT, ATTR_CUSTOM_NAME,
        ATTR_CUSTOM_NAME_INDEX, ATTR_CUSTOM_PARAMS, ATTR_CUSTOM_QUBITS, ATTR_DECL_INPUT_METADATA,
        ATTR_DECL_OUTPUT_METADATA, ATTR_FUNCTION_ID, ATTR_FUNCTION_NAME, ATTR_FUNCTION_NAME_INDEX,
        ATTR_FUNCTION_TARGET, ATTR_FUNCTION_TYPE, ATTR_GATE_ADJOINT, ATTR_GATE_CONTROL_QUBITS,
        ATTR_GATE_POWER, ATTR_INPUT_IDS, ATTR_METADATA, ATTR_MODULE_ENTRYPOINT,
        ATTR_MODULE_STRINGS, ATTR_MODULE_TOOL, ATTR_MODULE_TOOL_VERSION, ATTR_MODULE_VERSION_MAJOR,
        ATTR_MODULE_VERSION_MINOR, ATTR_MODULE_VERSION_PATCH, ATTR_OUTPUT_IDS, ATTR_PPR_PAULIS,
        ATTR_REGION_SOURCE_IDS, ATTR_REGION_TARGET_IDS, ATTR_SWITCH_BRANCHES, ATTR_SWITCH_DEFAULT,
        ATTR_VALUE_METADATA, ATTR_VALUE_TYPES, FuncDeclOp, FuncDefOp, YieldOp, new_operation,
    },
    types::{FloatArrayType, FloatType, IntArrayType, IntType, JeffType, QubitType, QuregType},
};

const MODULE_NAME: &str = "jeff_module";

struct ImportData<'raw, 'model> {
    raw_module: jeff::jeff_capnp::module::Reader<'raw>,
    function: &'model JeffFunction,
}

/// Parse a JEFF 0.3.x binary and construct a verified Pliron module.
///
/// The caller owns `ctx`. Function symbols, SSA values, nested regions, payload
/// attributes, metadata, and JEFF value IDs are constructed in that context;
/// wire-only helper models are not returned.
pub fn deserialize_to_pliron_bytes(ctx: &mut Context, bytes: &[u8]) -> JeffResult<ModuleOp> {
    let mut slice = bytes;
    let message = capnp::serialize::read_message_from_flat_slice(&mut slice, ReaderOptions::new())
        .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    if !slice.is_empty() {
        return Err(JeffPlironError::MalformedJeff {
            context: "module".to_string(),
            reason: format!("{} trailing bytes follow the JEFF message", slice.len()),
        });
    }
    let raw = message
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .map_err(|error| JeffPlironError::DeserializationFailed(error.to_string()))?;
    validate_supported_version(raw)?;
    let semantic = crate::deserialization::deserialize_from_bytes(bytes)?;

    validate_conversion_model(&semantic)?;
    build_pliron_module(ctx, &semantic, raw)
}

/// Read a JEFF 0.3.x file and construct a verified Pliron module.
///
/// This performs the same conversion as [`deserialize_to_pliron_bytes`] after
/// reporting file read failures distinctly from JEFF or Pliron conversion
/// errors.
pub fn deserialize_to_pliron_file(
    ctx: &mut Context,
    path: impl AsRef<Path>,
) -> JeffResult<ModuleOp> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|error| JeffPlironError::ReadFileFailed {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    deserialize_to_pliron_bytes(ctx, &bytes)
}

fn conversion_error(context: impl Into<String>, reason: impl Into<String>) -> JeffPlironError {
    JeffPlironError::PlironConversionFailed {
        context: context.into(),
        reason: reason.into(),
    }
}

fn validate_conversion_model(module: &JeffModule) -> JeffResult<()> {
    let mut names = HashSet::new();
    for (function_id, function) in module.functions.iter().enumerate() {
        let name = function.name.as_deref().ok_or_else(|| {
            conversion_error(
                format!("function {function_id}"),
                "deserialized function has no name",
            )
        })?;
        if !names.insert(name) {
            return Err(conversion_error(
                format!("function {function_id}"),
                format!("duplicate JEFF function name {name:?}"),
            ));
        }
    }

    for function in &module.functions {
        for region in &function.regions {
            validate_region_signatures(region, function, module)?;
        }
    }
    Ok(())
}

fn region_value_types(region: &JeffRegion, function: &JeffFunction) -> JeffResult<Vec<JeffType>> {
    region
        .sources
        .iter()
        .chain(&region.targets)
        .map(|id| {
            function
                .values
                .get(*id)
                .map(|value| value.ty.clone())
                .ok_or_else(|| {
                    conversion_error(
                        "region signature",
                        format!("JEFF value ID {id} is outside the function value table"),
                    )
                })
        })
        .collect()
}

fn validate_region_signatures(
    region: &JeffRegion,
    function: &JeffFunction,
    module: &JeffModule,
) -> JeffResult<()> {
    for op in &region.ops {
        match &op.payload {
            JeffOpPayload::FunctionCall { function_id } => {
                let target = module.functions.get(*function_id as usize).ok_or_else(|| {
                    conversion_error(
                        op.semantic_name(),
                        format!("call target {function_id} is outside the module"),
                    )
                })?;
                let input_types: Vec<_> = op.inputs.iter().map(|value| value.ty.clone()).collect();
                let output_types: Vec<_> =
                    op.outputs.iter().map(|value| value.ty.clone()).collect();
                let expected_inputs: Vec<_> = target
                    .arguments
                    .iter()
                    .map(|value| value.ty.clone())
                    .collect();
                let expected_outputs: Vec<_> = target
                    .results
                    .iter()
                    .map(|value| value.ty.clone())
                    .collect();
                if input_types != expected_inputs || output_types != expected_outputs {
                    return Err(conversion_error(
                        op.semantic_name(),
                        format!(
                            "call signature {input_types:?} -> {output_types:?} does not match target {expected_inputs:?} -> {expected_outputs:?}"
                        ),
                    ));
                }
            }
            JeffOpPayload::Switch {
                branches,
                default_branch,
            } => {
                if op.inputs.is_empty() {
                    return Err(conversion_error(
                        op.semantic_name(),
                        "switch requires a selector input",
                    ));
                }
                let expected_sources: Vec<_> = op.inputs[1..]
                    .iter()
                    .map(|value| value.ty.clone())
                    .collect();
                let expected_targets: Vec<_> =
                    op.outputs.iter().map(|value| value.ty.clone()).collect();
                for branch in branches.iter().chain(default_branch.iter()) {
                    validate_region_pair(
                        branch,
                        function,
                        &expected_sources,
                        &expected_targets,
                        "switch branch",
                    )?;
                    validate_region_signatures(branch, function, module)?;
                }
            }
            JeffOpPayload::For { region } => {
                if op.inputs.len() < 3 {
                    return Err(conversion_error(
                        op.semantic_name(),
                        "for loop requires start, stop, and step inputs",
                    ));
                }
                let mut expected_sources = vec![op.inputs[0].ty.clone()];
                expected_sources.extend(op.inputs[3..].iter().map(|value| value.ty.clone()));
                let expected_targets: Vec<_> =
                    op.outputs.iter().map(|value| value.ty.clone()).collect();
                validate_region_pair(
                    region,
                    function,
                    &expected_sources,
                    &expected_targets,
                    "for body",
                )?;
                validate_region_signatures(region, function, module)?;
            }
            JeffOpPayload::While { before, after } => {
                let before_sources: Vec<_> =
                    op.inputs.iter().map(|value| value.ty.clone()).collect();
                let before_targets: Vec<_> = std::iter::once(JeffType::int(1))
                    .chain(op.outputs.iter().map(|value| value.ty.clone()))
                    .collect();
                let after_sources: Vec<_> =
                    op.outputs.iter().map(|value| value.ty.clone()).collect();
                let after_targets: Vec<_> =
                    op.inputs.iter().map(|value| value.ty.clone()).collect();
                validate_region_pair(
                    before,
                    function,
                    &before_sources,
                    &before_targets,
                    "while before",
                )?;
                validate_region_pair(
                    after,
                    function,
                    &after_sources,
                    &after_targets,
                    "while after",
                )?;
                validate_region_signatures(before, function, module)?;
                validate_region_signatures(after, function, module)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_region_pair(
    region: &JeffRegion,
    function: &JeffFunction,
    expected_sources: &[JeffType],
    expected_targets: &[JeffType],
    context: &str,
) -> JeffResult<()> {
    let types = region_value_types(region, function)?;
    let split = region.sources.len();
    if types[..split] != *expected_sources || types[split..] != *expected_targets {
        return Err(conversion_error(
            context,
            format!(
                "region signature {:?} -> {:?} does not match expected {expected_sources:?} -> {expected_targets:?}",
                &types[..split],
                &types[split..]
            ),
        ));
    }
    Ok(())
}

fn build_pliron_module(
    ctx: &mut Context,
    semantic: &JeffModule,
    raw: jeff::jeff_capnp::module::Reader<'_>,
) -> JeffResult<ModuleOp> {
    validate_supported_version(raw)?;
    register_jeff_dialect(ctx);
    let module = ModuleOp::new(
        ctx,
        Identifier::try_from(MODULE_NAME).expect("valid fixed module name"),
    );
    attach_module_attributes(ctx, &module, semantic, raw)?;

    let raw_functions = raw
        .get_functions()
        .map_err(|error| conversion_error("module functions", error.to_string()))?;
    if raw_functions.len() as usize != semantic.functions.len() {
        return Err(conversion_error(
            "module functions",
            "raw and semantic function counts differ",
        ));
    }

    let module_body = module
        .get_operation()
        .deref(ctx)
        .get_region(0)
        .deref(ctx)
        .get_head()
        .expect("builtin.module always has one block");
    for (function_id, function) in semantic.functions.iter().enumerate() {
        let raw_function = raw_functions.get(function_id as u32);
        let operation = build_function(ctx, function_id, function, raw, raw_function)?;
        operation.insert_at_back(module_body, ctx);
    }

    verify_operation(module.get_operation(), ctx)
        .map_err(|error| JeffPlironError::PlironVerificationFailed(error.to_string()))?;
    Ok(module)
}

fn validate_supported_version(raw: jeff::jeff_capnp::module::Reader<'_>) -> JeffResult<()> {
    if raw.get_version() != 0 || raw.get_version_minor() != 3 {
        return Err(JeffPlironError::UnsupportedJeffForPliron(format!(
            "JEFF version {}.{}.{} is outside the supported 0.3.x line",
            raw.get_version(),
            raw.get_version_minor(),
            raw.get_version_patch()
        )));
    }
    Ok(())
}

fn attach_module_attributes(
    ctx: &mut Context,
    module: &ModuleOp,
    semantic: &JeffModule,
    raw: jeff::jeff_capnp::module::Reader<'_>,
) -> JeffResult<()> {
    set_integer(
        module.get_operation(),
        ctx,
        ATTR_MODULE_VERSION_MAJOR,
        32,
        raw.get_version() as u64,
    );
    set_integer(
        module.get_operation(),
        ctx,
        ATTR_MODULE_VERSION_MINOR,
        32,
        raw.get_version_minor() as u64,
    );
    set_integer(
        module.get_operation(),
        ctx,
        ATTR_MODULE_VERSION_PATCH,
        32,
        raw.get_version_patch() as u64,
    );
    set_attr(
        module.get_operation(),
        ctx,
        ATTR_MODULE_STRINGS,
        raw_string_table(raw)?,
    );
    set_attr(
        module.get_operation(),
        ctx,
        ATTR_METADATA,
        raw_metadata_attr(
            ctx,
            raw.get_strings()
                .map_err(|error| conversion_error("module strings", error.to_string()))?,
            raw.get_metadata()
                .map_err(|error| conversion_error("module metadata", error.to_string()))?,
        )?,
    );
    if semantic.entrypoint.is_some() {
        set_integer(
            module.get_operation(),
            ctx,
            ATTR_MODULE_ENTRYPOINT,
            16,
            raw.get_entrypoint() as u64,
        );
    }
    if raw.has_tool() {
        set_attr(
            module.get_operation(),
            ctx,
            ATTR_MODULE_TOOL,
            StringAttr::new(
                raw.get_tool()
                    .map_err(|error| conversion_error("module tool", error.to_string()))?
                    .to_str()
                    .map_err(|error| conversion_error("module tool", error.to_string()))?
                    .to_string(),
            ),
        );
    }
    if raw.has_tool_version() {
        set_attr(
            module.get_operation(),
            ctx,
            ATTR_MODULE_TOOL_VERSION,
            StringAttr::new(
                raw.get_tool_version()
                    .map_err(|error| conversion_error("module tool version", error.to_string()))?
                    .to_str()
                    .map_err(|error| conversion_error("module tool version", error.to_string()))?
                    .to_string(),
            ),
        );
    }
    Ok(())
}

fn build_function(
    ctx: &mut Context,
    function_id: usize,
    function: &JeffFunction,
    raw_module: jeff::jeff_capnp::module::Reader<'_>,
    raw_function: jeff::jeff_capnp::function::Reader<'_>,
) -> JeffResult<Ptr<Operation>> {
    let arguments: Vec<_> = function
        .arguments
        .iter()
        .map(|value| pliron_type(ctx, &value.ty))
        .collect::<JeffResult<_>>()?;
    let results: Vec<_> = function
        .results
        .iter()
        .map(|value| pliron_type(ctx, &value.ty))
        .collect::<JeffResult<_>>()?;
    let signature: TypedHandle<FunctionType> = FunctionType::get(ctx, arguments, results);

    let operation = match raw_function
        .which()
        .map_err(|error| conversion_error(format!("function {function_id}"), error.to_string()))?
    {
        jeff::jeff_capnp::function::Which::Declaration(declaration) => {
            let declaration_op = FuncDeclOp::new(ctx);
            declaration_op.set_symbol_name(
                ctx,
                Identifier::try_from(format!("func_{function_id}"))
                    .expect("generated function symbols are valid identifiers"),
            );
            let operation = declaration_op.get_operation();
            let inputs = declaration
                .get_inputs()
                .map_err(|error| conversion_error("declaration inputs", error.to_string()))?;
            let outputs = declaration
                .get_outputs()
                .map_err(|error| conversion_error("declaration outputs", error.to_string()))?;
            set_attr(
                operation,
                ctx,
                ATTR_DECL_INPUT_METADATA,
                raw_values_metadata_attr(ctx, raw_module, inputs)?,
            );
            set_attr(
                operation,
                ctx,
                ATTR_DECL_OUTPUT_METADATA,
                raw_values_metadata_attr(ctx, raw_module, outputs)?,
            );
            operation
        }
        jeff::jeff_capnp::function::Which::Definition(definition) => {
            let definition_op = FuncDefOp::new(ctx);
            definition_op.set_symbol_name(
                ctx,
                Identifier::try_from(format!("func_{function_id}"))
                    .expect("generated function symbols are valid identifiers"),
            );
            let operation = definition_op.get_operation();
            let raw_values = definition
                .get_values()
                .map_err(|error| conversion_error("function values", error.to_string()))?;
            set_attr(
                operation,
                ctx,
                ATTR_VALUE_METADATA,
                raw_values_metadata_attr(ctx, raw_module, raw_values)?,
            );
            let value_types = function
                .values
                .entries
                .iter()
                .map(|value| pliron_type(ctx, &value.ty).map(|ty| AttrObj::from(TypeAttr::new(ty))))
                .collect::<JeffResult<Vec<_>>>()?;
            set_attr(operation, ctx, ATTR_VALUE_TYPES, VecAttr::new(value_types));
            let region = function.regions.first().ok_or_else(|| {
                conversion_error(
                    format!("function {function_id}"),
                    "definition has no semantic region",
                )
            })?;
            let body = definition
                .get_body()
                .map_err(|error| conversion_error("function body", error.to_string()))?;
            let parent_region = operation.deref(ctx).get_region(0);
            let import = ImportData {
                raw_module,
                function,
            };
            build_region(
                ctx,
                region,
                body,
                &import,
                parent_region,
                format!("function {function_id} body"),
            )?;
            operation
        }
    };

    set_integer(operation, ctx, ATTR_FUNCTION_ID, 16, function_id as u64);
    let raw_strings = raw_module
        .get_strings()
        .map_err(|error| conversion_error("module strings", error.to_string()))?;
    let name = raw_strings
        .get(raw_function.get_name() as u32)
        .map_err(|error| conversion_error("function name", error.to_string()))?
        .to_str()
        .map_err(|error| conversion_error("function name", error.to_string()))?;
    set_attr(
        operation,
        ctx,
        ATTR_FUNCTION_NAME,
        StringAttr::new(name.to_string()),
    );
    set_integer(
        operation,
        ctx,
        ATTR_FUNCTION_NAME_INDEX,
        16,
        u64::from(raw_function.get_name()),
    );
    set_attr(
        operation,
        ctx,
        ATTR_FUNCTION_TYPE,
        TypeAttr::new(signature.into()),
    );
    set_attr(
        operation,
        ctx,
        ATTR_METADATA,
        raw_metadata_attr(
            ctx,
            raw_strings,
            raw_function
                .get_metadata()
                .map_err(|error| conversion_error("function metadata", error.to_string()))?,
        )?,
    );

    Ok(operation)
}

fn build_region(
    ctx: &mut Context,
    region: &JeffRegion,
    raw_region: jeff::jeff_capnp::region::Reader<'_>,
    import: &ImportData<'_, '_>,
    parent_region: Ptr<pliron::region::Region>,
    context: String,
) -> JeffResult<Ptr<BasicBlock>> {
    let raw_sources = raw_region
        .get_sources()
        .map_err(|error| conversion_error(context.clone(), error.to_string()))?;
    let raw_targets = raw_region
        .get_targets()
        .map_err(|error| conversion_error(context.clone(), error.to_string()))?;
    if raw_sources.iter().map(|id| id as usize).collect::<Vec<_>>() != region.sources
        || raw_targets.iter().map(|id| id as usize).collect::<Vec<_>>() != region.targets
    {
        return Err(conversion_error(
            context,
            "raw and semantic region boundaries differ",
        ));
    }
    let mut seen_sources = HashSet::new();
    let mut source_types = Vec::new();
    for id in &region.sources {
        if !seen_sources.insert(*id) {
            return Err(conversion_error(
                context.clone(),
                format!("region source ID {id} is repeated"),
            ));
        }
        source_types.push(pliron_type(
            ctx,
            &import
                .function
                .values
                .get(*id)
                .ok_or_else(|| conversion_error(context.clone(), format!("missing value {id}")))?
                .ty,
        )?);
    }
    let block = BasicBlock::new(ctx, None, source_types);
    block.insert_at_back(parent_region, ctx);
    set_block_attribute(
        block,
        ctx,
        ATTR_REGION_SOURCE_IDS,
        integer_vector(ctx, &region.sources, 32),
    );
    set_block_attribute(
        block,
        ctx,
        ATTR_REGION_TARGET_IDS,
        integer_vector(ctx, &region.targets, 32),
    );
    set_block_attribute(
        block,
        ctx,
        ATTR_METADATA,
        raw_metadata_attr(
            ctx,
            import
                .raw_module
                .get_strings()
                .map_err(|error| conversion_error(context.clone(), error.to_string()))?,
            raw_region
                .get_metadata()
                .map_err(|error| conversion_error(context.clone(), error.to_string()))?,
        )?,
    );

    let mut values = HashMap::new();
    for (position, id) in region.sources.iter().enumerate() {
        values.insert(*id, block.deref(ctx).get_argument(position));
    }

    let raw_operations = raw_region
        .get_operations()
        .map_err(|error| conversion_error(context.clone(), error.to_string()))?;
    if raw_operations.len() as usize != region.ops.len() {
        return Err(conversion_error(
            context,
            "raw and semantic operation counts differ",
        ));
    }

    let mut pending: Vec<_> = (0..region.ops.len()).collect();
    let mut defined_in_region = HashSet::new();
    while !pending.is_empty() {
        let ready = pending.iter().position(|index| {
            let op = &region.ops[*index];
            op.input_ids.iter().all(|id| values.contains_key(id))
        });
        let Some(ready) = ready else {
            let unresolved = pending
                .iter()
                .flat_map(|index| {
                    region.ops[*index]
                        .input_ids
                        .iter()
                        .filter(|id| !values.contains_key(id))
                        .copied()
                })
                .collect::<HashSet<_>>();
            return Err(conversion_error(
                context,
                format!("cannot schedule JEFF operations; unresolved value IDs: {unresolved:?}"),
            ));
        };
        let index = pending.remove(ready);
        let op = &region.ops[index];
        let raw_op = raw_operations.get(index as u32);
        let operation = build_operation(ctx, op, raw_op, &values, import.raw_module)?;
        operation.insert_at_back(block, ctx);
        for (position, id) in op.output_ids.iter().enumerate() {
            if !defined_in_region.insert(*id) {
                return Err(conversion_error(
                    context.clone(),
                    format!("JEFF value ID {id} is defined more than once in one region"),
                ));
            }
            values.insert(*id, operation.deref(ctx).get_result(position));
        }
        build_nested_regions(ctx, op, raw_op, import, operation, &context)?;
    }

    let targets = region
        .targets
        .iter()
        .map(|id| {
            values.get(id).copied().ok_or_else(|| {
                conversion_error(
                    context.clone(),
                    format!("region target ID {id} is not defined"),
                )
            })
        })
        .collect::<JeffResult<Vec<_>>>()?;
    let yield_op = YieldOp::new(ctx, targets).get_operation();
    set_attr(
        yield_op,
        ctx,
        ATTR_INPUT_IDS,
        integer_vector(ctx, &region.targets, 32),
    );
    set_attr(yield_op, ctx, ATTR_OUTPUT_IDS, integer_vector(ctx, &[], 32));
    yield_op.insert_at_back(block, ctx);
    Ok(block)
}

fn build_operation(
    ctx: &mut Context,
    op: &JeffOp,
    raw_op: jeff::jeff_capnp::op::Reader<'_>,
    values: &HashMap<usize, Value>,
    raw_module: jeff::jeff_capnp::module::Reader<'_>,
) -> JeffResult<Ptr<Operation>> {
    let raw_inputs: Vec<_> = raw_op
        .get_inputs()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
        .iter()
        .map(|id| id as usize)
        .collect();
    if raw_inputs != op.input_ids {
        return Err(conversion_error(
            op.semantic_name(),
            "raw and semantic input IDs differ",
        ));
    }
    let operands = op
        .input_ids
        .iter()
        .map(|id| {
            values.get(id).copied().ok_or_else(|| {
                conversion_error(
                    op.semantic_name(),
                    format!("input value ID {id} is not available"),
                )
            })
        })
        .collect::<JeffResult<Vec<_>>>()?;
    let result_types = op
        .outputs
        .iter()
        .map(|value| pliron_type(ctx, &value.ty))
        .collect::<JeffResult<Vec<_>>>()?;
    let num_regions = match &op.payload {
        JeffOpPayload::Switch {
            branches,
            default_branch,
        } => branches.len() + usize::from(default_branch.is_some()),
        JeffOpPayload::For { .. } => 1,
        JeffOpPayload::While { .. } => 2,
        _ => 0,
    };
    let operation =
        new_operation(ctx, op.kind, operands, result_types, num_regions).ok_or_else(|| {
            JeffPlironError::UnsupportedJeffForPliron(format!(
                "compatibility-only operation kind {:?}",
                op.kind
            ))
        })?;

    set_attr(
        operation,
        ctx,
        ATTR_INPUT_IDS,
        integer_vector(ctx, &op.input_ids, 32),
    );
    set_attr(
        operation,
        ctx,
        ATTR_OUTPUT_IDS,
        integer_vector(ctx, &op.output_ids, 32),
    );
    set_attr(
        operation,
        ctx,
        ATTR_METADATA,
        raw_metadata_attr(
            ctx,
            raw_module
                .get_strings()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?,
            raw_op
                .get_metadata()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?,
        )?,
    );
    let raw_outputs: Vec<_> = raw_op
        .get_outputs()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
        .iter()
        .map(|id| id as usize)
        .collect();
    if raw_outputs != op.output_ids {
        return Err(conversion_error(
            op.semantic_name(),
            "raw and semantic output IDs differ",
        ));
    }
    attach_payload_attributes(ctx, operation, op)?;
    attach_raw_gate_attributes(ctx, operation, op, raw_op, raw_module)?;
    Ok(operation)
}

fn attach_payload_attributes(
    ctx: &Context,
    operation: Ptr<Operation>,
    op: &JeffOp,
) -> JeffResult<()> {
    match &op.payload {
        JeffOpPayload::None => {}
        JeffOpPayload::Gate(gate) => {
            set_integer(
                operation,
                ctx,
                ATTR_GATE_CONTROL_QUBITS,
                8,
                gate.control_count as u64,
            );
            set_attr(
                operation,
                ctx,
                ATTR_GATE_ADJOINT,
                BoolAttr::new(gate.adjoint),
            );
            set_integer(
                operation,
                ctx,
                ATTR_GATE_POWER,
                8,
                gate.power.unwrap_or(1) as u64,
            );
            if op.kind == JeffOpKind::Custom {
                let name = gate
                    .gate_name
                    .clone()
                    .or_else(|| gate.custom.first().cloned())
                    .ok_or_else(|| {
                        conversion_error(op.semantic_name(), "custom gate has no name")
                    })?;
                let qubits = gate.custom.get(1).ok_or_else(|| {
                    conversion_error(op.semantic_name(), "custom gate has no qubit count")
                })?;
                let params = gate.custom.get(2).ok_or_else(|| {
                    conversion_error(op.semantic_name(), "custom gate has no parameter count")
                })?;
                set_attr(operation, ctx, ATTR_CUSTOM_NAME, StringAttr::new(name));
                set_integer(
                    operation,
                    ctx,
                    ATTR_CUSTOM_QUBITS,
                    8,
                    qubits.parse::<u64>().map_err(|_| {
                        conversion_error(op.semantic_name(), "invalid custom qubit count")
                    })?,
                );
                set_integer(
                    operation,
                    ctx,
                    ATTR_CUSTOM_PARAMS,
                    8,
                    params.parse::<u64>().map_err(|_| {
                        conversion_error(op.semantic_name(), "invalid custom parameter count")
                    })?,
                );
            }
            if op.kind == JeffOpKind::Ppr {
                let paulis = gate
                    .pauli_string
                    .as_deref()
                    .ok_or_else(|| conversion_error(op.semantic_name(), "PPR has no Pauli string"))?
                    .trim()
                    .trim_start_matches("PauliString(")
                    .trim_end_matches(')')
                    .trim();
                set_attr(
                    operation,
                    ctx,
                    ATTR_PPR_PAULIS,
                    StringAttr::new(paulis.to_string()),
                );
            }
        }
        JeffOpPayload::IntegerConstant(value) => {
            let (bits, value) = match value {
                JeffIntegerConstant::Const1(value) => (1, u64::from(*value)),
                JeffIntegerConstant::Const8(value) => (8, u64::from(*value)),
                JeffIntegerConstant::Const16(value) => (16, u64::from(*value)),
                JeffIntegerConstant::Const32(value) => (32, u64::from(*value)),
                JeffIntegerConstant::Const64(value) => (64, *value),
            };
            set_integer(operation, ctx, ATTR_CONSTANT, bits, value);
        }
        JeffOpPayload::IntegerArrayConstant(value) => {
            let values = match value {
                JeffIntegerArrayConstant::Const1(values) => (
                    1,
                    values
                        .iter()
                        .map(|value| u64::from(*value))
                        .collect::<Vec<_>>(),
                ),
                JeffIntegerArrayConstant::Const8(values) => (
                    8,
                    values
                        .iter()
                        .map(|value| u64::from(*value))
                        .collect::<Vec<_>>(),
                ),
                JeffIntegerArrayConstant::Const16(values) => (
                    16,
                    values
                        .iter()
                        .map(|value| u64::from(*value))
                        .collect::<Vec<_>>(),
                ),
                JeffIntegerArrayConstant::Const32(values) => (
                    32,
                    values
                        .iter()
                        .map(|value| u64::from(*value))
                        .collect::<Vec<_>>(),
                ),
                JeffIntegerArrayConstant::Const64(values) => (64, values.clone()),
            };
            let values = values
                .1
                .into_iter()
                .map(|value| integer_attr(ctx, values.0, value).into())
                .collect();
            set_attr(operation, ctx, ATTR_CONSTANT, VecAttr::new(values));
        }
        JeffOpPayload::IntegerArrayZero { bits } => {
            set_integer(operation, ctx, ATTR_ARRAY_ZERO_WIDTH, 8, u64::from(*bits));
        }
        JeffOpPayload::FloatConstant(value) => {
            let value: AttrObj = match value {
                JeffFloatConstant::Const32(value) => {
                    FPSingleAttr::from(f32::from_bits(*value)).into()
                }
                JeffFloatConstant::Const64(value) => {
                    FPDoubleAttr::from(f64::from_bits(*value)).into()
                }
            };
            set_attr_object(operation, ctx, ATTR_CONSTANT, value);
        }
        JeffOpPayload::FloatArrayConstant(value) => {
            let values = match value {
                JeffFloatArrayConstant::Const32(values) => values
                    .iter()
                    .map(|value| AttrObj::from(FPSingleAttr::from(f32::from_bits(*value))))
                    .collect(),
                JeffFloatArrayConstant::Const64(values) => values
                    .iter()
                    .map(|value| AttrObj::from(FPDoubleAttr::from(f64::from_bits(*value))))
                    .collect(),
            };
            set_attr(operation, ctx, ATTR_CONSTANT, VecAttr::new(values));
        }
        JeffOpPayload::FloatArrayZero { precision } => {
            set_integer(
                operation,
                ctx,
                ATTR_ARRAY_ZERO_PRECISION,
                8,
                u64::from(precision.bits()),
            );
        }
        JeffOpPayload::FunctionCall { function_id } => {
            set_integer(
                operation,
                ctx,
                ATTR_FUNCTION_TARGET,
                16,
                u64::from(*function_id),
            );
        }
        JeffOpPayload::Switch {
            branches,
            default_branch,
        } => {
            set_integer(
                operation,
                ctx,
                ATTR_SWITCH_BRANCHES,
                32,
                branches.len() as u64,
            );
            set_attr(
                operation,
                ctx,
                ATTR_SWITCH_DEFAULT,
                BoolAttr::new(default_branch.is_some()),
            );
        }
        JeffOpPayload::For { .. } | JeffOpPayload::While { .. } => {}
    }
    Ok(())
}

fn attach_raw_gate_attributes(
    ctx: &Context,
    operation: Ptr<Operation>,
    op: &JeffOp,
    raw_op: jeff::jeff_capnp::op::Reader<'_>,
    raw_module: jeff::jeff_capnp::module::Reader<'_>,
) -> JeffResult<()> {
    if !matches!(op.payload, JeffOpPayload::Gate(_)) {
        return Ok(());
    }
    let instruction = raw_op
        .get_instruction()
        .which()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?;
    let qubit = match instruction {
        jeff::jeff_capnp::op::instruction::Which::Qubit(qubit) => {
            qubit.map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
        }
        _ => {
            return Err(conversion_error(
                op.semantic_name(),
                "gate payload has a non-qubit instruction",
            ));
        }
    };
    let gate = match qubit
        .which()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
    {
        jeff::jeff_capnp::qubit_op::Which::Gate(gate) => {
            gate.map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
        }
        _ => {
            return Err(conversion_error(
                op.semantic_name(),
                "gate payload has a non-gate qubit instruction",
            ));
        }
    };
    set_integer(
        operation,
        ctx,
        ATTR_GATE_CONTROL_QUBITS,
        8,
        u64::from(gate.get_control_qubits()),
    );
    set_attr(
        operation,
        ctx,
        ATTR_GATE_ADJOINT,
        BoolAttr::new(gate.get_adjoint()),
    );
    set_integer(
        operation,
        ctx,
        ATTR_GATE_POWER,
        8,
        u64::from(gate.get_power()),
    );

    match gate
        .which()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
    {
        jeff::jeff_capnp::qubit_gate::Which::Custom(custom) => {
            let strings = raw_module
                .get_strings()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?;
            let name = strings
                .get(u32::from(custom.get_name()))
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
                .to_str()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?;
            set_attr(
                operation,
                ctx,
                ATTR_CUSTOM_NAME,
                StringAttr::new(name.to_string()),
            );
            set_integer(
                operation,
                ctx,
                ATTR_CUSTOM_NAME_INDEX,
                16,
                u64::from(custom.get_name()),
            );
            set_integer(
                operation,
                ctx,
                ATTR_CUSTOM_QUBITS,
                8,
                u64::from(custom.get_num_qubits()),
            );
            set_integer(
                operation,
                ctx,
                ATTR_CUSTOM_PARAMS,
                8,
                u64::from(custom.get_num_params()),
            );
        }
        jeff::jeff_capnp::qubit_gate::Which::Ppr(ppr) => {
            let mut paulis = String::new();
            for pauli in ppr
                .get_pauli_string()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
                .iter()
            {
                paulis.push(
                    match pauli
                        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
                    {
                        jeff::jeff_capnp::Pauli::I => 'I',
                        jeff::jeff_capnp::Pauli::X => 'X',
                        jeff::jeff_capnp::Pauli::Y => 'Y',
                        jeff::jeff_capnp::Pauli::Z => 'Z',
                    },
                );
            }
            set_attr(operation, ctx, ATTR_PPR_PAULIS, StringAttr::new(paulis));
        }
        jeff::jeff_capnp::qubit_gate::Which::WellKnown(_) => {}
    }
    Ok(())
}

fn build_nested_regions(
    ctx: &mut Context,
    op: &JeffOp,
    raw_op: jeff::jeff_capnp::op::Reader<'_>,
    import: &ImportData<'_, '_>,
    operation: Ptr<Operation>,
    context: &str,
) -> JeffResult<()> {
    let scf = match raw_op
        .get_instruction()
        .which()
        .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
    {
        jeff::jeff_capnp::op::instruction::Which::Scf(scf) => {
            scf.map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
        }
        _ if matches!(
            op.payload,
            JeffOpPayload::Switch { .. } | JeffOpPayload::For { .. } | JeffOpPayload::While { .. }
        ) =>
        {
            return Err(conversion_error(
                op.semantic_name(),
                "SCF semantic payload has a non-SCF raw instruction",
            ));
        }
        _ => return Ok(()),
    };

    let regions: Vec<_> = operation.deref(ctx).regions().collect();
    match &op.payload {
        JeffOpPayload::Switch {
            branches,
            default_branch,
        } => {
            let switch = match scf
                .which()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
            {
                jeff::jeff_capnp::scf_op::Which::Switch(switch) => switch,
                _ => {
                    return Err(conversion_error(
                        op.semantic_name(),
                        "switch payload has a different raw SCF union",
                    ));
                }
            };
            let raw_branches = switch
                .get_branches()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?;
            if raw_branches.len() as usize != branches.len() {
                return Err(conversion_error(
                    op.semantic_name(),
                    "raw and semantic switch branch counts differ",
                ));
            }
            for (index, branch) in branches.iter().enumerate() {
                build_region(
                    ctx,
                    branch,
                    raw_branches.get(index as u32),
                    import,
                    regions[index],
                    format!("{context} switch branch {index}"),
                )?;
            }
            if let Some(default) = default_branch {
                let raw_default = switch
                    .get_default()
                    .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?;
                build_region(
                    ctx,
                    default,
                    raw_default,
                    import,
                    regions[branches.len()],
                    format!("{context} switch default"),
                )?;
            }
        }
        JeffOpPayload::For { region } => {
            let raw_region = match scf
                .which()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
            {
                jeff::jeff_capnp::scf_op::Which::For(region) => region
                    .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?,
                _ => {
                    return Err(conversion_error(
                        op.semantic_name(),
                        "for payload has a different raw SCF union",
                    ));
                }
            };
            build_region(
                ctx,
                region,
                raw_region,
                import,
                regions[0],
                format!("{context} for body"),
            )?;
        }
        JeffOpPayload::While { before, after } => {
            let raw_while = match scf
                .which()
                .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?
            {
                jeff::jeff_capnp::scf_op::Which::While(while_op) => while_op,
                _ => {
                    return Err(conversion_error(
                        op.semantic_name(),
                        "while payload has a different raw SCF union",
                    ));
                }
            };
            build_region(
                ctx,
                before,
                raw_while
                    .get_before()
                    .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?,
                import,
                regions[0],
                format!("{context} while before"),
            )?;
            build_region(
                ctx,
                after,
                raw_while
                    .get_after()
                    .map_err(|error| conversion_error(op.semantic_name(), error.to_string()))?,
                import,
                regions[1],
                format!("{context} while after"),
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn pliron_type(ctx: &Context, ty: &JeffType) -> JeffResult<TypeHandle> {
    let ty = match ty {
        JeffType::Qubit => QubitType::get(ctx).into(),
        JeffType::Qureg { length } => {
            QuregType::get(ctx, length.unwrap_or(0), length.is_none()).into()
        }
        JeffType::Int { bits } => IntType::get(ctx, *bits).into(),
        JeffType::IntArray { bits, length } => {
            IntArrayType::get(ctx, *bits, length.unwrap_or(0), length.is_none()).into()
        }
        JeffType::Float { precision } => FloatType::get(ctx, precision.bits()).into(),
        JeffType::FloatArray { precision, length } => {
            FloatArrayType::get(ctx, precision.bits(), length.unwrap_or(0), length.is_none()).into()
        }
    };
    Ok(ty)
}

fn set_attr<T: Attribute>(operation: Ptr<Operation>, ctx: &Context, key: &str, value: T) {
    set_attr_object(operation, ctx, key, value.into());
}

fn set_attr_object(operation: Ptr<Operation>, ctx: &Context, key: &str, value: AttrObj) {
    operation.deref_mut(ctx).attributes.0.insert(
        Identifier::try_from(key).expect("JEFF attribute keys are valid identifiers"),
        value,
    );
}

fn set_block_attribute<T: Attribute>(block: Ptr<BasicBlock>, ctx: &Context, key: &str, value: T) {
    block.deref_mut(ctx).attributes.set(
        Identifier::try_from(key).expect("JEFF attribute keys are valid identifiers"),
        value,
    );
}

fn integer_attr(ctx: &Context, width: u32, value: u64) -> IntegerAttr {
    IntegerAttr::new(
        IntegerType::get(ctx, width, Signedness::Unsigned),
        APInt::from_u64(value, bw(width as usize)),
    )
}

fn set_integer(operation: Ptr<Operation>, ctx: &Context, key: &str, width: u32, value: u64) {
    set_attr(operation, ctx, key, integer_attr(ctx, width, value));
}

fn integer_vector(ctx: &Context, values: &[usize], width: u32) -> VecAttr {
    VecAttr::new(
        values
            .iter()
            .map(|value| AttrObj::from(integer_attr(ctx, width, *value as u64)))
            .collect(),
    )
}

fn raw_string_table(raw_module: jeff::jeff_capnp::module::Reader<'_>) -> JeffResult<VecAttr> {
    let strings = raw_module
        .get_strings()
        .map_err(|error| conversion_error("module string table", error.to_string()))?;
    let mut entries = Vec::with_capacity(strings.len() as usize);
    for value in strings.iter() {
        let value = value
            .map_err(|error| conversion_error("module string table", error.to_string()))?
            .to_str()
            .map_err(|error| conversion_error("module string table", error.to_string()))?;
        entries.push(AttrObj::from(StringAttr::new(value.to_string())));
    }
    Ok(VecAttr::new(entries))
}

fn raw_values_metadata_attr(
    ctx: &Context,
    raw_module: jeff::jeff_capnp::module::Reader<'_>,
    values: capnp::struct_list::Reader<'_, jeff::jeff_capnp::value::Owned>,
) -> JeffResult<VecAttr> {
    let strings = raw_module
        .get_strings()
        .map_err(|error| conversion_error("module string table", error.to_string()))?;
    let entries = values
        .iter()
        .map(|value| {
            let metadata = value
                .get_metadata()
                .map_err(|error| conversion_error("value metadata", error.to_string()))?;
            raw_metadata_attr(ctx, strings, metadata).map(AttrObj::from)
        })
        .collect::<JeffResult<Vec<_>>>()?;
    Ok(VecAttr::new(entries))
}

fn raw_metadata_attr(
    ctx: &Context,
    strings: capnp::text_list::Reader<'_>,
    metadata: capnp::struct_list::Reader<'_, jeff::jeff_capnp::meta::Owned>,
) -> JeffResult<VecAttr> {
    let mut rows = Vec::with_capacity(metadata.len() as usize);
    for (index, entry) in metadata.iter().enumerate() {
        let name_index = entry.get_name();
        strings
            .get(u32::from(name_index))
            .map_err(|error| {
                conversion_error(format!("metadata entry {index}"), error.to_string())
            })?
            .to_str()
            .map_err(|error| {
                conversion_error(format!("metadata entry {index}"), error.to_string())
            })?;
        let pointer = snapshot_any_pointer(entry.get_value()).map_err(|error| {
            conversion_error(format!("metadata entry {index}"), error.to_string())
        })?;
        rows.push(AttrObj::from(VecAttr::new(vec![
            AttrObj::from(integer_attr(ctx, 16, u64::from(name_index))),
            AttrObj::from(StringAttr::new(hex_encode(&pointer))),
        ])));
    }
    Ok(VecAttr::new(rows))
}

fn snapshot_any_pointer(pointer: capnp::any_pointer::Reader<'_>) -> Result<Vec<u8>, capnp::Error> {
    let mut message = capnp::message::Builder::new_default();
    message.set_root_canonical::<capnp::any_pointer::Owned>(pointer)?;
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message)?;
    Ok(bytes)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}
