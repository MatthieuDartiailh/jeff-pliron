use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use pliron::{
    attribute::Attribute,
    basic_block::BasicBlock,
    builtin::{
        attributes::{
            BoolAttr, FPDoubleAttr, FPSingleAttr, IntegerAttr, StringAttr, TypeAttr, VecAttr,
        },
        ops::ModuleOp,
        type_interfaces::FunctionTypeInterface,
        types::FunctionType,
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::{Operation, verify_operation},
    r#type::{TypeHandle, Typed},
    value::Value,
};

use crate::{
    error::{JeffPlironError, JeffResult},
    pliron_ops::{
        ATTR_ARRAY_ZERO_PRECISION, ATTR_ARRAY_ZERO_WIDTH, ATTR_CONSTANT, ATTR_CUSTOM_NAME,
        ATTR_CUSTOM_NAME_INDEX, ATTR_CUSTOM_PARAMS, ATTR_CUSTOM_QUBITS, ATTR_DECL_INPUT_METADATA,
        ATTR_DECL_OUTPUT_METADATA, ATTR_FUNCTION_ID, ATTR_FUNCTION_NAME, ATTR_FUNCTION_NAME_INDEX,
        ATTR_FUNCTION_TARGET, ATTR_FUNCTION_TYPE, ATTR_GATE_ADJOINT, ATTR_GATE_CONTROL_QUBITS,
        ATTR_GATE_POWER, ATTR_INPUT_IDS, ATTR_METADATA, ATTR_MODULE_ENTRYPOINT,
        ATTR_MODULE_STRINGS, ATTR_MODULE_TOOL, ATTR_MODULE_TOOL_VERSION, ATTR_MODULE_VERSION_MAJOR,
        ATTR_MODULE_VERSION_MINOR, ATTR_MODULE_VERSION_PATCH, ATTR_OUTPUT_IDS, ATTR_PPR_PAULIS,
        ATTR_REGION_SOURCE_IDS, ATTR_REGION_TARGET_IDS, ATTR_SWITCH_BRANCHES, ATTR_SWITCH_DEFAULT,
        ATTR_VALUE_METADATA, ATTR_VALUE_TYPES, FuncDeclOp, FuncDefOp, YieldOp,
    },
    types::{FloatArrayType, FloatType, IntArrayType, IntType, QubitType, QuregType},
};

/// Serialize a verified JEFF-dialect Pliron module as JEFF 0.3.x bytes.
pub fn serialize_pliron_to_bytes(ctx: &Context, module: &ModuleOp) -> JeffResult<Vec<u8>> {
    verify_operation(module.get_operation(), ctx)
        .map_err(|error| JeffPlironError::PlironVerificationFailed(error.to_string()))?;
    let plan = ExportPlan::new(ctx, module)?;
    let mut message = capnp::message::Builder::new_default();
    let root = message.init_root::<jeff::jeff_capnp::module::Builder>();
    plan.write_module(ctx, root)?;
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message)
        .map_err(|error| JeffPlironError::SerializationFailed(error.to_string()))?;
    jeff::Jeff::read(bytes.as_slice())
        .map_err(|error| JeffPlironError::SerializationFailed(error.to_string()))?;
    crate::deserialization::deserialize_from_bytes(&bytes).map_err(|error| {
        JeffPlironError::SerializationFailed(format!(
            "exported JEFF failed raw-schema validation: {error}"
        ))
    })?;
    Ok(bytes)
}

/// Serialize a verified JEFF-dialect Pliron module to a JEFF binary file.
pub fn serialize_pliron_to_file(
    ctx: &Context,
    module: &ModuleOp,
    path: impl AsRef<Path>,
) -> JeffResult<()> {
    let bytes = serialize_pliron_to_bytes(ctx, module)?;
    let path = path.as_ref();
    fs::write(path, bytes).map_err(|error| JeffPlironError::WriteFileFailed {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })
}

fn export_error(context: impl Into<String>, reason: impl Into<String>) -> JeffPlironError {
    JeffPlironError::PlironConversionFailed {
        context: context.into(),
        reason: reason.into(),
    }
}

#[derive(Clone)]
struct ExportPlan<'a> {
    module: &'a ModuleOp,
    strings: Vec<String>,
    string_lookup: HashMap<String, u16>,
    functions: Vec<FunctionPlan>,
    version: (u32, u32, u32),
    entrypoint: Option<u32>,
    tool: Option<String>,
    tool_version: Option<String>,
}

impl<'a> ExportPlan<'a> {
    fn new(ctx: &Context, module: &'a ModuleOp) -> JeffResult<Self> {
        let module_op = module.get_operation();
        let mut strings = module
            .get_operation()
            .deref(ctx)
            .attributes
            .get::<VecAttr>(&key(ATTR_MODULE_STRINGS)?)
            .map(string_list_from_attr)
            .transpose()?
            .unwrap_or_default();
        let mut string_lookup = index_strings(&strings)?;
        let block = module
            .get_operation()
            .deref(ctx)
            .get_region(0)
            .deref(ctx)
            .get_head()
            .ok_or_else(|| export_error("module", "JEFF module has no body block"))?;
        let operations: Vec<_> = block.iter(ctx).collect();
        let mut functions = Vec::with_capacity(operations.len());
        for (position, operation) in operations.into_iter().enumerate() {
            let function =
                FunctionPlan::new(ctx, operation, position, &mut strings, &mut string_lookup)?;
            functions.push(function);
        }
        let version = (
            optional_u64(module_op, ctx, ATTR_MODULE_VERSION_MAJOR, 32)?.unwrap_or(0) as u32,
            optional_u64(module_op, ctx, ATTR_MODULE_VERSION_MINOR, 32)?.unwrap_or(3) as u32,
            optional_u64(module_op, ctx, ATTR_MODULE_VERSION_PATCH, 32)?.unwrap_or(1) as u32,
        );
        if version.0 != 0 || version.1 != 3 {
            return Err(export_error(
                "module version",
                format!(
                    "{}.{}.{} is outside the supported 0.3.x line",
                    version.0, version.1, version.2
                ),
            ));
        }
        let entrypoint =
            optional_u64(module_op, ctx, ATTR_MODULE_ENTRYPOINT, 16)?.map(|value| value as u32);
        if let Some(entrypoint) = entrypoint
            && entrypoint as usize >= functions.len()
        {
            return Err(export_error(
                "module entrypoint",
                format!(
                    "{entrypoint} is outside the module's {} functions",
                    functions.len()
                ),
            ));
        }
        let tool = optional_string(module_op, ctx, ATTR_MODULE_TOOL)?;
        let tool_version = optional_string(module_op, ctx, ATTR_MODULE_TOOL_VERSION)?;
        validate_function_calls(ctx, &functions)?;

        Ok(Self {
            module,
            strings,
            string_lookup,
            functions,
            version,
            entrypoint,
            tool,
            tool_version,
        })
    }

    fn write_module(
        &self,
        ctx: &Context,
        mut raw: jeff::jeff_capnp::module::Builder<'_>,
    ) -> JeffResult<()> {
        raw.set_version(self.version.0);
        raw.set_version_minor(self.version.1);
        raw.set_version_patch(self.version.2);
        raw.set_entrypoint(self.entrypoint.unwrap_or(0) as u16);
        if let Some(tool) = &self.tool {
            raw.set_tool(tool);
        }
        if let Some(tool_version) = &self.tool_version {
            raw.set_tool_version(tool_version);
        }
        let mut strings = raw.reborrow().init_strings(self.strings.len() as u32);
        for (index, value) in self.strings.iter().enumerate() {
            strings.set(index as u32, value);
        }
        write_metadata(
            ctx,
            raw.reborrow()
                .init_metadata(metadata_len(self.module.get_operation(), ctx)? as u32),
            self.module.get_operation(),
        )?;
        let mut functions = raw.reborrow().init_functions(self.functions.len() as u32);
        for (index, function) in self.functions.iter().enumerate() {
            function.write(
                ctx,
                functions.reborrow().get(index as u32),
                &self.string_lookup,
            )?;
        }
        Ok(())
    }
}

#[derive(Clone)]
struct FunctionPlan {
    operation: Ptr<Operation>,
    id: u32,
    name_index: u16,
    is_definition: bool,
    value_types: Vec<TypeHandle>,
    value_ids: HashMap<Value, u32>,
    body: Option<RegionPlan>,
    argument_types: Vec<TypeHandle>,
    result_types: Vec<TypeHandle>,
}

impl FunctionPlan {
    fn new(
        ctx: &Context,
        operation: Ptr<Operation>,
        position: usize,
        strings: &mut Vec<String>,
        lookup: &mut HashMap<String, u16>,
    ) -> JeffResult<Self> {
        let is_definition = Operation::is_op::<FuncDefOp>(operation, ctx);
        let is_declaration = Operation::is_op::<FuncDeclOp>(operation, ctx);
        if !is_definition && !is_declaration {
            return Err(JeffPlironError::UnsupportedPlironForJeff(format!(
                "module operation {position} is {}; expected jeff.func_decl or jeff.func_def",
                Operation::get_opid(operation, ctx)
            )));
        }
        let id = u64_attr(operation, ctx, ATTR_FUNCTION_ID, 16)? as u32;
        if id as usize != position {
            return Err(export_error(
                "function ordering",
                format!("function ID {id} does not match module position {position}"),
            ));
        }
        let name = string_attr(operation, ctx, ATTR_FUNCTION_NAME)?;
        let explicit_name_index = optional_u64(operation, ctx, ATTR_FUNCTION_NAME_INDEX, 16)?;
        let name_index = match explicit_name_index {
            Some(index) => validate_string_index(index, strings, &name, "function name")?,
            None => intern_string(strings, lookup, &name)?,
        };
        let signature = type_attr(operation, ctx, ATTR_FUNCTION_TYPE)?;
        let signature_handle = signature.deref(ctx);
        let signature = signature_handle
            .downcast_ref::<FunctionType>()
            .ok_or_else(|| {
                export_error(
                    "function",
                    "function type attribute is not builtin.function",
                )
            })?;
        let argument_types = signature.arg_types();
        let result_types = signature.res_types();

        let mut planner = ValuePlanner::new(ctx, operation, is_definition)?;
        let body = if is_definition {
            let region = operation.deref(ctx).get_region(0);
            Some(RegionPlan::new(
                ctx,
                region,
                operation,
                &mut planner,
                strings,
                lookup,
                "function body".to_string(),
            )?)
        } else {
            None
        };
        for (index, ty) in argument_types.iter().enumerate() {
            if let Some(body) = &body {
                let id = body.sources.get(index).copied().ok_or_else(|| {
                    export_error(
                        "function signature",
                        format!("function argument {index} has no source value"),
                    )
                })?;
                planner.set_type(id, *ty)?;
            }
        }
        for (index, ty) in result_types.iter().enumerate() {
            if let Some(body) = &body {
                let id = body.targets.get(index).copied().ok_or_else(|| {
                    export_error(
                        "function signature",
                        format!("function result {index} has no target value"),
                    )
                })?;
                planner.set_type(id, *ty)?;
            }
        }
        let (value_types, value_ids) = planner.finish()?;

        Ok(Self {
            operation,
            id,
            name_index,
            is_definition,
            value_types,
            value_ids,
            body,
            argument_types,
            result_types,
        })
    }

    fn write(
        &self,
        ctx: &Context,
        mut raw: jeff::jeff_capnp::function::Builder<'_>,
        strings: &HashMap<String, u16>,
    ) -> JeffResult<()> {
        raw.set_name(self.name_index);
        write_metadata(
            ctx,
            raw.reborrow()
                .init_metadata(metadata_len(self.operation, ctx)? as u32),
            self.operation,
        )?;
        if self.is_definition {
            let mut definition = raw.init_definition();
            let mut values = definition
                .reborrow()
                .init_values(self.value_types.len() as u32);
            for (index, ty) in self.value_types.iter().enumerate() {
                let mut value = values.reborrow().get(index as u32);
                build_type(value.reborrow().init_type(), *ty, ctx)?;
                write_value_metadata_list(
                    ctx,
                    value
                        .reborrow()
                        .init_metadata(value_metadata_len(self.operation, ctx, index)?),
                    self.operation,
                    index,
                )?;
            }
            let body = self
                .body
                .as_ref()
                .ok_or_else(|| export_error("function", "definition has no region plan"))?;
            body.write(
                ctx,
                definition.init_body(),
                &self.value_ids,
                strings,
                self.id,
            )?;
        } else {
            let mut declaration = raw.init_declaration();
            let mut inputs = declaration
                .reborrow()
                .init_inputs(self.argument_types.len() as u32);
            for (index, ty) in self.argument_types.iter().enumerate() {
                let mut value = inputs.reborrow().get(index as u32);
                build_type(value.reborrow().init_type(), *ty, ctx)?;
                write_decl_value_metadata_list(
                    ctx,
                    value.reborrow().init_metadata(decl_value_metadata_len(
                        self.operation,
                        ctx,
                        true,
                        index,
                    )?),
                    self.operation,
                    true,
                    index,
                )?;
            }
            let mut outputs = declaration
                .reborrow()
                .init_outputs(self.result_types.len() as u32);
            for (index, ty) in self.result_types.iter().enumerate() {
                let mut value = outputs.reborrow().get(index as u32);
                build_type(value.reborrow().init_type(), *ty, ctx)?;
                write_decl_value_metadata_list(
                    ctx,
                    value.reborrow().init_metadata(decl_value_metadata_len(
                        self.operation,
                        ctx,
                        false,
                        index,
                    )?),
                    self.operation,
                    false,
                    index,
                )?;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
struct RegionPlan {
    sources: Vec<u32>,
    targets: Vec<u32>,
    operations: Vec<OperationPlan>,
    block: Ptr<BasicBlock>,
}

impl RegionPlan {
    fn new(
        ctx: &Context,
        region: Ptr<pliron::region::Region>,
        function: Ptr<Operation>,
        planner: &mut ValuePlanner,
        strings: &mut Vec<String>,
        lookup: &mut HashMap<String, u16>,
        context: String,
    ) -> JeffResult<Self> {
        let mut blocks = region.deref(ctx).iter(ctx);
        let block = blocks
            .next()
            .ok_or_else(|| export_error(context.clone(), "JEFF region has no block"))?;
        if blocks.next().is_some() {
            return Err(export_error(
                context,
                "JEFF region has more than one Pliron block",
            ));
        }
        let source_values: Vec<_> = block.deref(ctx).arguments().collect();
        let sources = plan_ids(
            block
                .deref(ctx)
                .attributes
                .get::<VecAttr>(&key(ATTR_REGION_SOURCE_IDS)?),
            &source_values,
            planner,
            "region sources",
        )?;
        let tail = block
            .deref(ctx)
            .get_tail()
            .ok_or_else(|| export_error(context.clone(), "JEFF region has no terminator"))?;
        if !Operation::is_op::<YieldOp>(tail, ctx) {
            return Err(export_error(
                context,
                "JEFF region does not end in jeff.yield",
            ));
        }
        let target_values: Vec<_> = tail.deref(ctx).operands().collect();
        let targets = plan_ids(
            block
                .deref(ctx)
                .attributes
                .get::<VecAttr>(&key(ATTR_REGION_TARGET_IDS)?),
            &target_values,
            planner,
            "region targets",
        )?;

        let operations = block
            .iter(ctx)
            .filter(|operation| !Operation::is_op::<YieldOp>(*operation, ctx))
            .map(|operation| {
                OperationPlan::new(ctx, operation, function, planner, strings, lookup, &context)
            })
            .collect::<JeffResult<Vec<_>>>()?;
        Ok(Self {
            sources,
            targets,
            operations,
            block,
        })
    }

    fn write(
        &self,
        ctx: &Context,
        mut raw: jeff::jeff_capnp::region::Builder<'_>,
        ids: &HashMap<Value, u32>,
        strings: &HashMap<String, u16>,
        function_id: u32,
    ) -> JeffResult<()> {
        let mut sources = raw.reborrow().init_sources(self.sources.len() as u32);
        for (index, id) in self.sources.iter().enumerate() {
            sources.set(index as u32, *id);
        }
        let mut targets = raw.reborrow().init_targets(self.targets.len() as u32);
        for (index, id) in self.targets.iter().enumerate() {
            targets.set(index as u32, *id);
        }
        write_block_metadata(
            ctx,
            raw.reborrow()
                .init_metadata(metadata_len_block(self.block, ctx)? as u32),
            self.block,
        )?;
        let mut operations = raw.reborrow().init_operations(self.operations.len() as u32);
        for (index, operation) in self.operations.iter().enumerate() {
            operation.write(
                ctx,
                operations.reborrow().get(index as u32),
                ids,
                strings,
                function_id,
            )?;
        }
        Ok(())
    }
}

struct ValuePlanner<'a> {
    ctx: &'a Context,
    types: Vec<Option<TypeHandle>>,
    values: HashMap<Value, u32>,
    id_values: HashMap<u32, Value>,
}

impl<'a> ValuePlanner<'a> {
    fn new(ctx: &'a Context, function: Ptr<Operation>, is_definition: bool) -> JeffResult<Self> {
        let types = if is_definition {
            if let Some(values) = function
                .deref(ctx)
                .attributes
                .get::<VecAttr>(&key(ATTR_VALUE_TYPES)?)
            {
                values
                    .0
                    .iter()
                    .map(|value| {
                        value
                            .downcast_ref::<TypeAttr>()
                            .map(|attr| TypeHandle::from(attr.clone()))
                            .ok_or_else(|| {
                                export_error("value table", "value type is not a TypeAttr")
                            })
                    })
                    .collect::<JeffResult<Vec<_>>>()?
                    .into_iter()
                    .map(Some)
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        Ok(Self {
            ctx,
            types,
            values: HashMap::new(),
            id_values: HashMap::new(),
        })
    }

    fn assign(&mut self, value: Value, requested: Option<u32>) -> JeffResult<u32> {
        if let Some(existing) = self.values.get(&value) {
            if requested.is_some_and(|id| id != *existing) {
                return Err(export_error(
                    "value IDs",
                    format!(
                        "SSA value maps to both JEFF IDs {} and {}",
                        existing,
                        requested.expect("checked")
                    ),
                ));
            }
            return Ok(*existing);
        }
        let id = requested.unwrap_or_else(|| {
            let used: HashSet<_> = self.values.values().copied().collect();
            let mut id = 0;
            while used.contains(&id) {
                id += 1;
            }
            id
        });
        if let Some(existing) = self.id_values.get(&id)
            && *existing != value
        {
            return Err(export_error(
                "value IDs",
                format!("JEFF value ID {id} is assigned to two different Pliron values"),
            ));
        }
        self.set_type(id, value.get_type(self.ctx))?;
        self.values.insert(value, id);
        self.id_values.insert(id, value);
        Ok(id)
    }

    fn set_type(&mut self, id: u32, ty: TypeHandle) -> JeffResult<()> {
        if id as usize >= self.types.len() {
            self.types.resize(id as usize + 1, None);
        }
        if let Some(existing) = self.types[id as usize]
            && existing != ty
        {
            return Err(export_error(
                "value IDs",
                format!("JEFF value ID {id} has conflicting Pliron types"),
            ));
        }
        self.types[id as usize] = Some(ty);
        Ok(())
    }

    fn finish(self) -> JeffResult<(Vec<TypeHandle>, HashMap<Value, u32>)> {
        let types = self
            .types
            .into_iter()
            .enumerate()
            .map(|(index, ty)| {
                ty.ok_or_else(|| {
                    export_error(
                        "value table",
                        format!("JEFF value ID {index} has no Pliron type"),
                    )
                })
            })
            .collect::<JeffResult<Vec<_>>>()?;
        Ok((types, self.values))
    }
}

fn plan_ids(
    attr: Option<&VecAttr>,
    values: &[Value],
    planner: &mut ValuePlanner<'_>,
    context: &str,
) -> JeffResult<Vec<u32>> {
    let explicit = attr
        .map(|ids| {
            ids.0
                .iter()
                .map(|id| {
                    id.downcast_ref::<IntegerAttr>()
                        .map(|id| {
                            let value = id.value().to_u64();
                            u32::try_from(value).map_err(|_| {
                                export_error(context, format!("value ID {value} exceeds u32"))
                            })
                        })
                        .ok_or_else(|| export_error(context, "value ID is not IntegerAttr"))
                        .and_then(|value| value)
                })
                .collect::<JeffResult<Vec<_>>>()
        })
        .transpose()?;
    if let Some(explicit) = &explicit
        && explicit.len() != values.len()
    {
        return Err(export_error(
            context,
            format!(
                "explicit ID count {} does not match SSA count {}",
                explicit.len(),
                values.len()
            ),
        ));
    }
    values
        .iter()
        .enumerate()
        .map(|(index, value)| planner.assign(*value, explicit.as_ref().map(|ids| ids[index])))
        .collect()
}

fn canonical_operation_kind(operation: Ptr<Operation>, ctx: &Context) -> JeffResult<String> {
    let name = Operation::get_opid(operation, ctx).to_string();
    if name.starts_with("jeff.") && name != "jeff.yield" {
        return Ok(name);
    }
    Err(export_error(
        "operation",
        format!("unsupported Pliron operation {name}"),
    ))
}

fn validate_scf_signature(
    ctx: &Context,
    operation: Ptr<Operation>,
    kind: &str,
    regions: &[RegionPlan],
) -> JeffResult<()> {
    let inputs: Vec<_> = operation.deref(ctx).operand_types(ctx).collect();
    let outputs: Vec<_> = operation.deref(ctx).result_types().collect();
    let region_signature = |region: &RegionPlan| -> (Vec<TypeHandle>, Vec<TypeHandle>) {
        let block = region.block.deref(ctx);
        let sources = block.arguments().map(|value| value.get_type(ctx)).collect();
        let yield_op = block
            .get_tail()
            .expect("RegionPlan requires a terminator")
            .deref(ctx);
        let targets = yield_op.operand_types(ctx).collect();
        (sources, targets)
    };

    match kind {
        "jeff.scf_switch" => {
            for region in regions {
                let (sources, targets) = region_signature(region);
                if sources != inputs[1..] || targets != outputs {
                    return Err(export_error(
                        "switch",
                        "branch signature does not match selector operation inputs/outputs",
                    ));
                }
            }
        }
        "jeff.scf_for" => {
            let [region] = regions else {
                return Err(export_error(
                    "for",
                    "for operation needs exactly one region",
                ));
            };
            let mut expected_sources = vec![
                inputs
                    .first()
                    .copied()
                    .ok_or_else(|| export_error("for", "for operation has no start input"))?,
            ];
            expected_sources.extend_from_slice(inputs.get(3..).unwrap_or_default());
            let (sources, targets) = region_signature(region);
            if sources != expected_sources || targets != outputs {
                return Err(export_error(
                    "for",
                    "body signature does not match for-loop state",
                ));
            }
        }
        "jeff.scf_while" => {
            let [before, after] = regions else {
                return Err(export_error(
                    "while",
                    "while operation needs before and after regions",
                ));
            };
            let (before_sources, before_targets) = region_signature(before);
            let (after_sources, after_targets) = region_signature(after);
            let condition = before_targets
                .first()
                .copied()
                .map(|ty| match ty.deref(ctx).downcast_ref::<IntType>() {
                    Some(ty) => ty.bits == 1,
                    None => false,
                })
                .unwrap_or(false);
            if before_sources != inputs
                || !condition
                || before_targets[1..] != outputs
                || after_sources != outputs
                || after_targets != inputs
            {
                return Err(export_error(
                    "while",
                    "before/after region signatures do not match loop inputs/outputs",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_function_calls(ctx: &Context, functions: &[FunctionPlan]) -> JeffResult<()> {
    fn visit_region(
        ctx: &Context,
        functions: &[FunctionPlan],
        region: &RegionPlan,
    ) -> JeffResult<()> {
        for operation in &region.operations {
            if operation.kind == "jeff.func_call" {
                let target_id =
                    u64_attr(operation.operation, ctx, ATTR_FUNCTION_TARGET, 16)? as usize;
                let target = functions.get(target_id).ok_or_else(|| {
                    export_error(
                        "function call",
                        format!("target {target_id} is outside the function table"),
                    )
                })?;
                let input_types: Vec<_> =
                    operation.operation.deref(ctx).operand_types(ctx).collect();
                let output_types: Vec<_> = operation.operation.deref(ctx).result_types().collect();
                if input_types != target.argument_types || output_types != target.result_types {
                    return Err(export_error(
                        "function call",
                        format!("call to function {target_id} has an incompatible signature"),
                    ));
                }
            }
            for nested in &operation.regions {
                visit_region(ctx, functions, nested)?;
            }
        }
        Ok(())
    }
    for function in functions {
        if let Some(body) = &function.body {
            visit_region(ctx, functions, body)?;
        }
    }
    Ok(())
}

fn build_type(
    mut raw: jeff::jeff_capnp::type_::Builder<'_>,
    ty: TypeHandle,
    ctx: &Context,
) -> JeffResult<()> {
    let ty = ty.deref(ctx);
    if ty.is::<QubitType>() {
        raw.set_qubit(());
    } else if let Some(ty) = ty.downcast_ref::<QuregType>() {
        let mut qureg = raw.init_qureg();
        if ty.is_dynamic {
            qureg.set_dynamic(());
        } else {
            qureg.set_static(ty.length);
        }
    } else if let Some(ty) = ty.downcast_ref::<IntType>() {
        raw.set_int(ty.bits);
    } else if let Some(ty) = ty.downcast_ref::<IntArrayType>() {
        let mut array = raw.init_int_array();
        array.set_bitwidth(ty.bits);
        let mut length = array.init_length();
        if ty.is_dynamic {
            length.set_dynamic(());
        } else {
            length.set_static(ty.length);
        }
    } else if let Some(ty) = ty.downcast_ref::<FloatType>() {
        raw.set_float(match ty.bits {
            32 => jeff::jeff_capnp::FloatPrecision::Float32,
            64 => jeff::jeff_capnp::FloatPrecision::Float64,
            bits => {
                return Err(export_error(
                    "type",
                    format!("unsupported float width {bits}"),
                ));
            }
        });
    } else if let Some(ty) = ty.downcast_ref::<FloatArrayType>() {
        let mut array = raw.init_float_array();
        array.set_precision(match ty.bits {
            32 => jeff::jeff_capnp::FloatPrecision::Float32,
            64 => jeff::jeff_capnp::FloatPrecision::Float64,
            bits => {
                return Err(export_error(
                    "type",
                    format!("unsupported float width {bits}"),
                ));
            }
        });
        let mut length = array.init_length();
        if ty.is_dynamic {
            length.set_dynamic(());
        } else {
            length.set_static(ty.length);
        }
    } else {
        return Err(export_error(
            "type",
            format!("unsupported Pliron type {}", ty.disp(ctx)),
        ));
    }
    Ok(())
}

fn key(value: &str) -> JeffResult<pliron::identifier::Identifier> {
    pliron::identifier::Identifier::try_from(value)
        .map_err(|error| export_error("attribute key", error.to_string()))
}

fn get_attr<T: Attribute + Clone>(
    operation: Ptr<Operation>,
    ctx: &Context,
    name: &str,
) -> JeffResult<Option<T>> {
    let operation = operation.deref(ctx);
    Ok(operation.attributes.get::<T>(&key(name)?).cloned())
}

fn string_attr(operation: Ptr<Operation>, ctx: &Context, name: &str) -> JeffResult<String> {
    get_attr::<StringAttr>(operation, ctx, name)?
        .map(|value| value.as_str().to_string())
        .ok_or_else(|| export_error("operation attribute", format!("missing StringAttr {name}")))
}

fn optional_string(
    operation: Ptr<Operation>,
    ctx: &Context,
    name: &str,
) -> JeffResult<Option<String>> {
    Ok(get_attr::<StringAttr>(operation, ctx, name)?.map(|value| value.as_str().to_string()))
}

fn u64_attr(operation: Ptr<Operation>, ctx: &Context, name: &str, width: u32) -> JeffResult<u64> {
    optional_u64(operation, ctx, name, width)?
        .ok_or_else(|| export_error("operation attribute", format!("missing IntegerAttr {name}")))
}

fn optional_u64(
    operation: Ptr<Operation>,
    ctx: &Context,
    name: &str,
    width: u32,
) -> JeffResult<Option<u64>> {
    let Some(value) = get_attr::<IntegerAttr>(operation, ctx, name)? else {
        return Ok(None);
    };
    if value.get_type().deref(ctx).width() != width {
        return Err(export_error(
            "operation attribute",
            format!("{name} has the wrong integer width"),
        ));
    }
    Ok(Some(value.value().to_u64()))
}

fn type_attr(operation: Ptr<Operation>, ctx: &Context, name: &str) -> JeffResult<TypeHandle> {
    get_attr::<TypeAttr>(operation, ctx, name)?
        .map(TypeHandle::from)
        .ok_or_else(|| export_error("operation attribute", format!("missing TypeAttr {name}")))
}

fn index_strings(strings: &[String]) -> JeffResult<HashMap<String, u16>> {
    let mut lookup = HashMap::new();
    for (index, value) in strings.iter().enumerate() {
        let index = u16::try_from(index)
            .map_err(|_| export_error("string table", "string table exceeds u16 indices"))?;
        lookup.entry(value.clone()).or_insert(index);
    }
    Ok(lookup)
}

fn string_list_from_attr(attr: &VecAttr) -> JeffResult<Vec<String>> {
    attr.0
        .iter()
        .map(|value| {
            value
                .downcast_ref::<StringAttr>()
                .map(|value| value.as_str().to_string())
                .ok_or_else(|| export_error("string table", "entry is not StringAttr"))
        })
        .collect()
}

fn validate_string_index(
    index: u64,
    strings: &[String],
    expected: &str,
    context: &str,
) -> JeffResult<u16> {
    let index =
        u16::try_from(index).map_err(|_| export_error(context, "string index exceeds u16"))?;
    if strings.get(index as usize).map(String::as_str) != Some(expected) {
        return Err(export_error(
            context,
            format!("string index {index} does not contain {expected:?}"),
        ));
    }
    Ok(index)
}

fn intern_string(
    strings: &mut Vec<String>,
    lookup: &mut HashMap<String, u16>,
    value: &str,
) -> JeffResult<u16> {
    if let Some(index) = lookup.get(value) {
        return Ok(*index);
    }
    let index = u16::try_from(strings.len())
        .map_err(|_| export_error("string table", "new string index exceeds u16"))?;
    strings.push(value.to_string());
    lookup.insert(value.to_string(), index);
    Ok(index)
}

fn metadata_len(operation: Ptr<Operation>, ctx: &Context) -> JeffResult<usize> {
    Ok(get_attr::<VecAttr>(operation, ctx, ATTR_METADATA)?.map_or(0, |value| value.0.len()))
}

fn metadata_len_block(block: Ptr<BasicBlock>, ctx: &Context) -> JeffResult<usize> {
    let block = block.deref(ctx);
    let Some(metadata) = block.attributes.get::<VecAttr>(&key(ATTR_METADATA)?) else {
        return Ok(0);
    };
    Ok(metadata.0.len())
}

fn value_metadata_len(
    operation: Ptr<Operation>,
    ctx: &Context,
    value_index: usize,
) -> JeffResult<u32> {
    let Some(values) = get_attr::<VecAttr>(operation, ctx, ATTR_VALUE_METADATA)? else {
        return Ok(0);
    };
    if value_index >= values.0.len() {
        return Ok(0);
    }
    let metadata = values.0[value_index]
        .downcast_ref::<VecAttr>()
        .ok_or_else(|| export_error("value metadata", "value metadata row is not VecAttr"))?;
    u32::try_from(metadata.0.len())
        .map_err(|_| export_error("value metadata", "metadata count exceeds u32"))
}

fn decl_value_metadata_len(
    operation: Ptr<Operation>,
    ctx: &Context,
    inputs: bool,
    value_index: usize,
) -> JeffResult<u32> {
    let name = if inputs {
        ATTR_DECL_INPUT_METADATA
    } else {
        ATTR_DECL_OUTPUT_METADATA
    };
    let Some(values) = get_attr::<VecAttr>(operation, ctx, name)? else {
        return Ok(0);
    };
    if value_index >= values.0.len() {
        return Ok(0);
    }
    let metadata = values.0[value_index]
        .downcast_ref::<VecAttr>()
        .ok_or_else(|| {
            export_error(
                "declaration value metadata",
                "value metadata row is not VecAttr",
            )
        })?;
    u32::try_from(metadata.0.len())
        .map_err(|_| export_error("declaration value metadata", "metadata count exceeds u32"))
}

fn write_metadata(
    ctx: &Context,
    list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    operation: Ptr<Operation>,
) -> JeffResult<()> {
    let metadata = get_attr::<VecAttr>(operation, ctx, ATTR_METADATA)?;
    match metadata {
        Some(metadata) => write_metadata_attr(list, &metadata.0),
        None => write_metadata_attr(list, &[]),
    }
}

fn write_block_metadata(
    ctx: &Context,
    list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    block: Ptr<BasicBlock>,
) -> JeffResult<()> {
    let block = block.deref(ctx);
    match block.attributes.get::<VecAttr>(&key(ATTR_METADATA)?) {
        Some(metadata) => write_metadata_attr(list, &metadata.0),
        None => write_metadata_attr(list, &[]),
    }
}

fn write_value_metadata_list(
    ctx: &Context,
    mut list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    function: Ptr<Operation>,
    value_index: usize,
) -> JeffResult<()> {
    let Some(values) = get_attr::<VecAttr>(function, ctx, ATTR_VALUE_METADATA)? else {
        if list.is_empty() {
            return Ok(());
        }
        return Err(export_error(
            "value metadata",
            "value metadata attribute is missing",
        ));
    };
    let metadata = values
        .0
        .get(value_index)
        .and_then(|value| value.downcast_ref::<VecAttr>());
    let Some(metadata) = metadata else {
        return write_metadata_attr(list, &[]);
    };
    let _ = list.reborrow();
    write_metadata_attr(list, &metadata.0)
}

fn write_decl_value_metadata_list(
    ctx: &Context,
    list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    function: Ptr<Operation>,
    inputs: bool,
    value_index: usize,
) -> JeffResult<()> {
    let name = if inputs {
        ATTR_DECL_INPUT_METADATA
    } else {
        ATTR_DECL_OUTPUT_METADATA
    };
    let Some(values) = get_attr::<VecAttr>(function, ctx, name)? else {
        if list.is_empty() {
            return Ok(());
        }
        return Err(export_error(
            "declaration metadata",
            format!("missing {name}"),
        ));
    };
    let metadata = values
        .0
        .get(value_index)
        .and_then(|value| value.downcast_ref::<VecAttr>());
    let Some(metadata) = metadata else {
        return write_metadata_attr(list, &[]);
    };
    write_metadata_attr(list, &metadata.0)
}

fn write_metadata_attr(
    mut list: capnp::struct_list::Builder<'_, jeff::jeff_capnp::meta::Owned>,
    entries: &[pliron::attribute::AttrObj],
) -> JeffResult<()> {
    if list.len() as usize != entries.len() {
        return Err(export_error(
            "metadata",
            "metadata allocation does not match encoded entries",
        ));
    }
    for (index, entry) in entries.iter().enumerate() {
        let row = entry
            .downcast_ref::<VecAttr>()
            .ok_or_else(|| export_error("metadata", "metadata entry is not VecAttr"))?;
        if row.0.len() != 2 {
            return Err(export_error(
                "metadata",
                "metadata entry must contain name index and payload snapshot",
            ));
        }
        let name = row.0[0]
            .downcast_ref::<IntegerAttr>()
            .ok_or_else(|| export_error("metadata", "metadata name index is not IntegerAttr"))?;
        let snapshot = row.0[1]
            .downcast_ref::<StringAttr>()
            .ok_or_else(|| export_error("metadata", "metadata payload is not StringAttr"))?;
        let name = u16::try_from(name.value().to_u64())
            .map_err(|_| export_error("metadata", "metadata name index exceeds u16"))?;
        let bytes = hex_decode(snapshot.as_str())?;
        let mut slice = bytes.as_slice();
        let message = capnp::serialize::read_message_from_flat_slice(
            &mut slice,
            capnp::message::ReaderOptions::new(),
        )
        .map_err(|error| export_error("metadata payload", error.to_string()))?;
        if !slice.is_empty() {
            return Err(export_error(
                "metadata payload",
                "payload snapshot has trailing bytes",
            ));
        }
        let root = message
            .get_root::<capnp::any_pointer::Reader<'_>>()
            .map_err(|error| export_error("metadata payload", error.to_string()))?;
        let mut raw = list.reborrow().get(index as u32);
        raw.set_name(name);
        raw.init_value()
            .set_as(root)
            .map_err(|error| export_error("metadata payload", error.to_string()))?;
    }
    Ok(())
}

fn hex_decode(value: &str) -> JeffResult<Vec<u8>> {
    if !value.len().is_multiple_of(2) {
        return Err(export_error("metadata payload", "odd-length payload hex"));
    }
    (0..value.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&value[index..index + 2], 16)
                .map_err(|_| export_error("metadata payload", "invalid payload hex"))
        })
        .collect()
}

fn write_instruction(
    ctx: &Context,
    instruction: jeff::jeff_capnp::op::instruction::Builder<'_>,
    plan: &OperationPlan,
    ids: &HashMap<Value, u32>,
    strings: &HashMap<String, u16>,
    function_id: u32,
) -> JeffResult<()> {
    match plan.kind.as_str() {
        "jeff.qubit_alloc"
        | "jeff.qubit_free"
        | "jeff.qubit_free_zero"
        | "jeff.qubit_measure"
        | "jeff.qubit_measure_nd"
        | "jeff.qubit_reset"
        | "jeff.gphase"
        | "jeff.i"
        | "jeff.x"
        | "jeff.y"
        | "jeff.z"
        | "jeff.s"
        | "jeff.t"
        | "jeff.r1"
        | "jeff.rx"
        | "jeff.ry"
        | "jeff.rz"
        | "jeff.h"
        | "jeff.u"
        | "jeff.swap"
        | "jeff.ppr"
        | "jeff.custom" => {
            let mut qubit = instruction.init_qubit();
            match plan.kind.as_str() {
                "jeff.qubit_alloc" => qubit.set_alloc(()),
                "jeff.qubit_free" => qubit.set_free(()),
                "jeff.qubit_free_zero" => qubit.set_free_zero(()),
                "jeff.qubit_measure" => qubit.set_measure(()),
                "jeff.qubit_measure_nd" => qubit.set_measure_nd(()),
                "jeff.qubit_reset" => qubit.set_reset(()),
                _ => write_gate(ctx, qubit.init_gate(), plan, strings)?,
            }
        }
        name if name.starts_with("jeff.qureg_") => {
            let mut op = instruction.init_qureg();
            match plan.kind.as_str() {
                "jeff.qureg_alloc" => op.set_alloc(()),
                "jeff.qureg_free" => op.set_free(()),
                "jeff.qureg_free_zero" => op.set_free_zero(()),
                "jeff.qureg_extract_index" => op.set_extract_index(()),
                "jeff.qureg_insert_index" => op.set_insert_index(()),
                "jeff.qureg_extract_slice" => op.set_extract_slice(()),
                "jeff.qureg_insert_slice" => op.set_insert_slice(()),
                "jeff.qureg_length" => op.set_length(()),
                "jeff.qureg_split" => op.set_split(()),
                "jeff.qureg_join" => op.set_join(()),
                "jeff.qureg_create" => op.set_create(()),
                _ => {
                    return Err(export_error(
                        "operation",
                        format!("unknown qureg op {name}"),
                    ));
                }
            }
        }
        name if name.starts_with("jeff.int_array_") => {
            write_int_array_instruction(instruction.init_int_array(), ctx, plan)?
        }
        name if name.starts_with("jeff.float_array_") => {
            write_float_array_instruction(instruction.init_float_array(), ctx, plan)?
        }
        name if name.starts_with("jeff.int_") => {
            write_int_instruction(instruction.init_int(), ctx, plan)?
        }
        name if name.starts_with("jeff.float_") => {
            write_float_instruction(instruction.init_float(), ctx, plan)?
        }
        "jeff.scf_switch" => {
            let mut switch = instruction.init_scf().init_switch();
            let branch_count =
                u32::try_from(u64_attr(plan.operation, ctx, ATTR_SWITCH_BRANCHES, 32)?)
                    .map_err(|_| export_error("switch", "branch count exceeds u32"))?;
            if branch_count as usize > plan.regions.len() {
                return Err(export_error(
                    "switch",
                    "branch count exceeds Pliron regions",
                ));
            }
            let mut raw_branches = switch.reborrow().init_branches(branch_count);
            for (index, region) in plan.regions[..branch_count as usize].iter().enumerate() {
                region.write(
                    ctx,
                    raw_branches.reborrow().get(index as u32),
                    ids,
                    strings,
                    function_id,
                )?;
            }
            let has_default = bool_attr(plan.operation, ctx, ATTR_SWITCH_DEFAULT)?;
            if has_default {
                let region = plan.regions.get(branch_count as usize).ok_or_else(|| {
                    export_error("switch", "default branch attribute has no Pliron region")
                })?;
                region.write(ctx, switch.init_default(), ids, strings, function_id)?;
            }
        }
        "jeff.scf_for" => {
            let region = plan
                .regions
                .first()
                .ok_or_else(|| export_error("for", "JEFF for has no body region"))?;
            region.write(
                ctx,
                instruction.init_scf().init_for(),
                ids,
                strings,
                function_id,
            )?;
        }
        "jeff.scf_while" => {
            let mut while_op = instruction.init_scf().init_while();
            if plan.regions.len() != 2 {
                return Err(export_error("while", "JEFF while needs two regions"));
            }
            plan.regions[0].write(
                ctx,
                while_op.reborrow().init_before(),
                ids,
                strings,
                function_id,
            )?;
            plan.regions[1].write(ctx, while_op.init_after(), ids, strings, function_id)?;
        }
        "jeff.func_call" => {
            let target = u64_attr(plan.operation, ctx, ATTR_FUNCTION_TARGET, 16)?;
            instruction.init_func().set_func_call(
                u16::try_from(target)
                    .map_err(|_| export_error("function call", "target exceeds u16"))?,
            );
        }
        _ => {
            return Err(JeffPlironError::UnsupportedPlironForJeff(format!(
                "operation {} cannot be exported to JEFF",
                plan.kind
            )));
        }
    }
    Ok(())
}

fn write_gate(
    ctx: &Context,
    mut gate: jeff::jeff_capnp::qubit_gate::Builder<'_>,
    plan: &OperationPlan,
    strings: &HashMap<String, u16>,
) -> JeffResult<()> {
    gate.set_control_qubits(u64_attr(plan.operation, ctx, ATTR_GATE_CONTROL_QUBITS, 8)? as u8);
    gate.set_adjoint(bool_attr(plan.operation, ctx, ATTR_GATE_ADJOINT)?);
    gate.set_power(u64_attr(plan.operation, ctx, ATTR_GATE_POWER, 8)? as u8);
    match plan.kind.as_str() {
        "jeff.custom" => {
            let name = string_attr(plan.operation, ctx, ATTR_CUSTOM_NAME)?;
            let index = plan
                .custom_name_index
                .or_else(|| strings.get(&name).copied())
                .ok_or_else(|| {
                    export_error(
                        "custom gate",
                        format!("missing string table entry {name:?}"),
                    )
                })?;
            let mut custom = gate.init_custom();
            custom.set_name(index);
            custom.set_num_qubits(u64_attr(plan.operation, ctx, ATTR_CUSTOM_QUBITS, 8)? as u8);
            custom.set_num_params(u64_attr(plan.operation, ctx, ATTR_CUSTOM_PARAMS, 8)? as u8);
        }
        "jeff.ppr" => {
            let value = string_attr(plan.operation, ctx, ATTR_PPR_PAULIS)?;
            let mut paulis = gate
                .init_ppr()
                .init_pauli_string(value.chars().count() as u32);
            for (index, value) in value.chars().enumerate() {
                paulis.set(
                    index as u32,
                    match value {
                        'I' => jeff::jeff_capnp::Pauli::I,
                        'X' => jeff::jeff_capnp::Pauli::X,
                        'Y' => jeff::jeff_capnp::Pauli::Y,
                        'Z' => jeff::jeff_capnp::Pauli::Z,
                        _ => return Err(export_error("PPR", "invalid Pauli operator")),
                    },
                );
            }
        }
        name => gate.set_well_known(match name {
            "jeff.gphase" => jeff::jeff_capnp::WellKnownGate::Gphase,
            "jeff.i" => jeff::jeff_capnp::WellKnownGate::I,
            "jeff.x" => jeff::jeff_capnp::WellKnownGate::X,
            "jeff.y" => jeff::jeff_capnp::WellKnownGate::Y,
            "jeff.z" => jeff::jeff_capnp::WellKnownGate::Z,
            "jeff.s" => jeff::jeff_capnp::WellKnownGate::S,
            "jeff.t" => jeff::jeff_capnp::WellKnownGate::T,
            "jeff.r1" => jeff::jeff_capnp::WellKnownGate::R1,
            "jeff.rx" => jeff::jeff_capnp::WellKnownGate::Rx,
            "jeff.ry" => jeff::jeff_capnp::WellKnownGate::Ry,
            "jeff.rz" => jeff::jeff_capnp::WellKnownGate::Rz,
            "jeff.h" => jeff::jeff_capnp::WellKnownGate::H,
            "jeff.u" => jeff::jeff_capnp::WellKnownGate::U,
            "jeff.swap" => jeff::jeff_capnp::WellKnownGate::Swap,
            _ => {
                return Err(export_error(
                    "gate",
                    format!("unknown well-known gate {name}"),
                ));
            }
        }),
    }
    Ok(())
}

fn bool_attr(operation: Ptr<Operation>, ctx: &Context, name: &str) -> JeffResult<bool> {
    get_attr::<BoolAttr>(operation, ctx, name)?
        .map(|value| bool::from(value.clone()))
        .ok_or_else(|| export_error("operation attribute", format!("missing BoolAttr {name}")))
}

fn integer_constant_attr(operation: Ptr<Operation>, ctx: &Context) -> JeffResult<(u32, u64)> {
    let value = get_attr::<IntegerAttr>(operation, ctx, ATTR_CONSTANT)?
        .ok_or_else(|| export_error("integer constant", "missing IntegerAttr payload"))?;
    Ok((value.get_type().deref(ctx).width(), value.value().to_u64()))
}

fn write_int_instruction(
    mut raw: jeff::jeff_capnp::int_op::Builder<'_>,
    ctx: &Context,
    plan: &OperationPlan,
) -> JeffResult<()> {
    match plan.kind.as_str() {
        "jeff.int_const" => {
            let (width, value) = integer_constant_attr(plan.operation, ctx)?;
            match width {
                1 => raw.set_const1(value != 0),
                8 => raw.set_const8(value as u8),
                16 => raw.set_const16(value as u16),
                32 => raw.set_const32(value as u32),
                64 => raw.set_const64(value),
                _ => return Err(export_error("integer constant", "invalid width")),
            }
        }
        "jeff.int_add" => raw.set_add(()),
        "jeff.int_sub" => raw.set_sub(()),
        "jeff.int_mul" => raw.set_mul(()),
        "jeff.int_divs" => raw.set_div_s(()),
        "jeff.int_divu" => raw.set_div_u(()),
        "jeff.int_pow" => raw.set_pow(()),
        "jeff.int_not" => raw.set_not(()),
        "jeff.int_mins" => raw.set_min_s(()),
        "jeff.int_minu" => raw.set_min_u(()),
        "jeff.int_maxs" => raw.set_max_s(()),
        "jeff.int_maxu" => raw.set_max_u(()),
        "jeff.int_eq" => raw.set_eq(()),
        "jeff.int_lts" => raw.set_lt_s(()),
        "jeff.int_ltes" => raw.set_lte_s(()),
        "jeff.int_ltu" => raw.set_lt_u(()),
        "jeff.int_lteu" => raw.set_lte_u(()),
        "jeff.int_abs" => raw.set_abs(()),
        "jeff.int_rems" => raw.set_rem_s(()),
        "jeff.int_remu" => raw.set_rem_u(()),
        "jeff.int_shl" => raw.set_shl(()),
        "jeff.int_shr" => raw.set_shr(()),
        "jeff.int_exts" => raw.set_ext_s(()),
        "jeff.int_extu" => raw.set_ext_u(()),
        "jeff.int_trunc" => raw.set_trunc(()),
        "jeff.int_tofloats" => raw.set_to_float_s(()),
        "jeff.int_tofloatu" => raw.set_to_float_u(()),
        "jeff.int_bitand" => raw.set_and(()),
        "jeff.int_bitor" => raw.set_or(()),
        "jeff.int_bitxor" => raw.set_xor(()),
        "jeff.int_select" => raw.set_select(()),
        name => {
            return Err(export_error(
                "integer operation",
                format!("unknown op {name}"),
            ));
        }
    }
    Ok(())
}

fn write_float_instruction(
    mut raw: jeff::jeff_capnp::float_op::Builder<'_>,
    ctx: &Context,
    plan: &OperationPlan,
) -> JeffResult<()> {
    match plan.kind.as_str() {
        "jeff.float_const" => {
            let operation = plan.operation.deref(ctx);
            let attr = operation
                .attributes
                .0
                .get(&key(ATTR_CONSTANT)?)
                .ok_or_else(|| export_error("float constant", "missing payload"))?;
            if let Some(value) = attr.downcast_ref::<FPSingleAttr>() {
                raw.set_const32(f32::from(value.clone()));
            } else if let Some(value) = attr.downcast_ref::<FPDoubleAttr>() {
                raw.set_const64(f64::from(value.clone()));
            } else {
                return Err(export_error(
                    "float constant",
                    "payload is neither FP32 nor FP64",
                ));
            }
        }
        "jeff.float_add" => raw.set_add(()),
        "jeff.float_sub" => raw.set_sub(()),
        "jeff.float_mul" => raw.set_mul(()),
        "jeff.float_div" => raw.set_div(()),
        "jeff.float_pow" => raw.set_pow(()),
        "jeff.float_eq" => raw.set_eq(()),
        "jeff.float_lt" => raw.set_lt(()),
        "jeff.float_lte" => raw.set_lte(()),
        "jeff.float_sqrt" => raw.set_sqrt(()),
        "jeff.float_abs" => raw.set_abs(()),
        "jeff.float_ceil" => raw.set_ceil(()),
        "jeff.float_floor" => raw.set_floor(()),
        "jeff.float_is_nan" => raw.set_is_nan(()),
        "jeff.float_is_inf" => raw.set_is_inf(()),
        "jeff.float_exp" => raw.set_exp(()),
        "jeff.float_log" => raw.set_log(()),
        "jeff.float_sin" => raw.set_sin(()),
        "jeff.float_cos" => raw.set_cos(()),
        "jeff.float_tan" => raw.set_tan(()),
        "jeff.float_asin" => raw.set_asin(()),
        "jeff.float_acos" => raw.set_acos(()),
        "jeff.float_atan" => raw.set_atan(()),
        "jeff.float_atan2" => raw.set_atan2(()),
        "jeff.float_sinh" => raw.set_sinh(()),
        "jeff.float_cosh" => raw.set_cosh(()),
        "jeff.float_tanh" => raw.set_tanh(()),
        "jeff.float_asinh" => raw.set_asinh(()),
        "jeff.float_acosh" => raw.set_acosh(()),
        "jeff.float_atanh" => raw.set_atanh(()),
        "jeff.float_max" => raw.set_max(()),
        "jeff.float_min" => raw.set_min(()),
        "jeff.float_select" => raw.set_select(()),
        "jeff.float_ext" => raw.set_ext(()),
        "jeff.float_trunc" => raw.set_trunc(()),
        "jeff.float_to_sint" => raw.set_to_s_int(()),
        "jeff.float_to_uint" => raw.set_to_u_int(()),
        name => {
            return Err(export_error(
                "float operation",
                format!("unknown op {name}"),
            ));
        }
    }
    Ok(())
}

fn write_int_array_instruction(
    mut raw: jeff::jeff_capnp::int_array_op::Builder<'_>,
    ctx: &Context,
    plan: &OperationPlan,
) -> JeffResult<()> {
    match plan.kind.as_str() {
        "jeff.int_array_const" => {
            let values = get_attr::<VecAttr>(plan.operation, ctx, ATTR_CONSTANT)?
                .ok_or_else(|| export_error("integer array constant", "missing VecAttr payload"))?;
            let result_type = plan.operation.deref(ctx).get_type(0);
            let bits = result_type
                .deref(ctx)
                .downcast_ref::<IntArrayType>()
                .ok_or_else(|| export_error("integer array constant", "result is not int array"))?
                .bits;
            match bits {
                1 => {
                    let mut list = raw.init_const1(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        list.set(index as u32, integer_value(value.as_ref(), ctx, 1)? != 0);
                    }
                }
                8 => {
                    let mut list = raw.init_const8(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        list.set(index as u32, integer_value(value.as_ref(), ctx, 8)? as u8);
                    }
                }
                16 => {
                    let mut list = raw.init_const16(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        list.set(index as u32, integer_value(value.as_ref(), ctx, 16)? as u16);
                    }
                }
                32 => {
                    let mut list = raw.init_const32(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        list.set(index as u32, integer_value(value.as_ref(), ctx, 32)? as u32);
                    }
                }
                64 => {
                    let mut list = raw.init_const64(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        list.set(index as u32, integer_value(value.as_ref(), ctx, 64)?);
                    }
                }
                _ => return Err(export_error("integer array constant", "invalid width")),
            }
        }
        "jeff.int_array_zero" => {
            raw.set_zero(u64_attr(plan.operation, ctx, ATTR_ARRAY_ZERO_WIDTH, 8)? as u8)
        }
        "jeff.int_array_get_index" => raw.set_get_index(()),
        "jeff.int_array_set_index" => raw.set_set_index(()),
        "jeff.int_array_length" => raw.set_length(()),
        "jeff.int_array_create" => raw.set_create(()),
        name => {
            return Err(export_error(
                "integer array operation",
                format!("unknown op {name}"),
            ));
        }
    }
    Ok(())
}

fn write_float_array_instruction(
    mut raw: jeff::jeff_capnp::float_array_op::Builder<'_>,
    ctx: &Context,
    plan: &OperationPlan,
) -> JeffResult<()> {
    match plan.kind.as_str() {
        "jeff.float_array_const" => {
            let values = get_attr::<VecAttr>(plan.operation, ctx, ATTR_CONSTANT)?
                .ok_or_else(|| export_error("float array constant", "missing VecAttr payload"))?;
            let result_type = plan.operation.deref(ctx).get_type(0);
            let bits = result_type
                .deref(ctx)
                .downcast_ref::<FloatArrayType>()
                .ok_or_else(|| export_error("float array constant", "result is not float array"))?
                .bits;
            match bits {
                32 => {
                    let mut list = raw.init_const32(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        let value = value
                            .downcast_ref::<FPSingleAttr>()
                            .ok_or_else(|| export_error("float array constant", "expected FP32"))?;
                        list.set(index as u32, f32::from(value.clone()));
                    }
                }
                64 => {
                    let mut list = raw.init_const64(values.0.len() as u32);
                    for (index, value) in values.0.iter().enumerate() {
                        let value = value
                            .downcast_ref::<FPDoubleAttr>()
                            .ok_or_else(|| export_error("float array constant", "expected FP64"))?;
                        list.set(index as u32, f64::from(value.clone()));
                    }
                }
                _ => return Err(export_error("float array constant", "invalid precision")),
            }
        }
        "jeff.float_array_zero" => {
            raw.set_zero(
                match u64_attr(plan.operation, ctx, ATTR_ARRAY_ZERO_PRECISION, 8)? {
                    32 => jeff::jeff_capnp::FloatPrecision::Float32,
                    64 => jeff::jeff_capnp::FloatPrecision::Float64,
                    _ => return Err(export_error("float array zero", "invalid precision")),
                },
            );
        }
        "jeff.float_array_get_index" => raw.set_get_index(()),
        "jeff.float_array_set_index" => raw.set_set_index(()),
        "jeff.float_array_length" => raw.set_length(()),
        "jeff.float_array_create" => raw.set_create(()),
        name => {
            return Err(export_error(
                "float array operation",
                format!("unknown op {name}"),
            ));
        }
    }
    Ok(())
}

fn integer_value(attr: &dyn Attribute, ctx: &Context, width: u32) -> JeffResult<u64> {
    let value = attr
        .downcast_ref::<IntegerAttr>()
        .ok_or_else(|| export_error("array constant", "element is not IntegerAttr"))?;
    if value.get_type().deref(ctx).width() != width {
        return Err(export_error(
            "array constant",
            format!(
                "element width {} does not match expected {width}",
                value.get_type().deref(ctx).width()
            ),
        ));
    }
    Ok(value.value().to_u64())
}

#[derive(Clone)]
struct OperationPlan {
    operation: Ptr<Operation>,
    kind: String,
    inputs: Vec<u32>,
    outputs: Vec<u32>,
    regions: Vec<RegionPlan>,
    custom_name_index: Option<u16>,
}

impl OperationPlan {
    fn new(
        ctx: &Context,
        operation: Ptr<Operation>,
        function: Ptr<Operation>,
        planner: &mut ValuePlanner,
        strings: &mut Vec<String>,
        lookup: &mut HashMap<String, u16>,
        context: &str,
    ) -> JeffResult<Self> {
        let kind = canonical_operation_kind(operation, ctx)?;
        let operands: Vec<_> = operation.deref(ctx).operands().collect();
        let results: Vec<_> = operation.deref(ctx).results().collect();
        let inputs = plan_ids(
            operation
                .deref(ctx)
                .attributes
                .get::<VecAttr>(&key(ATTR_INPUT_IDS)?),
            &operands,
            planner,
            "operation inputs",
        )?;
        let outputs = plan_ids(
            operation
                .deref(ctx)
                .attributes
                .get::<VecAttr>(&key(ATTR_OUTPUT_IDS)?),
            &results,
            planner,
            "operation outputs",
        )?;
        let custom_name_index = if kind == "jeff.custom" {
            let name = string_attr(operation, ctx, ATTR_CUSTOM_NAME)?;
            match optional_u64(operation, ctx, ATTR_CUSTOM_NAME_INDEX, 16)? {
                Some(index) => Some(validate_string_index(index, strings, &name, "custom gate")?),
                None => Some(intern_string(strings, lookup, &name)?),
            }
        } else {
            None
        };

        let regions = operation
            .deref(ctx)
            .regions()
            .enumerate()
            .map(|(index, region)| {
                RegionPlan::new(
                    ctx,
                    region,
                    function,
                    planner,
                    strings,
                    lookup,
                    format!("{context} operation {} region {index}", kind),
                )
            })
            .collect::<JeffResult<Vec<_>>>()?;
        validate_scf_signature(ctx, operation, &kind, &regions)?;
        Ok(Self {
            operation,
            kind,
            inputs,
            outputs,
            regions,
            custom_name_index,
        })
    }

    fn write(
        &self,
        ctx: &Context,
        mut raw: jeff::jeff_capnp::op::Builder<'_>,
        ids: &HashMap<Value, u32>,
        strings: &HashMap<String, u16>,
        function_id: u32,
    ) -> JeffResult<()> {
        let mut inputs = raw.reborrow().init_inputs(self.inputs.len() as u32);
        for (index, id) in self.inputs.iter().enumerate() {
            inputs.set(index as u32, *id);
        }
        let mut outputs = raw.reborrow().init_outputs(self.outputs.len() as u32);
        for (index, id) in self.outputs.iter().enumerate() {
            outputs.set(index as u32, *id);
        }
        write_metadata(
            ctx,
            raw.reborrow()
                .init_metadata(metadata_len(self.operation, ctx)? as u32),
            self.operation,
        )?;
        write_instruction(ctx, raw.init_instruction(), self, ids, strings, function_id)
    }
}
