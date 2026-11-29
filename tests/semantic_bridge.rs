use jeff::reader::ReadJeff;
use jeff::types::{FloatPrecision as JeffFloatPrecision, Type as JeffTypeFromCrate};
use jeff_pliron::{
    FloatPrecision, GateMetadata, JeffFloatArrayConstant, JeffFloatConstant, JeffFunction,
    JeffFunctionKind, JeffIntegerArrayConstant, JeffIntegerConstant, JeffMeta, JeffMetaPayload,
    JeffMetaValue, JeffModule, JeffOp, JeffOpKind, JeffOpPayload, JeffPlironError, JeffRegion,
    JeffType, JeffValue, JeffValueTable, StringTable,
};
use std::fs;

fn normalize_metadata(metadata: &[JeffMeta]) -> Vec<(String, String)> {
    let mut entries: Vec<_> = metadata
        .iter()
        .map(|meta| (meta.name.clone(), meta.value.clone()))
        .collect();
    entries.sort();
    entries
}

fn assert_metadata_equal(left: &[JeffMeta], right: &[JeffMeta], context: &str) {
    if left.is_empty() {
        return;
    }
    assert_eq!(
        normalize_metadata(left),
        normalize_metadata(right),
        "metadata mismatch at {context}"
    );
}

fn assert_typed_metadata_optional(
    left: &[JeffMetaPayload],
    right: &[JeffMetaPayload],
    context: &str,
) {
    if !left.is_empty() {
        assert_eq!(left, right, "typed metadata mismatch at {context}");
    }
}

fn assert_value_equal(left: &JeffValue, right: &JeffValue, context: &str) {
    assert_eq!(left.ty, right.ty, "value type mismatch at {context}");
    if left.name.is_some() && right.name.is_some() {
        assert_eq!(left.name, right.name, "value name mismatch at {context}");
    }
    assert_eq!(left.index, right.index, "value index mismatch at {context}");
    assert_eq!(
        left.metadata, right.metadata,
        "value metadata mismatch at {context}"
    );
    assert_typed_metadata_optional(&left.metadata_payload, &right.metadata_payload, context);
}

fn assert_payload_equal(left: &JeffOpPayload, right: &JeffOpPayload, context: &str) {
    match (left, right) {
        (
            JeffOpPayload::Switch {
                branches: left_branches,
                default_branch: left_default,
            },
            JeffOpPayload::Switch {
                branches: right_branches,
                default_branch: right_default,
            },
        ) => {
            assert_eq!(
                left_branches.len(),
                right_branches.len(),
                "SCF branch count mismatch at {context}"
            );
            for (left_branch, right_branch) in left_branches.iter().zip(right_branches) {
                assert_region_payload_equal(left_branch, right_branch, context);
            }
            if let (Some(left), Some(right)) = (left_default, right_default) {
                assert_region_payload_equal(left, right, context);
            }
        }
        (JeffOpPayload::For { region: left }, JeffOpPayload::For { region: right }) => {
            assert_region_payload_equal(left, right, context)
        }
        (
            JeffOpPayload::While {
                before: left_before,
                after: left_after,
            },
            JeffOpPayload::While {
                before: right_before,
                after: right_after,
            },
        ) => {
            assert_region_payload_equal(left_before, right_before, context);
            assert_region_payload_equal(left_after, right_after, context);
        }
        (JeffOpPayload::None, JeffOpPayload::Gate(_))
        | (JeffOpPayload::Gate(_), JeffOpPayload::None) => {}
        _ => assert_eq!(left, right, "op payload mismatch at {context}"),
    }
}

fn assert_region_payload_equal(left: &JeffRegion, right: &JeffRegion, context: &str) {
    assert_eq!(
        left.sources, right.sources,
        "SCF source mismatch at {context}"
    );
    assert_eq!(
        left.targets, right.targets,
        "SCF target mismatch at {context}"
    );
    assert_eq!(
        left.ops.len(),
        right.ops.len(),
        "SCF operation count mismatch at {context}"
    );
    for (left_op, right_op) in left.ops.iter().zip(&right.ops) {
        assert_op_equal(left_op, right_op, context);
    }
}

fn assert_op_equal(left: &JeffOp, right: &JeffOp, context: &str) {
    let equivalent_kind = left.kind == right.kind
        || matches!(
            (left.kind, right.kind),
            (JeffOpKind::FloatCmp, JeffOpKind::FloatEq)
                | (JeffOpKind::FloatEq, JeffOpKind::FloatCmp)
        );
    assert!(equivalent_kind, "op kind mismatch at {context}");
    if left.name.is_some() && right.name.is_some() {
        assert_eq!(left.name, right.name, "op name mismatch at {context}");
    }
    assert_eq!(
        left.input_ids, right.input_ids,
        "op input ID mismatch at {context}"
    );
    assert_eq!(
        left.output_ids, right.output_ids,
        "op output ID mismatch at {context}"
    );
    assert_payload_equal(&left.payload, &right.payload, context);
    assert_typed_metadata_optional(&left.metadata_payload, &right.metadata_payload, context);
    assert_eq!(
        left.inputs.len(),
        right.inputs.len(),
        "op input count mismatch at {context}"
    );
    assert_eq!(
        left.outputs.len(),
        right.outputs.len(),
        "op output count mismatch at {context}"
    );

    for (idx, (left_value, right_value)) in left.inputs.iter().zip(&right.inputs).enumerate() {
        assert_value_equal(left_value, right_value, &format!("{context} input[{idx}]"));
    }
    for (idx, (left_value, right_value)) in left.outputs.iter().zip(&right.outputs).enumerate() {
        assert_value_equal(left_value, right_value, &format!("{context} output[{idx}]"));
    }
    assert_metadata_equal(&left.metadata, &right.metadata, context);
}

fn assert_region_equal(left: &JeffRegion, right: &JeffRegion, context: &str) {
    if left.name.is_some() && right.name.is_some() {
        assert_eq!(left.name, right.name, "region name mismatch at {context}");
    }
    if !left.sources.is_empty() {
        assert_eq!(
            left.sources, right.sources,
            "region source mismatch at {context}"
        );
    }
    if !left.targets.is_empty() {
        assert_eq!(
            left.targets, right.targets,
            "region target mismatch at {context}"
        );
    }
    assert_typed_metadata_optional(&left.metadata_payload, &right.metadata_payload, context);
    assert_eq!(
        left.ops.len(),
        right.ops.len(),
        "region op count mismatch at {context}"
    );
    for (idx, (left_op, right_op)) in left.ops.iter().zip(&right.ops).enumerate() {
        assert_op_equal(left_op, right_op, &format!("{context} op[{idx}]"));
    }
    assert_metadata_equal(&left.metadata, &right.metadata, context);
}

fn assert_function_equal(left: &JeffFunction, right: &JeffFunction, context: &str) {
    assert_eq!(left.name, right.name, "function name mismatch at {context}");
    let left_kind = left.kind.unwrap_or(if left.regions.is_empty() {
        JeffFunctionKind::Declaration
    } else {
        JeffFunctionKind::Definition
    });
    let right_kind = right.kind.unwrap_or(if right.regions.is_empty() {
        JeffFunctionKind::Declaration
    } else {
        JeffFunctionKind::Definition
    });
    assert_eq!(left_kind, right_kind, "function kind mismatch at {context}");
    assert_typed_metadata_optional(&left.metadata_payload, &right.metadata_payload, context);
    assert_eq!(
        left.values.entries.len(),
        right.values.entries.len(),
        "function value table size mismatch at {context}"
    );
    for (idx, (left_value, right_value)) in left
        .values
        .entries
        .iter()
        .zip(&right.values.entries)
        .enumerate()
    {
        assert_value_equal(left_value, right_value, &format!("{context} value[{idx}]"));
    }
    assert_eq!(
        left.arguments.len(),
        right.arguments.len(),
        "function argument count mismatch at {context}"
    );
    assert_eq!(
        left.results.len(),
        right.results.len(),
        "function result count mismatch at {context}"
    );
    assert_eq!(
        left.regions.len(),
        right.regions.len(),
        "function region count mismatch at {context}"
    );

    for (idx, (left_arg, right_arg)) in left.arguments.iter().zip(&right.arguments).enumerate() {
        assert_value_equal(left_arg, right_arg, &format!("{context} arg[{idx}]"));
    }
    for (idx, (left_res, right_res)) in left.results.iter().zip(&right.results).enumerate() {
        assert_value_equal(left_res, right_res, &format!("{context} result[{idx}]"));
    }
    for (idx, (left_region, right_region)) in left.regions.iter().zip(&right.regions).enumerate() {
        assert_region_equal(
            left_region,
            right_region,
            &format!("{context} region[{idx}]"),
        );
    }
    assert_metadata_equal(&left.metadata, &right.metadata, context);
}

fn assert_module_equal(left: &JeffModule, right: &JeffModule, context: &str) {
    let effective_version = left.version.clone().unwrap_or(jeff::SCHEMA_VERSION);
    assert_eq!(
        effective_version,
        right.version.clone().unwrap_or(jeff::SCHEMA_VERSION),
        "module version mismatch at {context}"
    );
    let effective_entrypoint = left.entrypoint.unwrap_or(0);
    assert_eq!(
        effective_entrypoint,
        right.entrypoint.unwrap_or(0),
        "module entrypoint mismatch at {context}"
    );
    if left.tool.is_some() {
        assert_eq!(left.tool, right.tool, "module tool mismatch at {context}");
    }
    if left.tool_version.is_some() {
        assert_eq!(
            left.tool_version, right.tool_version,
            "module tool version mismatch at {context}"
        );
    }
    assert_eq!(
        left.functions.len(),
        right.functions.len(),
        "module function count mismatch at {context}"
    );
    for original in &left.strings.entries {
        assert!(
            right.strings.entries.contains(original),
            "original string {original} missing at {context}"
        );
    }
    for (idx, (left_function, right_function)) in
        left.functions.iter().zip(&right.functions).enumerate()
    {
        assert_function_equal(
            left_function,
            right_function,
            &format!("{context} function[{idx}]"),
        );
    }
    assert_typed_metadata_optional(&left.metadata_payload, &right.metadata_payload, context);
    assert_metadata_equal(&left.metadata, &right.metadata, context);
}

fn assert_string_table_equal(left: &StringTable, right: &StringTable, context: &str) {
    for original in &left.entries {
        assert!(
            right.entries.contains(original),
            "original string {original} missing at {context}"
        );
    }
}

fn round_trip_module(module: &JeffModule) -> JeffModule {
    let bytes = jeff_pliron::serialize_model_to_bytes(module).expect("module should serialize");
    jeff_pliron::deserialize_model_from_bytes(&bytes).expect("module should deserialize")
}

fn collect_canonical_values(ops: &[JeffOp]) -> JeffValueTable {
    fn collect_region(
        values: &mut std::collections::HashMap<usize, JeffValue>,
        names: &mut std::collections::HashMap<String, usize>,
        next: &mut usize,
        ops: &[JeffOp],
    ) {
        for op in ops {
            for value in op.inputs.iter().chain(&op.outputs) {
                if let Some(index) = value.index {
                    values.entry(index).or_insert_with(|| value.clone());
                    *next = (*next).max(index + 1);
                } else if let Some(name) = &value.name {
                    if let Some(&index) = names.get(name) {
                        values.entry(index).or_insert_with(|| value.clone());
                    } else {
                        let index = *next;
                        *next += 1;
                        names.insert(name.clone(), index);
                        values.insert(index, value.clone());
                    }
                }
            }
            match &op.payload {
                JeffOpPayload::Switch {
                    branches,
                    default_branch,
                } => {
                    for branch in branches {
                        collect_region(values, names, next, &branch.ops);
                    }
                    if let Some(branch) = default_branch {
                        collect_region(values, names, next, &branch.ops);
                    }
                }
                JeffOpPayload::For { region } => collect_region(values, names, next, &region.ops),
                JeffOpPayload::While { before, after } => {
                    collect_region(values, names, next, &before.ops);
                    collect_region(values, names, next, &after.ops);
                }
                _ => {}
            }
        }
    }

    let mut snapshots = std::collections::HashMap::<usize, JeffValue>::new();
    let mut names = std::collections::HashMap::<String, usize>::new();
    let mut next = 0usize;
    collect_region(&mut snapshots, &mut names, &mut next, ops);
    let mut max_index = None;
    for index in snapshots.keys().copied() {
        max_index = Some(max_index.map_or(index, |current: usize| current.max(index)));
    }
    let mut values = JeffValueTable::default();
    if let Some(max_index) = max_index {
        for index in 0..=max_index {
            if let Some(snapshot) = snapshots.get(&index) {
                let mut value = snapshot.clone();
                value.index = Some(index);
                values.push(value);
            } else {
                values.push(JeffValue::new(JeffType::Qubit).with_index(index));
            }
        }
    }
    values
}

fn build_module(name: &str, ops: Vec<JeffOp>) -> JeffModule {
    let values = collect_canonical_values(&ops);
    let mut ops = ops;
    for op in &mut ops {
        for value in op.inputs.iter_mut().chain(&mut op.outputs) {
            if value.index.is_none()
                && let Some(name) = &value.name
                && let Some(index) = values
                    .entries
                    .iter()
                    .position(|candidate| candidate.name.as_ref() == Some(name))
            {
                value.index = Some(index);
            }
        }
        op.input_ids = op.inputs.iter().filter_map(|value| value.index).collect();
        op.output_ids = op.outputs.iter().filter_map(|value| value.index).collect();
    }
    JeffModule {
        name: Some(name.to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: None,
            values,
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: None,
                sources: Vec::new(),
                targets: Vec::new(),
                ops,
                metadata: vec![
                    JeffMeta {
                        name: "zeta".to_string(),
                        value: "last".to_string(),
                    },
                    JeffMeta {
                        name: "alpha".to_string(),
                        value: "first".to_string(),
                    },
                ],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![
                JeffMeta {
                    name: "beta".to_string(),
                    value: "second".to_string(),
                },
                JeffMeta {
                    name: "alpha".to_string(),
                    value: "first".to_string(),
                },
            ],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![
            JeffMeta {
                name: "gamma".to_string(),
                value: "three".to_string(),
            },
            JeffMeta {
                name: "alpha".to_string(),
                value: "first".to_string(),
            },
        ],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    }
}

fn semantic_value(ty: JeffType, name: &str, index: usize) -> JeffValue {
    JeffValue::named(ty, name).with_index(index)
}

#[test]
fn module_round_trip_preserves_semantic_graph() {
    let mut strings = StringTable::new();
    strings.intern("alpha");
    strings.intern("beta");

    let module = JeffModule {
        name: Some("graph_module".to_string()),
        strings,
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: None,
            values: {
                let mut values = JeffValueTable::default();
                values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
                values.push(JeffValue::named(JeffType::Qubit, "q1").with_index(1));
                values.push(JeffValue::named(JeffType::Qubit, "q2").with_index(2));
                values.push(JeffValue::named(JeffType::Qubit, "q3").with_index(3));
                values
            },
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
            results: vec![JeffValue::named(JeffType::Qubit, "q1").with_index(1)],
            regions: vec![JeffRegion {
                name: None,
                sources: Vec::new(),
                targets: Vec::new(),
                ops: vec![
                    JeffOp::new(JeffOpKind::X)
                        .with_name("gate_x")
                        .with_input(JeffValue::named(JeffType::Qubit, "q0").with_index(0))
                        .with_output(JeffValue::named(JeffType::Qubit, "q1").with_index(1))
                        .with_metadata("gate.name", "x"),
                ],
                metadata: vec![JeffMeta {
                    name: "region.kind".to_string(),
                    value: "body".to_string(),
                }],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![JeffMeta {
                name: "func.kind".to_string(),
                value: "entry".to_string(),
            }],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![JeffMeta {
            name: "module.kind".to_string(),
            value: "demo".to_string(),
        }],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let roundtrip = round_trip_module(&module);
    assert_module_equal(
        &module,
        &roundtrip,
        "module_round_trip_preserves_semantic_graph",
    );
    assert_eq!(
        roundtrip.functions[0].regions[0].ops[0].metadata[0].value,
        "x"
    );
    assert_eq!(
        roundtrip.functions[0].regions[0].ops[0].inputs[0].ty,
        JeffType::Qubit
    );
    assert_eq!(
        roundtrip.functions[0].regions[0].ops[0].outputs[0].index,
        Some(1)
    );
}

#[test]
fn function_and_region_round_trip_preserve_signature_and_io() {
    let function = JeffFunction {
        name: Some("semantic_fn".to_string()),
        kind: None,
        values: {
            let mut values = JeffValueTable::default();
            values.push(JeffValue::named(JeffType::Int { bits: 32 }, "lhs").with_index(0));
            values.push(JeffValue::named(JeffType::Int { bits: 32 }, "rhs").with_index(1));
            values.push(JeffValue::named(JeffType::Int { bits: 32 }, "sum").with_index(2));
            values
        },
        arguments: vec![JeffValue::named(JeffType::Int { bits: 32 }, "lhs").with_index(0)],
        results: vec![JeffValue::named(JeffType::Int { bits: 32 }, "rhs").with_index(1)],
        regions: vec![JeffRegion {
            name: Some("body".to_string()),
            sources: Vec::new(),
            targets: Vec::new(),
            ops: vec![
                JeffOp::new(JeffOpKind::IntAdd)
                    .with_name("add")
                    .with_input(JeffValue::named(JeffType::Int { bits: 32 }, "lhs").with_index(0))
                    .with_input(JeffValue::named(JeffType::Int { bits: 32 }, "rhs").with_index(1))
                    .with_output(JeffValue::named(JeffType::Int { bits: 32 }, "sum").with_index(2)),
            ],
            metadata: vec![JeffMeta {
                name: "region.tag".to_string(),
                value: "entry".to_string(),
            }],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![JeffMeta {
            name: "fn.tag".to_string(),
            value: "semantic".to_string(),
        }],
        metadata_payload: Vec::new(),
    };

    let module = JeffModule {
        name: Some("fn_parity".to_string()),
        strings: StringTable::new(),
        functions: vec![function.clone()],
        metadata: vec![],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let roundtrip = round_trip_module(&module);
    assert_function_equal(
        &function,
        &roundtrip.functions[0],
        "function_and_region_round_trip_preserve_signature_and_io",
    );
    assert_region_equal(
        &function.regions[0],
        &roundtrip.functions[0].regions[0],
        "function_and_region_round_trip_preserve_signature_and_io",
    );
    assert_eq!(roundtrip.functions[0].arguments[0].index, Some(0));
    assert_eq!(roundtrip.functions[0].results[0].index, Some(1));
}

#[test]
fn value_index_fidelity_round_trip() {
    let module = build_module(
        "value_parity",
        vec![
            JeffOp::new(JeffOpKind::IntAdd)
                .with_name("add")
                .with_input(JeffValue::named(JeffType::Int { bits: 32 }, "lhs"))
                .with_input(JeffValue::named(JeffType::Int { bits: 32 }, "rhs"))
                .with_output(JeffValue::named(JeffType::Int { bits: 32 }, "sum")),
        ],
    );

    let roundtrip = round_trip_module(&module);
    let op = &roundtrip.functions[0].regions[0].ops[0];
    assert_eq!(op.inputs[0].index, Some(0));
    assert_eq!(op.inputs[1].index, Some(1));
    assert_eq!(op.outputs[0].index, Some(2));
}

#[test]
fn metadata_and_string_table_round_trip_preserve_semantic_payloads() {
    let mut strings = StringTable::new();
    strings.intern("gamma");
    strings.intern("alpha");

    let module = JeffModule {
        name: Some("payloads".to_string()),
        strings,
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: None,
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: Vec::new(),
                targets: Vec::new(),
                ops: vec![
                    JeffOp::new(JeffOpKind::H)
                        .with_name("h")
                        .with_metadata("gate.name", "h"),
                ],
                metadata: vec![JeffMeta {
                    name: "region.meta".to_string(),
                    value: "alpha".to_string(),
                }],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![JeffMeta {
                name: "function.meta".to_string(),
                value: "beta".to_string(),
            }],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![JeffMeta {
            name: "module.meta".to_string(),
            value: "gamma".to_string(),
        }],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let roundtrip = round_trip_module(&module);
    assert_string_table_equal(
        &module.strings,
        &roundtrip.strings,
        "metadata_and_string_table_round_trip_preserve_semantic_payloads",
    );
    assert_metadata_equal(
        &module.metadata,
        &roundtrip.metadata,
        "metadata_and_string_table_round_trip_preserve_semantic_payloads",
    );
    assert_metadata_equal(
        &module.functions[0].metadata,
        &roundtrip.functions[0].metadata,
        "metadata_and_string_table_round_trip_preserve_semantic_payloads",
    );
    assert_metadata_equal(
        &module.functions[0].regions[0].metadata,
        &roundtrip.functions[0].regions[0].metadata,
        "metadata_and_string_table_round_trip_preserve_semantic_payloads",
    );
    assert_metadata_equal(
        &module.functions[0].regions[0].ops[0].metadata,
        &roundtrip.functions[0].regions[0].ops[0].metadata,
        "metadata_and_string_table_round_trip_preserve_semantic_payloads",
    );
}

#[test]
fn parity_round_trip_covers_generator_style_families() {
    let qubit_cases = [
        JeffOp::new(JeffOpKind::QubitAlloc).with_name("alloc"),
        JeffOp::new(JeffOpKind::QubitFree)
            .with_name("free")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0)),
        JeffOp::new(JeffOpKind::QubitMeasure)
            .with_name("measure")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Int { bits: 1 }, "m0", 1)),
    ];
    let qureg_cases = [
        JeffOp::new(JeffOpKind::QuregAlloc)
            .with_name("alloc")
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "n", 0))
            .with_output(semantic_value(JeffType::Qureg { length: None }, "r0", 1)),
        JeffOp::new(JeffOpKind::QuregLength)
            .with_name("length")
            .with_input(semantic_value(JeffType::Qureg { length: None }, "r0", 0))
            .with_output(semantic_value(JeffType::Int { bits: 32 }, "len", 1)),
    ];
    let numeric_cases = [
        {
            let mut op = JeffOp::new(JeffOpKind::IntConst)
                .with_name("const8")
                .with_output(semantic_value(JeffType::Int { bits: 8 }, "c8", 0));
            op.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(42));
            op
        },
        {
            let mut op = JeffOp::new(JeffOpKind::FloatConst)
                .with_name("const64")
                .with_output(semantic_value(
                    JeffType::Float {
                        precision: FloatPrecision::Float64,
                    },
                    "c64",
                    0,
                ));
            op.payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const64(1.0f64.to_bits()));
            op
        },
        JeffOp::new(JeffOpKind::FloatAdd)
            .with_name("fadd")
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "lhs",
                0,
            ))
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "rhs",
                1,
            ))
            .with_output(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "sum",
                2,
            )),
    ];

    for (idx, op) in qubit_cases
        .iter()
        .chain(qureg_cases.iter())
        .chain(numeric_cases.iter())
        .enumerate()
    {
        let module = build_module("family_parity", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("family_case[{idx}]"));
    }
}

#[test]
fn scf_and_func_call_round_trip_parity() {
    let cases = [
        {
            let mut op = JeffOp::new(JeffOpKind::ScfSwitch)
                .with_name("switch")
                .with_input(semantic_value(JeffType::Int { bits: 1 }, "cond", 0))
                .with_output(semantic_value(JeffType::Int { bits: 32 }, "res", 1));
            op.payload = JeffOpPayload::Switch {
                branches: vec![],
                default_branch: None,
            };
            op
        },
        {
            let mut op = JeffOp::new(JeffOpKind::FuncCall)
                .with_name("call_main")
                .with_input(semantic_value(JeffType::Int { bits: 32 }, "arg", 0))
                .with_output(semantic_value(JeffType::Int { bits: 32 }, "ret", 1));
            op.payload = JeffOpPayload::FunctionCall { function_id: 0 };
            op
        },
    ];

    for (idx, op) in cases.iter().enumerate() {
        let module = build_module("scf_func_parity", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("scf_func_case[{idx}]"));
    }
}

#[test]
fn type_semantics_round_trip() {
    let qubit = JeffType::from(JeffTypeFromCrate::Qubit);
    let int = JeffType::from(JeffTypeFromCrate::Int { bits: 8 });
    let float_array = JeffType::from(JeffTypeFromCrate::FloatArray {
        precision: JeffFloatPrecision::Float64,
        length: Some(16),
    });

    assert_eq!(qubit.to_string(), "!jeff.qubit");
    assert_eq!(int.to_string(), "!jeff.int<8>");
    assert_eq!(float_array.to_string(), "!jeff.floatArray<64, static(16)>");
    assert_eq!(JeffTypeFromCrate::from(qubit), JeffTypeFromCrate::Qubit);
    assert_eq!(
        JeffTypeFromCrate::from(int),
        JeffTypeFromCrate::Int { bits: 8 }
    );
}

#[test]
fn generator_style_qubit_family_members_round_trip() {
    let qubit_cases = [
        JeffOp::new(JeffOpKind::QubitAlloc).with_name("alloc"),
        JeffOp::new(JeffOpKind::QubitFree)
            .with_name("free")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0)),
        JeffOp::new(JeffOpKind::QubitFreeZero)
            .with_name("free_zero")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0)),
        JeffOp::new(JeffOpKind::QubitMeasure)
            .with_name("measure")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Int { bits: 1 }, "m0", 1)),
        JeffOp::new(JeffOpKind::QubitMeasureNd)
            .with_name("measure_nd")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Qubit, "q1", 1))
            .with_output(semantic_value(JeffType::Int { bits: 1 }, "m0", 2)),
        JeffOp::new(JeffOpKind::QubitReset)
            .with_name("reset")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Qubit, "q1", 1)),
        JeffOp::new(JeffOpKind::X)
            .with_name("x")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Qubit, "q1", 1)),
        JeffOp::new(JeffOpKind::H)
            .with_name("h")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_output(semantic_value(JeffType::Qubit, "q1", 1)),
        JeffOp::new(JeffOpKind::GPhase)
            .with_name("gphase")
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float64,
                },
                "angle",
                0,
            ))
            .with_output(semantic_value(JeffType::Qubit, "q1", 1)),
    ];

    for (idx, op) in qubit_cases.iter().enumerate() {
        let module = build_module("qubit_family", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("qubit_case[{idx}]"));
    }
}

#[test]
fn generator_style_qureg_family_members_round_trip() {
    let qureg_cases = [
        JeffOp::new(JeffOpKind::QuregAlloc)
            .with_name("alloc")
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "n", 0))
            .with_output(semantic_value(JeffType::Qureg { length: None }, "r0", 1)),
        JeffOp::new(JeffOpKind::QuregLength)
            .with_name("length")
            .with_input(semantic_value(JeffType::Qureg { length: None }, "r0", 0))
            .with_output(semantic_value(JeffType::Int { bits: 32 }, "len", 1)),
        JeffOp::new(JeffOpKind::QuregCreate)
            .with_name("create")
            .with_input(semantic_value(JeffType::Qubit, "q0", 0))
            .with_input(semantic_value(JeffType::Qubit, "q1", 1))
            .with_output(semantic_value(JeffType::Qureg { length: Some(2) }, "r0", 2)),
        JeffOp::new(JeffOpKind::QuregSplit)
            .with_name("split")
            .with_input(semantic_value(JeffType::Qureg { length: Some(4) }, "r0", 0))
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "i", 1))
            .with_output(semantic_value(JeffType::Qureg { length: Some(2) }, "r1", 2))
            .with_output(semantic_value(JeffType::Qureg { length: Some(2) }, "r2", 3)),
        JeffOp::new(JeffOpKind::QuregJoin)
            .with_name("join")
            .with_input(semantic_value(JeffType::Qureg { length: Some(2) }, "r1", 0))
            .with_input(semantic_value(JeffType::Qureg { length: Some(2) }, "r2", 1))
            .with_output(semantic_value(JeffType::Qureg { length: Some(4) }, "r0", 2)),
    ];

    for (idx, op) in qureg_cases.iter().enumerate() {
        let module = build_module("qureg_family", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("qureg_case[{idx}]"));
    }
}

#[test]
fn generator_style_int_and_float_family_members_round_trip() {
    let int_cases = [
        {
            let mut op = JeffOp::new(JeffOpKind::IntConst)
                .with_name("const8")
                .with_output(semantic_value(JeffType::Int { bits: 8 }, "c8", 0));
            op.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(42));
            op
        },
        JeffOp::new(JeffOpKind::IntAdd)
            .with_name("add")
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "lhs", 0))
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "rhs", 1))
            .with_output(semantic_value(JeffType::Int { bits: 32 }, "sum", 2)),
        JeffOp::new(JeffOpKind::IntBitAnd)
            .with_name("and")
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "lhs", 0))
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "rhs", 1))
            .with_output(semantic_value(JeffType::Int { bits: 32 }, "mask", 2)),
        JeffOp::new(JeffOpKind::IntSelect)
            .with_name("select")
            .with_input(semantic_value(JeffType::Int { bits: 1 }, "cond", 0))
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "t", 1))
            .with_input(semantic_value(JeffType::Int { bits: 32 }, "f", 2))
            .with_output(semantic_value(JeffType::Int { bits: 32 }, "out", 3)),
    ];
    let float_cases = [
        {
            let mut op = JeffOp::new(JeffOpKind::FloatConst)
                .with_name("const64")
                .with_output(semantic_value(
                    JeffType::Float {
                        precision: FloatPrecision::Float64,
                    },
                    "c64",
                    0,
                ));
            op.payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const64(1.0f64.to_bits()));
            op
        },
        JeffOp::new(JeffOpKind::FloatAdd)
            .with_name("fadd")
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "lhs",
                0,
            ))
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "rhs",
                1,
            ))
            .with_output(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float32,
                },
                "sum",
                2,
            )),
        JeffOp::new(JeffOpKind::FloatCmp)
            .with_name("fcmp")
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float64,
                },
                "lhs",
                0,
            ))
            .with_input(semantic_value(
                JeffType::Float {
                    precision: FloatPrecision::Float64,
                },
                "rhs",
                1,
            ))
            .with_output(semantic_value(JeffType::Int { bits: 1 }, "cmp", 2)),
    ];

    for (idx, op) in int_cases.iter().chain(float_cases.iter()).enumerate() {
        let module = build_module("numeric_family", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("numeric_case[{idx}]"));
    }
}

#[test]
fn generator_style_scf_and_function_cases_round_trip() {
    let mut scf_case = JeffOp::new(JeffOpKind::ScfSwitch)
        .with_name("switch")
        .with_input(semantic_value(JeffType::Int { bits: 1 }, "cond", 0))
        .with_output(semantic_value(JeffType::Int { bits: 32 }, "res", 1));
    scf_case.payload = JeffOpPayload::Switch {
        branches: vec![],
        default_branch: None,
    };

    let mut function_case = JeffOp::new(JeffOpKind::FuncCall)
        .with_name("call_main")
        .with_input(semantic_value(JeffType::Int { bits: 32 }, "arg", 0))
        .with_output(semantic_value(JeffType::Int { bits: 32 }, "ret", 1));
    function_case.payload = JeffOpPayload::FunctionCall { function_id: 0 };

    for (idx, op) in [scf_case, function_case].iter().enumerate() {
        let module = build_module("scf_family", vec![op.clone()]);
        let roundtrip = round_trip_module(&module);
        assert_module_equal(&module, &roundtrip, &format!("scf_case[{idx}]"));
    }
}

#[test]
fn deserializer_reconstructs_missing_names_and_indices() {
    let module = JeffModule {
        name: None,
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: None,
            kind: None,
            values: {
                let mut values = JeffValueTable::default();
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
                ops: vec![
                    JeffOp::new(JeffOpKind::X)
                        .with_input(JeffValue::new(JeffType::Qubit).with_index(0))
                        .with_output(JeffValue::new(JeffType::Qubit).with_index(1)),
                ],
                metadata: vec![],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    module.validate().unwrap();
    let rebuilt = module.clone();
    assert_eq!(rebuilt.name, None);
    assert_eq!(rebuilt.functions[0].name, None);
    assert_eq!(rebuilt.functions[0].regions[0].name, None);
    assert_eq!(rebuilt.functions[0].regions[0].ops[0].name, None);
    assert_eq!(rebuilt.functions[0].arguments[0].name, None);
    assert_eq!(rebuilt.functions[0].results[0].name, None);
    assert_eq!(
        rebuilt.functions[0].regions[0].ops[0].inputs[0].index,
        Some(0)
    );
    assert_eq!(
        rebuilt.functions[0].regions[0].ops[0].outputs[0].index,
        Some(1)
    );
}

#[test]
fn value_serialization_keeps_semantics() {
    let value = JeffValue {
        ty: JeffType::Float {
            precision: FloatPrecision::Float32,
        },
        name: Some("angle".to_string()),
        index: Some(0),
        metadata: Vec::new(),
        metadata_payload: Vec::new(),
    };

    let module = JeffModule {
        name: Some("value".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: {
                let mut values = JeffValueTable::default();
                values.push(value.clone());
                values
            },
            arguments: vec![value.clone()],
            results: vec![value.clone()],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![0],
                targets: vec![0],
                ops: vec![],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(rebuilt.functions[0].values.entries[0].index, Some(0));
    assert_eq!(rebuilt.functions[0].values.entries[0].ty, value.ty);
}

#[test]
fn final_string_table_rejects_synthetic_entries_crossing_u16_limit() {
    let mut strings = StringTable::new();
    for index in 0..u16::MAX as usize - 1 {
        strings.intern(format!("seed-{index}"));
    }

    let module = JeffModule {
        name: Some("string_overflow".to_string()),
        strings,
        functions: vec![JeffFunction {
            name: Some("synthetic-function-name".to_string()),
            kind: Some(JeffFunctionKind::Declaration),
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![],
            metadata: vec![JeffMeta {
                name: "synthetic.metadata.name".to_string(),
                value: "value".to_string(),
            }],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };

    assert!(matches!(
        jeff_pliron::serialize_model_to_bytes(&module),
        Err(JeffPlironError::InvalidRepresentability(_, _))
    ));
}

#[test]
fn module_serialization_is_stable() {
    let mut strings = StringTable::new();
    strings.intern("alpha");
    strings.intern("beta");

    let module = JeffModule {
        name: Some("demo".to_string()),
        strings,
        functions: vec![JeffFunction {
            name: Some("entry".to_string()),
            kind: None,
            values: Default::default(),
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0")],
            results: vec![JeffValue::named(JeffType::Qubit, "q1")],
            regions: vec![JeffRegion {
                name: Some("entry_region".to_string()),
                sources: Vec::new(),
                targets: Vec::new(),
                ops: vec![
                    JeffOp::new(JeffOpKind::QubitAlloc)
                        .with_name("alloc0")
                        .with_output(JeffValue::named(JeffType::Qubit, "q2"))
                        .with_metadata("gate.name", "x"),
                ],
                metadata: vec![JeffMeta {
                    name: "region.meta".to_string(),
                    value: "alpha".to_string(),
                }],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![JeffMeta {
                name: "function.meta".to_string(),
                value: "beta".to_string(),
            }],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![JeffMeta {
            name: "module.meta".to_string(),
            value: "gamma".to_string(),
        }],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let lowered = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(lowered.name, None);
    assert_eq!(lowered.functions.len(), 1);
    assert_eq!(lowered.functions[0].regions.len(), 1);
    assert_eq!(lowered.functions[0].regions[0].ops[0].name, None);
    assert_eq!(lowered.functions[0].name.as_deref(), Some("entry"));
    assert_eq!(
        lowered.functions[0].regions[0].ops[0].metadata[0].value,
        "x"
    );
    assert!(lowered.functions[0].results[0].index.is_some());
    assert!(
        lowered.functions[0].regions[0].ops[0].outputs[0]
            .index
            .is_some()
    );
    for original in &module.strings.entries {
        assert!(
            lowered.strings.entries.contains(original),
            "original string {original} should remain in the JEFF string table"
        );
    }
    assert_eq!(lowered.metadata[0].value, "gamma");
}

#[test]
fn module_roundtrips_through_dialect_boundary() {
    let module = JeffModule {
        name: Some("demo".to_string()),
        strings: jeff_pliron::StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: None,
            values: {
                let mut values = JeffValueTable::default();
                values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
                values.push(JeffValue::named(JeffType::Qubit, "q1").with_index(1));
                values.push(JeffValue::named(JeffType::Qubit, "q2").with_index(2));
                values.push(JeffValue::named(JeffType::Qubit, "q3").with_index(3));
                values
            },
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
            results: vec![JeffValue::named(JeffType::Qubit, "q1").with_index(1)],
            regions: vec![JeffRegion {
                name: Some("body".to_string()),
                sources: Vec::new(),
                targets: Vec::new(),
                ops: vec![
                    JeffOp::new(JeffOpKind::QubitAlloc)
                        .with_name("alloc0")
                        .with_output(JeffValue::named(JeffType::Qubit, "q2").with_index(2)),
                    JeffOp::new(JeffOpKind::X)
                        .with_name("gate_x")
                        .with_input(JeffValue::named(JeffType::Qubit, "q2").with_index(2))
                        .with_output(JeffValue::named(JeffType::Qubit, "q3").with_index(3)),
                ],
                metadata: vec![],
                metadata_payload: Vec::new(),
            }],
            metadata: vec![],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![],
        metadata_payload: Vec::new(),
        version: None,
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let rebuilt = round_trip_module(&module);

    assert_module_equal(
        &module,
        &rebuilt,
        "module_roundtrips_through_dialect_boundary",
    );
    assert_eq!(rebuilt.functions[0].name.as_deref(), Some("main"));
    assert_eq!(rebuilt.functions[0].regions[0].ops.len(), 2);
    assert_eq!(
        rebuilt.functions[0].regions[0].ops[1].semantic_name(),
        "jeff.x"
    );
    assert_eq!(rebuilt.functions[0].results[0].index, Some(1));
    assert_eq!(
        rebuilt.functions[0].regions[0].ops[0].outputs[0].ty,
        JeffType::Qubit
    );
}

#[test]
fn phase2_unnamed_function_round_trips() {
    let module = JeffModule {
        name: Some("unnamed".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: None,
            kind: Some(JeffFunctionKind::Declaration),
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(rebuilt.functions[0].name.as_deref(), Some("func0"));
}

#[test]
fn phase2_typed_metadata_round_trips_exactly() {
    let variants = [
        JeffMetaValue::Bool(true),
        JeffMetaValue::I64(-123),
        JeffMetaValue::U64(123),
        JeffMetaValue::F32(0x3f800000),
        JeffMetaValue::F64(0x3ff0000000000000),
        JeffMetaValue::Bytes(vec![0, 1, 2, 3]),
        JeffMetaValue::Text("text".to_string()),
        JeffMetaValue::Null,
    ];
    let module = JeffModule {
        name: Some("metadata".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: vec![],
        metadata_payload: variants
            .iter()
            .enumerate()
            .map(|(index, value)| JeffMetaPayload {
                name: format!("field{index}"),
                value: value.clone(),
            })
            .collect(),
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };
    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(rebuilt.metadata_payload, module.metadata_payload);
}

#[test]
fn phase2_merged_metadata_prefers_typed_payload() {
    let module = JeffModule {
        name: Some("merged".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: vec![JeffMeta {
            name: "flag".to_string(),
            value: "legacy".to_string(),
        }],
        metadata_payload: vec![JeffMetaPayload {
            name: "flag".to_string(),
            value: JeffMetaValue::Bool(true),
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };
    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(rebuilt.metadata_payload.len(), 1);
    assert_eq!(rebuilt.metadata_payload[0].value, JeffMetaValue::Bool(true));
}

#[test]
fn metadata_round_trip_preserves_duplicate_entries_and_order() {
    let module = JeffModule {
        name: Some("duplicate_metadata".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: vec![
            JeffMeta {
                name: "legacy".to_string(),
                value: "first".to_string(),
            },
            JeffMeta {
                name: "legacy".to_string(),
                value: "second".to_string(),
            },
        ],
        metadata_payload: vec![
            JeffMetaPayload {
                name: "typed".to_string(),
                value: JeffMetaValue::I64(7),
            },
            JeffMetaPayload {
                name: "typed".to_string(),
                value: JeffMetaValue::I64(8),
            },
        ],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();

    assert_eq!(rebuilt.metadata.len(), 4);
    assert_eq!(rebuilt.metadata_payload.len(), 4);
    assert_eq!(rebuilt.metadata[0].name, "typed");
    assert_eq!(rebuilt.metadata[1].name, "typed");
    assert_eq!(rebuilt.metadata[2].name, "legacy");
    assert_eq!(rebuilt.metadata[3].name, "legacy");
    assert_eq!(rebuilt.metadata[2].value, "first");
    assert_eq!(rebuilt.metadata[3].value, "second");
}

#[test]
fn nested_control_flow_and_custom_gate_round_trip() {
    let mut custom = JeffOp::new(JeffOpKind::Custom)
        .with_input(JeffValue::new(JeffType::Qubit).with_index(0))
        .with_output(JeffValue::new(JeffType::Qubit).with_index(0));
    custom.payload = JeffOpPayload::Gate(GateMetadata {
        gate_name: Some("custom_gate".to_string()),
        adjoint: true,
        power: Some(2),
        control_count: 1,
        custom: vec!["custom_gate".to_string(), "2".to_string(), "1".to_string()],
        metadata: vec![],
        pauli_string: None,
    });

    let branch = JeffRegion {
        name: None,
        sources: vec![1],
        targets: vec![1],
        ops: vec![],
        metadata: vec![JeffMeta {
            name: "branch".to_string(),
            value: "payload".to_string(),
        }],
        metadata_payload: vec![JeffMetaPayload::text("branch", "payload")],
    };
    let mut switch = JeffOp::new(JeffOpKind::ScfSwitch)
        .with_input(JeffValue::new(JeffType::Int { bits: 1 }).with_index(1));
    switch.payload = JeffOpPayload::Switch {
        branches: vec![branch.clone()],
        default_branch: Some(branch),
    };

    let mut for_loop = JeffOp::new(JeffOpKind::ScfFor);
    for_loop.payload = JeffOpPayload::For {
        region: JeffRegion {
            name: None,
            sources: vec![0],
            targets: vec![0],
            ops: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        },
    };

    let mut while_loop = JeffOp::new(JeffOpKind::ScfWhile);
    while_loop.payload = JeffOpPayload::While {
        before: JeffRegion {
            name: None,
            sources: vec![1],
            targets: vec![1],
            ops: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        },
        after: JeffRegion {
            name: None,
            sources: vec![1],
            targets: vec![1],
            ops: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        },
    };

    let mut call = JeffOp::new(JeffOpKind::FuncCall);
    call.payload = JeffOpPayload::FunctionCall { function_id: 0 };
    call.inputs = vec![JeffValue::new(JeffType::Int { bits: 1 }).with_index(1)];
    call.input_ids = vec![1];

    let mut values = JeffValueTable::default();
    values.push(JeffValue::new(JeffType::Qubit).with_index(0));
    values.push(JeffValue::new(JeffType::Int { bits: 1 }).with_index(1));

    let module = JeffModule {
        name: Some("nested".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![JeffValue::new(JeffType::Qubit).with_index(0)],
            results: vec![JeffValue::new(JeffType::Int { bits: 1 }).with_index(1)],
            regions: vec![JeffRegion {
                name: None,
                sources: vec![0],
                targets: vec![1],
                ops: vec![custom, switch, for_loop, while_loop, call],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: Some("phase6".to_string()),
        tool_version: Some("1".to_string()),
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_module_equal(&module, &rebuilt, "nested_control_flow_and_custom_gate");
}

#[test]
fn phase2_value_metadata_round_trips() {
    let mut value = JeffValue::named(JeffType::Qubit, "q0").with_index(0);
    value.metadata_payload.push(JeffMetaPayload {
        name: "wire-role".to_string(),
        value: JeffMetaValue::U64(7),
    });
    let module = JeffModule {
        name: Some("value_metadata".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Declaration),
            values: Default::default(),
            arguments: vec![value.clone()],
            results: vec![],
            regions: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(
        rebuilt.functions[0].arguments[0].metadata_payload,
        module.functions[0].arguments[0].metadata_payload
    );
}

#[test]
fn phase2_unsupported_metadata_is_rejected() {
    let module = JeffModule {
        name: Some("unsupported".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: vec![],
        metadata_payload: vec![JeffMetaPayload {
            name: "unsupported".to_string(),
            value: JeffMetaValue::Unsupported("diagnostic".to_string()),
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        jeff_pliron::serialize_model_to_bytes(&module),
        Err(jeff_pliron::JeffPlironError::InvalidMetadataPayload { .. })
    ));
}

#[test]
fn binary_serializer_emits_upstream_readable_jeff() {
    let mut strings = StringTable::new();
    strings.intern("demo");

    let module = JeffModule {
        name: Some("demo".to_string()),
        strings,
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: {
                let mut values = JeffValueTable::default();
                values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
                values.push(JeffValue::named(JeffType::Int { bits: 1 }, "c0").with_index(1));
                values
            },
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
            results: vec![JeffValue::named(JeffType::Int { bits: 1 }, "c0").with_index(1)],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![0],
                targets: vec![1],
                ops: vec![
                    JeffOp::new(JeffOpKind::QubitMeasure)
                        .with_name("measure")
                        .with_input(JeffValue::named(JeffType::Qubit, "q0").with_index(0))
                        .with_output(
                            JeffValue::named(JeffType::Int { bits: 1 }, "c0").with_index(1),
                        ),
                ],
                metadata: Vec::new(),
                metadata_payload: Vec::new(),
            }],
            metadata: vec![JeffMeta {
                name: "function.kind".to_string(),
                value: "definition".to_string(),
            }],
            metadata_payload: Vec::new(),
        }],
        metadata: vec![JeffMeta {
            name: "module.kind".to_string(),
            value: "demo".to_string(),
        }],
        metadata_payload: Vec::new(),
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: Some("jeff-pliron".to_string()),
        tool_version: Some("0.1.0".to_string()),
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).expect("module should serialize");
    let upstream = jeff::Jeff::read(bytes.as_slice()).expect("JEFF bytes should parse");
    assert_eq!(upstream.module().function_count(), 1);
    assert_eq!(upstream.module().entrypoint_id(), 0);

    let rebuilt =
        jeff_pliron::deserialize_model_from_bytes(&bytes).expect("JEFF bytes should deserialize");
    rebuilt
        .validate()
        .expect("serialized binary should have valid graph references");
    assert_eq!(rebuilt.functions.len(), 1);
    assert_eq!(
        rebuilt.functions[0].kind,
        Some(JeffFunctionKind::Definition)
    );
    assert_eq!(rebuilt.functions[0].values.entries.len(), 2);
}

#[test]
fn binary_file_serializer_writes_jeff_binary() {
    let module = JeffModule {
        name: Some("file".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: Vec::new(),
        metadata_payload: Vec::new(),
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };

    let path =
        std::env::temp_dir().join(format!("jeff_pliron_file_test_{}.jeff", std::process::id()));
    jeff_pliron::serialize_model_to_file(&module, &path).expect("JEFF file should serialize");
    let bytes = fs::read(&path).expect("JEFF file should be readable");
    let _ = fs::remove_file(&path);

    let upstream = jeff::Jeff::read(bytes.as_slice()).expect("file bytes should parse");
    assert_eq!(upstream.module().function_count(), 0);
}

#[test]
fn module_validation_rejects_snapshot_table_conflicts() {
    let mut values = JeffValueTable::default();
    values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
    let mut op = JeffOp::new(JeffOpKind::IntAdd).with_name("add");
    op.input_ids = vec![0];
    op.inputs = vec![JeffValue::named(JeffType::Int { bits: 32 }, "lhs").with_index(0)];
    let module = JeffModule {
        name: Some("snapshot_conflict".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![op],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        module.validate(),
        Err(jeff_pliron::JeffPlironError::ValueSnapshotMismatch { .. })
    ));
}

#[test]
fn module_validation_rejects_complete_snapshot_conflicts() {
    let mut values = JeffValueTable::default();
    values.push(
        JeffValue::named(JeffType::Qubit, "q0")
            .with_index(0)
            .with_metadata("wire.meta", "table"),
    );

    let mut argument = JeffValue::named(JeffType::Qubit, "q1").with_index(0);
    argument.metadata = vec![JeffMeta {
        name: "wire.meta".to_string(),
        value: "argument".to_string(),
    }];
    let argument_module = JeffModule {
        name: Some("argument_snapshot_conflict".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: values.clone(),
            arguments: vec![argument],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![0],
                targets: vec![],
                ops: vec![],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        argument_module.validate(),
        Err(jeff_pliron::JeffPlironError::ValueSnapshotMismatch { .. })
    ));

    let mut op = JeffOp::new(JeffOpKind::X);
    op.input_ids = vec![0];
    op.inputs = vec![
        JeffValue::named(JeffType::Qubit, "q0")
            .with_index(0)
            .with_metadata("wire.meta", "snapshot"),
    ];
    let op_module = JeffModule {
        name: Some("operation_snapshot_conflict".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![op],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        op_module.validate(),
        Err(jeff_pliron::JeffPlironError::ValueSnapshotMismatch { .. })
    ));
}

fn exact_payload_for_kind(kind: JeffOpKind) -> (JeffOp, Vec<JeffValue>, Vec<JeffValue>) {
    let mut op = JeffOp::new(kind);
    let (inputs, outputs) = match kind {
        JeffOpKind::IntConst => {
            op.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(7));
            (vec![], vec![JeffValue::new(JeffType::Int { bits: 32 })])
        }
        JeffOpKind::IntArrayConst => {
            op.payload =
                JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const32(vec![7]));
            (
                vec![],
                vec![JeffValue::new(JeffType::IntArray {
                    bits: 32,
                    length: Some(1),
                })],
            )
        }
        JeffOpKind::IntArrayZero => {
            op.payload = JeffOpPayload::IntegerArrayZero { bits: 32 };
            (
                vec![],
                vec![JeffValue::new(JeffType::IntArray {
                    bits: 32,
                    length: None,
                })],
            )
        }
        JeffOpKind::FloatConst => {
            op.payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const32(0x3f800000));
            (
                vec![],
                vec![JeffValue::new(JeffType::Float {
                    precision: FloatPrecision::Float32,
                })],
            )
        }
        JeffOpKind::FloatArrayConst => {
            op.payload = JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const32(vec![
                0x3f800000,
            ]));
            (
                vec![],
                vec![JeffValue::new(JeffType::FloatArray {
                    precision: FloatPrecision::Float32,
                    length: Some(1),
                })],
            )
        }
        JeffOpKind::FloatArrayZero => {
            op.payload = JeffOpPayload::FloatArrayZero {
                precision: FloatPrecision::Float32,
            };
            (
                vec![],
                vec![JeffValue::new(JeffType::FloatArray {
                    precision: FloatPrecision::Float32,
                    length: None,
                })],
            )
        }
        JeffOpKind::FuncCall => {
            op.payload = JeffOpPayload::FunctionCall { function_id: 0 };
            (vec![], vec![])
        }
        JeffOpKind::ScfSwitch => {
            op.payload = JeffOpPayload::Switch {
                branches: vec![],
                default_branch: None,
            };
            (vec![], vec![])
        }
        JeffOpKind::ScfFor => {
            op.payload = JeffOpPayload::For {
                region: JeffRegion::default(),
            };
            (vec![], vec![])
        }
        JeffOpKind::ScfWhile => {
            op.payload = JeffOpPayload::While {
                before: JeffRegion::default(),
                after: JeffRegion::default(),
            };
            (vec![], vec![])
        }
        JeffOpKind::Custom => {
            op.payload = JeffOpPayload::Gate(GateMetadata {
                gate_name: Some("custom".to_string()),
                adjoint: false,
                power: Some(1),
                control_count: 0,
                custom: vec![],
                metadata: vec![],
                pauli_string: None,
            });
            (vec![], vec![])
        }
        JeffOpKind::Ppr => {
            op.payload = JeffOpPayload::Gate(GateMetadata {
                gate_name: None,
                adjoint: false,
                power: Some(1),
                control_count: 0,
                custom: vec![],
                metadata: vec![],
                pauli_string: Some("Z".to_string()),
            });
            (vec![], vec![])
        }
        _ => (vec![], vec![]),
    };
    op.inputs = inputs.clone();
    op.outputs = outputs.clone();
    (op, inputs, outputs)
}

#[test]
fn exact_operation_kind_payload_table_accepts_all_variants() {
    let kinds = vec![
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
        JeffOpKind::IntDiv,
        JeffOpKind::IntCmp,
        JeffOpKind::IntBitAnd,
        JeffOpKind::IntBitOr,
        JeffOpKind::IntBitXor,
        JeffOpKind::IntSelect,
        JeffOpKind::FloatConst,
        JeffOpKind::FloatAdd,
        JeffOpKind::FloatMul,
        JeffOpKind::FloatCmp,
        JeffOpKind::FloatEq,
        JeffOpKind::FloatLt,
        JeffOpKind::FloatLte,
        JeffOpKind::FuncCall,
        JeffOpKind::ScfSwitch,
        JeffOpKind::ScfFor,
        JeffOpKind::ScfWhile,
        JeffOpKind::IntDivS,
        JeffOpKind::IntDivU,
        JeffOpKind::IntPow,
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

    for kind in kinds.iter().copied() {
        let (mut op, inputs, outputs) = exact_payload_for_kind(kind);
        op.inputs = inputs;
        op.outputs = outputs
            .into_iter()
            .enumerate()
            .map(|(index, value)| value.with_index(index))
            .collect();
        let mut values = JeffValueTable::default();
        for (index, value) in op.outputs.iter().enumerate() {
            values.push(value.clone().with_index(index));
        }
        let module = JeffModule {
            name: Some("exact_payload".to_string()),
            strings: StringTable::new(),
            functions: vec![JeffFunction {
                name: Some("main".to_string()),
                kind: Some(JeffFunctionKind::Definition),
                values,
                arguments: vec![],
                results: vec![],
                regions: vec![JeffRegion {
                    name: Some("entry".to_string()),
                    sources: vec![],
                    targets: vec![],
                    ops: vec![op],
                    metadata: vec![],
                    metadata_payload: vec![],
                }],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
            version: Some(semver::Version::new(0, 3, 1)),
            entrypoint: Some(0),
            tool: None,
            tool_version: None,
        };
        assert!(
            module.validate().is_ok(),
            "exact payload should be accepted for {}",
            module.functions[0].regions[0].ops[0].kind.semantic_name()
        );
    }

    for kind in kinds
        .into_iter()
        .filter(|kind| *kind != JeffOpKind::IntConst)
    {
        let mut op = JeffOp::new(kind);
        op.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(7));
        op.outputs = vec![JeffValue::new(JeffType::Int { bits: 32 }).with_index(0)];
        let mut values = JeffValueTable::default();
        values.push(JeffValue::new(JeffType::Int { bits: 32 }).with_index(0));
        let mismatch_module = JeffModule {
            name: Some("wrong_payload_table".to_string()),
            strings: StringTable::new(),
            functions: vec![JeffFunction {
                name: Some("main".to_string()),
                kind: Some(JeffFunctionKind::Definition),
                values,
                arguments: vec![],
                results: vec![],
                regions: vec![JeffRegion {
                    name: Some("entry".to_string()),
                    sources: vec![],
                    targets: vec![],
                    ops: vec![op],
                    metadata: vec![],
                    metadata_payload: vec![],
                }],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
            version: Some(semver::Version::new(0, 3, 1)),
            entrypoint: Some(0),
            tool: None,
            tool_version: None,
        };
        assert!(
            matches!(
                mismatch_module.validate(),
                Err(JeffPlironError::InvalidOpPayload { .. })
            ),
            "unrelated payload should be rejected for {}",
            mismatch_module.functions[0].regions[0].ops[0]
                .kind
                .semantic_name()
        );
    }

    let mut mismatched = JeffOp::new(JeffOpKind::IntAdd);
    mismatched.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(7));
    let mismatch_module = JeffModule {
        name: Some("wrong_payload".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![mismatched],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        mismatch_module.validate(),
        Err(JeffPlironError::InvalidOpPayload { .. })
    ));
}

#[test]
fn module_validation_rejects_sparse_or_ambiguous_tableless_snapshots() {
    let explicit_module = JeffModule {
        name: Some("explicit_tableless".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: {
                let mut values = JeffValueTable::default();
                values.push(JeffValue::new(JeffType::Qubit).with_index(0));
                values
            },
            arguments: vec![JeffValue::new(JeffType::Qubit).with_index(2)],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        explicit_module.validate(),
        Err(jeff_pliron::JeffPlironError::ValueSnapshotMismatch { .. })
    ));

    let ambiguous_module = JeffModule {
        name: Some("ambiguous_tableless".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: Default::default(),
            arguments: vec![JeffValue::new(JeffType::Qubit)],
            results: vec![JeffValue::new(JeffType::Qubit)],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        ambiguous_module.validate(),
        Err(jeff_pliron::JeffPlironError::ValueSnapshotMismatch { .. })
    ));
}

#[test]
fn module_validation_rejects_function_shapes_and_payloads() {
    let declaration = JeffFunction {
        name: Some("decl".to_string()),
        kind: Some(JeffFunctionKind::Declaration),
        values: Default::default(),
        arguments: vec![],
        results: vec![],
        regions: vec![JeffRegion::default()],
        metadata: vec![],
        metadata_payload: vec![],
    };
    let mut declaration_module = JeffModule {
        name: Some("bad_shape".to_string()),
        strings: StringTable::new(),
        functions: vec![declaration],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        declaration_module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidFunctionShape(_))
    ));

    declaration_module.functions.clear();
    declaration_module.entrypoint = None;
    let mut missing_payload = JeffOp::new(JeffOpKind::IntConst).with_name("missing");
    missing_payload.payload = JeffOpPayload::None;
    declaration_module.functions.push(JeffFunction {
        name: Some("main".to_string()),
        kind: Some(JeffFunctionKind::Definition),
        values: Default::default(),
        arguments: vec![],
        results: vec![],
        regions: vec![JeffRegion {
            name: Some("entry".to_string()),
            sources: vec![],
            targets: vec![],
            ops: vec![missing_payload],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
    });
    declaration_module.entrypoint = Some(0);
    assert!(matches!(
        declaration_module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidOpPayload { .. })
    ));
}

#[test]
fn module_validation_rejects_representability_limits() {
    let mut gate = JeffOp::new(JeffOpKind::X).with_name("controlled");
    gate.payload = JeffOpPayload::Gate(GateMetadata {
        gate_name: Some("x".to_string()),
        adjoint: false,
        power: Some(1),
        control_count: 256,
        custom: vec![],
        metadata: vec![],
        pauli_string: None,
    });
    let module = JeffModule {
        name: Some("bad_gate".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![gate],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidRepresentability(_, _))
    ));
}

#[test]
fn module_validation_rejects_invalid_value_and_function_references() {
    let mut call = JeffOp::new(JeffOpKind::FuncCall).with_name("call_missing");
    call.payload = JeffOpPayload::FunctionCall { function_id: 99 };
    let mut module = JeffModule {
        name: Some("invalid".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: {
                let mut values = JeffValueTable::default();
                values.push(JeffValue::new(JeffType::Qubit).with_index(0));
                values
            },
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![call],
                metadata: Vec::new(),
                metadata_payload: Vec::new(),
            }],
            metadata: Vec::new(),
            metadata_payload: Vec::new(),
        }],
        metadata: Vec::new(),
        metadata_payload: Vec::new(),
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };

    assert!(matches!(
        module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidFunctionId {
            function_id: 99,
            ..
        })
    ));

    module.functions[0].regions[0].ops.clear();
    module.functions[0].regions[0].sources = vec![42];
    assert!(matches!(
        module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidValueId { value_id: 42, .. })
    ));
}

#[test]
fn malformed_custom_gate_name_returns_error_without_panic() {
    let mut message = capnp::message::Builder::new_default();
    let mut module = message.init_root::<jeff::jeff_capnp::module::Builder>();
    module.set_version(0);
    module.set_version_minor(3);
    module.set_version_patch(1);
    module.set_entrypoint(0);
    let mut strings = module.reborrow().init_strings(1);
    strings.set(0, "main");
    module.reborrow().init_metadata(0);
    let mut functions = module.reborrow().init_functions(1);
    let mut function = functions.reborrow().get(0);
    function.set_name(0);
    function.reborrow().init_metadata(0);
    let mut definition = function.init_definition();
    definition.reborrow().init_values(0);
    let mut body = definition.reborrow().init_body();
    body.reborrow().init_sources(0);
    body.reborrow().init_targets(0);
    body.reborrow().init_metadata(0);
    let mut ops = body.reborrow().init_operations(1);
    let mut op = ops.reborrow().get(0);
    op.reborrow().init_inputs(0);
    op.reborrow().init_outputs(0);
    op.reborrow().init_metadata(0);
    let mut gate = op.reborrow().init_instruction().init_qubit().init_gate();
    gate.set_control_qubits(0);
    gate.set_adjoint(false);
    gate.set_power(1);
    let mut custom = gate.init_custom();
    custom.set_name(99);
    custom.set_num_qubits(1);
    custom.set_num_params(0);

    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message).unwrap();
    let result = std::panic::catch_unwind(|| jeff_pliron::deserialize_model_from_bytes(&bytes));
    assert!(
        result.is_ok(),
        "deserializer panicked on malformed custom gate"
    );
    assert!(matches!(
        result.unwrap(),
        Err(jeff_pliron::JeffPlironError::MalformedJeff { .. })
    ));
}

#[test]
fn malformed_entrypoint_returns_context_error() {
    let mut module = JeffModule {
        name: Some("malformed_entrypoint".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Declaration),
            values: Default::default(),
            arguments: vec![],
            results: vec![],
            regions: vec![],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(4),
        tool: None,
        tool_version: None,
    };
    assert!(matches!(
        jeff_pliron::serialize_model_to_bytes(&module),
        Err(JeffPlironError::InvalidFunctionId { .. })
    ));
    module.entrypoint = Some(0);
    let mut bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    bytes[12] ^= 0xff;
    assert!(matches!(
        jeff_pliron::deserialize_model_from_bytes(&bytes),
        Err(JeffPlironError::MalformedJeff { .. } | JeffPlironError::DeserializationFailed(_))
    ));
}

#[test]
fn file_io_errors_are_distinct() {
    let missing =
        std::env::temp_dir().join(format!("jeff_pliron_missing_{}.jeff", std::process::id()));
    let _ = fs::remove_file(&missing);
    assert!(matches!(
        jeff_pliron::deserialize_model_from_file(&missing),
        Err(JeffPlironError::ReadFileFailed { path, .. }) if path == missing
    ));

    let module = JeffModule {
        name: Some("write_error".to_string()),
        strings: StringTable::new(),
        functions: vec![],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: None,
        tool: None,
        tool_version: None,
    };
    let directory = std::env::temp_dir();
    assert!(matches!(
        jeff_pliron::serialize_model_to_file(&module, &directory),
        Err(JeffPlironError::WriteFileFailed { path, .. }) if path == directory
    ));
}

#[test]
fn malformed_binary_input_returns_deserialization_error() {
    let result = jeff_pliron::deserialize_model_from_bytes(&[0, 1, 2, 3]);
    assert!(matches!(
        result,
        Err(jeff_pliron::JeffPlironError::DeserializationFailed(_))
    ));
}

#[test]
fn exact_operation_variants_preserve_signedness_and_payloads() {
    let exact_integer_kinds = [
        (JeffOpKind::IntDivS, "jeff.int_divs"),
        (JeffOpKind::IntDivU, "jeff.int_divu"),
        (JeffOpKind::IntPow, "jeff.int_pow"),
        (JeffOpKind::IntNot, "jeff.int_not"),
        (JeffOpKind::IntMinS, "jeff.int_mins"),
        (JeffOpKind::IntMinU, "jeff.int_minu"),
        (JeffOpKind::IntMaxS, "jeff.int_maxs"),
        (JeffOpKind::IntMaxU, "jeff.int_maxu"),
        (JeffOpKind::IntRemS, "jeff.int_rems"),
        (JeffOpKind::IntRemU, "jeff.int_remu"),
    ];
    for (kind, name) in exact_integer_kinds {
        assert_eq!(kind.semantic_name(), name);
    }

    assert_eq!(JeffOpKind::FloatEq.semantic_name(), "jeff.float_eq");
    assert_eq!(JeffOpKind::FloatLt.semantic_name(), "jeff.float_lt");
    assert_eq!(JeffOpKind::FloatLte.semantic_name(), "jeff.float_lte");

    let mut custom_gate = JeffOp::new(JeffOpKind::Custom).with_name("my_gate");
    custom_gate.payload = JeffOpPayload::Gate(GateMetadata {
        gate_name: Some("my_gate".to_string()),
        adjoint: true,
        power: Some(3),
        control_count: 2,
        custom: vec!["my_gate".to_string(), "3".to_string(), "1".to_string()],
        metadata: Vec::new(),
        pauli_string: None,
    });
    assert_eq!(
        custom_gate.payload,
        JeffOpPayload::Gate(GateMetadata {
            gate_name: Some("my_gate".to_string()),
            adjoint: true,
            power: Some(3),
            control_count: 2,
            custom: vec!["my_gate".to_string(), "3".to_string(), "1".to_string()],
            metadata: Vec::new(),
            pauli_string: None,
        })
    );

    assert_eq!(
        JeffOpPayload::IntegerArrayZero { bits: 32 },
        JeffOpPayload::IntegerArrayZero { bits: 32 }
    );
    assert_eq!(
        JeffOpPayload::FloatArrayZero {
            precision: FloatPrecision::Float64,
        },
        JeffOpPayload::FloatArrayZero {
            precision: FloatPrecision::Float64,
        }
    );
}

#[test]
fn binary_round_trip_preserves_shared_canonical_wires_and_tableless_remap() {
    let mut values = JeffValueTable::default();
    values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
    values.push(JeffValue::named(JeffType::Qubit, "q1").with_index(1));
    let canonical = JeffModule {
        name: Some("canonical".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
            results: vec![JeffValue::named(JeffType::Qubit, "q1").with_index(1)],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![0],
                targets: vec![1],
                ops: vec![
                    JeffOp::new(JeffOpKind::X)
                        .with_input(JeffValue::named(JeffType::Qubit, "q0").with_index(0))
                        .with_output(JeffValue::named(JeffType::Qubit, "q1").with_index(1)),
                ],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    canonical.validate().unwrap();
    let roundtrip = round_trip_module(&canonical);
    assert_module_equal(&canonical, &roundtrip, "canonical shared-wire round trip");
    assert_eq!(roundtrip.functions[0].values.entries.len(), 2);

    let tableless = JeffModule {
        name: Some("tableless".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: Default::default(),
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0")],
            results: vec![JeffValue::named(JeffType::Qubit, "q1")],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![
                    JeffOp::new(JeffOpKind::X)
                        .with_input(JeffValue::named(JeffType::Qubit, "q0"))
                        .with_output(JeffValue::named(JeffType::Qubit, "q1")),
                ],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    tableless.validate().unwrap();
    let bytes = jeff_pliron::serialize_model_to_bytes(&tableless).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(rebuilt.functions[0].values.entries.len(), 2);
    rebuilt.validate().unwrap();
}

#[test]
fn lossless_model_preserves_identity_payload_and_typed_metadata() {
    let mut values = JeffValueTable::default();
    let first = JeffValue::named(JeffType::Qubit, "q0").with_index(0);
    let second = JeffValue::named(JeffType::Int { bits: 1 }, "c0").with_index(1);
    values.push(first);
    values.push(second);
    assert_eq!(values.get(0).unwrap().name.as_deref(), Some("q0"));
    assert_eq!(values.get(1).unwrap().index, Some(1));

    let branch = JeffRegion {
        name: Some("branch".to_string()),
        sources: vec![1],
        targets: vec![1],
        ops: vec![JeffOp::new(JeffOpKind::IntAdd).with_name("add")],
        metadata: Vec::new(),
        metadata_payload: vec![JeffMetaPayload::text("branch.kind", "true")],
    };
    let mut op = JeffOp::new(JeffOpKind::ScfSwitch).with_name("switch");
    op.payload = JeffOpPayload::Switch {
        branches: vec![branch.clone()],
        default_branch: Some(branch),
    };

    let function = JeffFunction {
        name: Some("main".to_string()),
        kind: Some(JeffFunctionKind::Definition),
        values,
        arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
        results: vec![JeffValue::named(JeffType::Int { bits: 1 }, "c0").with_index(1)],
        regions: vec![JeffRegion {
            name: Some("entry".to_string()),
            sources: vec![0],
            targets: vec![1],
            ops: vec![op],
            metadata: Vec::new(),
            metadata_payload: Vec::new(),
        }],
        metadata: Vec::new(),
        metadata_payload: vec![JeffMetaPayload {
            name: "function.kind".to_string(),
            value: JeffMetaValue::Text("definition".to_string()),
        }],
    };
    let module = JeffModule {
        name: Some("demo".to_string()),
        strings: StringTable::new(),
        functions: vec![function],
        metadata: Vec::new(),
        metadata_payload: vec![JeffMetaPayload {
            name: "tool".to_string(),
            value: JeffMetaValue::Text("catalyst".to_string()),
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: Some("catalyst".to_string()),
        tool_version: Some("1.0".to_string()),
    };

    module
        .validate()
        .expect("lossless model must have valid cross-references");
    let mut invalid = module.clone();
    invalid.entrypoint = Some(99);
    assert!(invalid.validate().is_err());
    let mut invalid_type = module.clone();
    invalid_type.functions[0].arguments[0].ty = JeffType::Int { bits: 3 };
    assert!(matches!(
        invalid_type.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidType(_))
    ));

    let roundtrip = round_trip_module(&module);
    assert_module_equal(
        &module,
        &roundtrip,
        "lossless_model_preserves_identity_payload",
    );
    assert_eq!(
        roundtrip.functions[0].regions[0].sources,
        vec![0],
        "region sources must remain stable"
    );
    assert_payload_equal(
        &roundtrip.functions[0].regions[0].ops[0].payload,
        &module.functions[0].regions[0].ops[0].payload,
        "lossless_model_preserves_identity_payload",
    );
    assert_eq!(
        roundtrip.metadata_payload[0].value,
        JeffMetaValue::Text("catalyst".to_string())
    );
}

#[test]
fn phase3_identity_helpers_preserve_shared_ids_and_names() {
    let mut values = JeffValueTable::default();
    values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
    values.push(JeffValue::named(JeffType::Qubit, "q1").with_index(1));

    let mut op = JeffOp::new(JeffOpKind::X).with_name("gate_x");
    op.input_ids = vec![0];
    op.output_ids = vec![1];
    op.inputs = vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)];
    op.outputs = vec![JeffValue::named(JeffType::Qubit, "q1").with_index(1)];
    op.payload = JeffOpPayload::None;

    let mut module = JeffModule {
        name: Some("identity".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![JeffValue::named(JeffType::Qubit, "q0").with_index(0)],
            results: vec![JeffValue::named(JeffType::Qubit, "q1").with_index(1)],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![0],
                targets: vec![1],
                ops: vec![op],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };
    module.validate().unwrap();
    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt_module = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    assert_eq!(
        rebuilt_module.functions[0].regions[0].ops[0].input_ids,
        vec![0]
    );
    assert_eq!(
        rebuilt_module.functions[0].regions[0].ops[0].output_ids,
        vec![1]
    );
    assert_eq!(
        rebuilt_module.functions[0].regions[0].ops[0].inputs[0].index,
        Some(0)
    );
    assert_eq!(
        rebuilt_module.functions[0].regions[0].ops[0].outputs[0].index,
        Some(1)
    );

    module.functions[0].kind = Some(JeffFunctionKind::Definition);
    module.functions[0].regions.push(JeffRegion::default());
    assert!(matches!(
        module.validate(),
        Err(jeff_pliron::JeffPlironError::InvalidFunctionShape(_))
    ));
}

#[test]
fn op_metadata_round_trip() {
    let mut op = JeffOp::new(JeffOpKind::QubitAlloc)
        .with_name("alloc")
        .with_output(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
    op.metadata.push(jeff_pliron::JeffMeta {
        name: "gate.name".to_string(),
        value: "x".to_string(),
    });

    let mut values = JeffValueTable::default();
    values.push(JeffValue::named(JeffType::Qubit, "q0").with_index(0));
    let module = JeffModule {
        name: Some("op_metadata".to_string()),
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                name: Some("entry".to_string()),
                sources: vec![],
                targets: vec![],
                ops: vec![op],
                metadata: vec![],
                metadata_payload: vec![],
            }],
            metadata: vec![],
            metadata_payload: vec![],
        }],
        metadata: vec![],
        metadata_payload: vec![],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        tool: None,
        tool_version: None,
    };

    let bytes = jeff_pliron::serialize_model_to_bytes(&module).unwrap();
    let rebuilt = jeff_pliron::deserialize_model_from_bytes(&bytes).unwrap();
    let rebuilt_op = &rebuilt.functions[0].regions[0].ops[0];
    assert_eq!(rebuilt_op.metadata.len(), 1);
    assert_eq!(rebuilt_op.metadata[0].name, "gate.name");
    assert_eq!(rebuilt_op.metadata[0].value, "x");
    assert_eq!(rebuilt_op.semantic_name(), "jeff.qubit_alloc");
    assert_eq!(rebuilt_op.outputs[0].index, Some(0));
}
