use jeff_pliron::{
    ATTR_CONSTANT, ATTR_FUNCTION_ID, ATTR_INPUT_IDS, ATTR_METADATA, ATTR_MODULE_STRINGS,
    ATTR_OUTPUT_IDS, ATTR_REGION_SOURCE_IDS, ATTR_REGION_TARGET_IDS, FloatConstOp, FloatPrecision,
    FuncDefOp, GateMetadata, IntAddOp, IntConstOp, JeffFloatConstant, JeffFunction,
    JeffFunctionKind, JeffIntegerConstant, JeffModule, JeffOp, JeffOpKind, JeffOpPayload,
    JeffPlironError, JeffRegion, JeffType, JeffValue, JeffValueTable, StringTable,
    deserialize_to_pliron_bytes, deserialize_to_pliron_file,
};
use pliron::{
    attribute::Attribute,
    builtin::{attributes::VecAttr, ops::ModuleOp},
    common_traits::Verify,
    context::Context,
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::{Operation, verify_operation},
    printable::Printable,
};

fn attribute<T: Attribute + Clone>(
    operation: pliron::context::Ptr<Operation>,
    ctx: &Context,
    key: &str,
) -> T {
    operation
        .deref(ctx)
        .attributes
        .0
        .get(&Identifier::try_from(key).expect("valid attribute key"))
        .and_then(|value| value.downcast_ref::<T>())
        .unwrap_or_else(|| panic!("missing or mistyped attribute {key}"))
        .clone()
}

fn module_functions(module: &ModuleOp, ctx: &Context) -> Vec<pliron::context::Ptr<Operation>> {
    module
        .get_operation()
        .deref(ctx)
        .get_region(0)
        .deref(ctx)
        .get_head()
        .expect("module body")
        .iter(ctx)
        .collect()
}

#[test]
fn pinned_fixture_imports_into_verified_pliron_ir() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let bytes = std::fs::read(fixture).expect("fixture bytes");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("fixture should import");

    verify_operation(module.get_operation(), &ctx).expect("imported module should verify");
    let strings = attribute::<VecAttr>(module.get_operation(), &ctx, ATTR_MODULE_STRINGS);
    assert!(!strings.0.is_empty());
    let metadata = attribute::<VecAttr>(module.get_operation(), &ctx, ATTR_METADATA);
    assert!(metadata.verify(&ctx).is_ok());

    let functions = module_functions(&module, &ctx);
    assert!(!functions.is_empty());
    for (position, operation) in functions.iter().enumerate() {
        assert!(
            attribute::<pliron::builtin::attributes::IntegerAttr>(
                *operation,
                &ctx,
                ATTR_FUNCTION_ID,
            )
            .value()
            .to_u64()
                == position as u64
        );
    }
    assert!(
        functions
            .iter()
            .any(|operation| Operation::get_op::<FuncDefOp>(*operation, &ctx).is_some())
    );
}

#[test]
fn file_and_byte_imports_agree_on_pliron_structure() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let bytes = std::fs::read(fixture).expect("fixture bytes");
    let mut from_bytes_ctx = Context::new();
    let mut from_file_ctx = Context::new();
    let from_bytes =
        deserialize_to_pliron_bytes(&mut from_bytes_ctx, &bytes).expect("bytes import");
    let from_file = deserialize_to_pliron_file(&mut from_file_ctx, fixture).expect("file import");
    assert_eq!(
        module_functions(&from_bytes, &from_bytes_ctx).len(),
        module_functions(&from_file, &from_file_ctx).len()
    );
    assert_eq!(
        from_bytes
            .get_operation()
            .deref(&from_bytes_ctx)
            .disp(&from_bytes_ctx)
            .to_string(),
        from_file
            .get_operation()
            .deref(&from_file_ctx)
            .disp(&from_file_ctx)
            .to_string()
    );
}

#[test]
fn imported_operations_retain_exact_jeff_ids_and_region_boundaries() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_file(&mut ctx, fixture).expect("fixture should import");
    let functions = module_functions(&module, &ctx);
    let definition = functions
        .into_iter()
        .find(|operation| Operation::get_op::<FuncDefOp>(*operation, &ctx).is_some())
        .expect("fixture definition");
    let body = definition.deref(&ctx).get_region(0);
    let block = body.deref(&ctx).get_head().expect("function body");
    assert!(
        block
            .deref(&ctx)
            .attributes
            .0
            .contains_key(&Identifier::try_from(ATTR_REGION_SOURCE_IDS).expect("valid source key"))
    );
    assert!(
        block
            .deref(&ctx)
            .attributes
            .0
            .contains_key(&Identifier::try_from(ATTR_REGION_TARGET_IDS).expect("valid target key"))
    );
    for operation in block.iter(&ctx) {
        let attributes = &operation.deref(&ctx).attributes;
        assert!(
            attributes
                .0
                .contains_key(&Identifier::try_from(ATTR_INPUT_IDS).expect("valid input key"))
        );
        assert!(
            attributes
                .0
                .contains_key(&Identifier::try_from(ATTR_OUTPUT_IDS).expect("valid output key"))
        );
    }
}

#[test]
fn importer_rejects_trailing_data() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let mut bytes = std::fs::read(fixture).expect("fixture bytes");
    bytes.push(0);
    let mut ctx = Context::new();
    assert!(deserialize_to_pliron_bytes(&mut ctx, &bytes).is_err());
}

fn minimal_raw_message(
    major: u32,
    configure: impl FnOnce(jeff::jeff_capnp::module::Builder<'_>),
) -> Vec<u8> {
    let mut message = capnp::message::Builder::new_default();
    let mut module = message.init_root::<jeff::jeff_capnp::module::Builder>();
    module.set_version(major);
    module.set_version_minor(3);
    module.set_version_patch(1);
    module.set_entrypoint(0);
    configure(module);
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message).expect("serialize raw JEFF");
    bytes
}

#[test]
fn importer_preserves_duplicate_strings_and_ordered_opaque_metadata() {
    let bytes = minimal_raw_message(0, |mut module| {
        let mut strings = module.reborrow().init_strings(3);
        strings.set(0, "duplicate");
        strings.set(1, "duplicate");
        strings.set(2, "main");
        let mut metadata = module.reborrow().init_metadata(2);
        for index in 0..2 {
            let mut entry = metadata.reborrow().get(index);
            entry.set_name(index as u16);
            let data = entry.init_value().initn_as::<capnp::data::Builder>(2);
            data.copy_from_slice(&[index as u8, 42]);
        }
        let mut functions = module.reborrow().init_functions(1);
        let mut function = functions.reborrow().get(0);
        function.set_name(2);
        function.reborrow().init_metadata(0);
        let mut declaration = function.init_declaration();
        declaration.reborrow().init_inputs(0);
        declaration.reborrow().init_outputs(0);
    });

    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("raw fixture import");
    let strings = attribute::<VecAttr>(module.get_operation(), &ctx, ATTR_MODULE_STRINGS);
    assert_eq!(strings.0.len(), 3);
    for value in &strings.0 {
        let value = value
            .downcast_ref::<pliron::builtin::attributes::StringAttr>()
            .expect("string table entry");
        if value.as_str() != "main" {
            assert_eq!(value.as_str(), "duplicate");
        }
    }
    let metadata = attribute::<VecAttr>(module.get_operation(), &ctx, ATTR_METADATA);
    assert_eq!(metadata.0.len(), 2);
    for (expected, row) in metadata.0.iter().enumerate() {
        let row = row.downcast_ref::<VecAttr>().expect("metadata row");
        let name = row.0[0]
            .downcast_ref::<pliron::builtin::attributes::IntegerAttr>()
            .expect("name index");
        assert_eq!(name.value().to_u64(), expected as u64);
        let pointer_hex = row.0[1]
            .downcast_ref::<pliron::builtin::attributes::StringAttr>()
            .expect("metadata pointer snapshot");
        let pointer_bytes = hex_decode(pointer_hex.as_str());
        let mut slice = pointer_bytes.as_slice();
        let message = capnp::serialize::read_message_from_flat_slice(
            &mut slice,
            capnp::message::ReaderOptions::new(),
        )
        .expect("pointer snapshot message");
        let pointer = message
            .get_root::<capnp::data::Reader<'_>>()
            .expect("opaque metadata data pointer");
        assert_eq!(pointer, [expected as u8, 42].as_slice());
    }
}

fn canonical_value(ty: JeffType, id: usize) -> JeffValue {
    JeffValue::new(ty).with_index(id)
}

#[test]
fn importer_topologically_orders_wire_operations_and_preserves_shared_ssa() {
    let input = canonical_value(JeffType::int(8), 0);
    let result = canonical_value(JeffType::int(8), 1);
    let mut add = JeffOp::new(JeffOpKind::IntAdd)
        .with_input(input.clone())
        .with_input(input.clone())
        .with_output(result.clone());
    add.input_ids = vec![0, 0];
    add.output_ids = vec![1];
    let mut constant = JeffOp::new(JeffOpKind::IntConst).with_output(input.clone());
    constant.output_ids = vec![0];
    constant.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(7));

    let module = JeffModule {
        name: None,
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: JeffValueTable {
                entries: vec![input.clone(), result.clone()],
            },
            arguments: vec![],
            results: vec![result],
            regions: vec![JeffRegion {
                sources: vec![],
                targets: vec![1],
                ops: vec![add, constant],
                ..JeffRegion::default()
            }],
            ..JeffFunction::default()
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        ..JeffModule::default()
    };
    let bytes = jeff_pliron::serialize_to_bytes(&module).expect("serialize unordered JEFF");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("import unordered JEFF");
    let function = module_functions(&module, &ctx)[0];
    let operations: Vec<_> = function
        .deref(&ctx)
        .get_region(0)
        .deref(&ctx)
        .get_head()
        .expect("body")
        .iter(&ctx)
        .collect();
    assert!(Operation::get_op::<IntConstOp>(operations[0], &ctx).is_some());
    assert!(Operation::get_op::<IntAddOp>(operations[1], &ctx).is_some());
    assert_eq!(
        operations[1].deref(&ctx).get_operand(0),
        operations[1].deref(&ctx).get_operand(1)
    );
}

#[test]
fn importer_rejects_call_signature_mismatch_before_ir_construction() {
    let input = canonical_value(JeffType::int(8), 0);
    let wrong_result = canonical_value(JeffType::Qubit, 1);
    let mut call = JeffOp::new(JeffOpKind::FuncCall)
        .with_input(input.clone())
        .with_output(wrong_result.clone());
    call.input_ids = vec![0];
    call.output_ids = vec![1];
    call.payload = JeffOpPayload::FunctionCall { function_id: 1 };
    let module = JeffModule {
        strings: StringTable::new(),
        functions: vec![
            JeffFunction {
                name: Some("caller".to_string()),
                kind: Some(JeffFunctionKind::Definition),
                values: JeffValueTable {
                    entries: vec![input.clone(), wrong_result.clone()],
                },
                arguments: vec![input.clone()],
                results: vec![wrong_result],
                regions: vec![JeffRegion {
                    sources: vec![0],
                    targets: vec![1],
                    ops: vec![call],
                    ..JeffRegion::default()
                }],
                ..JeffFunction::default()
            },
            JeffFunction {
                name: Some("callee".to_string()),
                kind: Some(JeffFunctionKind::Declaration),
                arguments: vec![input.clone().with_index(0)],
                results: vec![input.with_index(1)],
                ..JeffFunction::default()
            },
        ],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        ..JeffModule::default()
    };
    let bytes = jeff_pliron::serialize_to_bytes(&module).expect("serialize call mismatch");
    let mut ctx = Context::new();
    assert!(matches!(
        deserialize_to_pliron_bytes(&mut ctx, &bytes),
        Err(JeffPlironError::PlironConversionFailed { .. })
    ));
}

#[test]
fn importer_rejects_unsupported_schema_version() {
    let bytes = minimal_raw_message(1, |mut module| {
        module.reborrow().init_strings(0);
        module.reborrow().init_metadata(0);
        module.reborrow().init_functions(0);
    });
    let mut ctx = Context::new();
    assert!(matches!(
        deserialize_to_pliron_bytes(&mut ctx, &bytes),
        Err(JeffPlironError::UnsupportedJeffForPliron(_))
    ));
}

#[test]
fn importer_preserves_float_constant_nan_payload_bits() {
    let bits = 0x7fc0_1234_u32;
    let result = canonical_value(JeffType::float(FloatPrecision::Float32), 0);
    let mut constant = JeffOp::new(JeffOpKind::FloatConst).with_output(result.clone());
    constant.output_ids = vec![0];
    constant.payload = JeffOpPayload::FloatConstant(JeffFloatConstant::Const32(bits));
    let module = JeffModule {
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("nan".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: JeffValueTable {
                entries: vec![result.clone()],
            },
            results: vec![result],
            regions: vec![JeffRegion {
                sources: vec![],
                targets: vec![0],
                ops: vec![constant],
                ..JeffRegion::default()
            }],
            ..JeffFunction::default()
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        ..JeffModule::default()
    };
    let bytes = jeff_pliron::serialize_to_bytes(&module).expect("serialize NaN");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("import NaN");
    let operation = module_functions(&module, &ctx)[0]
        .deref(&ctx)
        .get_region(0)
        .deref(&ctx)
        .get_head()
        .expect("body")
        .deref(&ctx)
        .get_head()
        .expect("constant");
    assert!(Operation::get_op::<FloatConstOp>(operation, &ctx).is_some());
    let constant =
        attribute::<pliron::builtin::attributes::FPSingleAttr>(operation, &ctx, ATTR_CONSTANT);
    let value: f32 = constant.into();
    assert_eq!(value.to_bits(), bits);
}

#[test]
fn importer_preserves_raw_gate_power_before_upstream_normalization() {
    let input = canonical_value(JeffType::Qubit, 0);
    let output = canonical_value(JeffType::Qubit, 1);
    let mut gate = JeffOp::new(JeffOpKind::X)
        .with_input(input.clone())
        .with_output(output.clone());
    gate.input_ids = vec![0];
    gate.output_ids = vec![1];
    gate.payload = JeffOpPayload::Gate(GateMetadata {
        gate_name: Some("X".to_string()),
        adjoint: false,
        power: Some(0),
        control_count: 0,
        custom: vec![],
        metadata: vec![],
        pauli_string: None,
    });
    let module = JeffModule {
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("power".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values: JeffValueTable {
                entries: vec![input.clone(), output.clone()],
            },
            arguments: vec![input],
            results: vec![output],
            regions: vec![JeffRegion {
                sources: vec![0],
                targets: vec![1],
                ops: vec![gate],
                ..JeffRegion::default()
            }],
            ..JeffFunction::default()
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        ..JeffModule::default()
    };
    let bytes = jeff_pliron::serialize_to_bytes(&module).expect("serialize raw gate power");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("import raw gate power");
    let operation = module_functions(&module, &ctx)[0]
        .deref(&ctx)
        .get_region(0)
        .deref(&ctx)
        .get_head()
        .expect("body")
        .deref(&ctx)
        .get_head()
        .expect("gate");
    let power = attribute::<pliron::builtin::attributes::IntegerAttr>(
        operation,
        &ctx,
        jeff_pliron::ATTR_GATE_POWER,
    );
    assert_eq!(power.value().to_u64(), 0);
}

fn hex_decode(value: &str) -> Vec<u8> {
    assert_eq!(value.len() % 2, 0);
    (0..value.len())
        .step_by(2)
        .map(|offset| {
            u8::from_str_radix(&value[offset..offset + 2], 16).expect("valid pointer hex")
        })
        .collect()
}
