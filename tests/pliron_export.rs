use jeff::reader::ReadJeff;
use jeff_pliron::{
    ATTR_CONSTANT, ATTR_FUNCTION_ID, ATTR_FUNCTION_NAME, ATTR_FUNCTION_TYPE, ATTR_INPUT_IDS,
    ATTR_OUTPUT_IDS, ATTR_REGION_TARGET_IDS, ATTR_VALUE_METADATA, ATTR_VALUE_TYPES, FuncDefOp,
    IntConstOp, IntType, JeffPlironError, YieldOp, deserialize_to_pliron_bytes,
    serialize_pliron_to_bytes, serialize_pliron_to_file,
};
use pliron::{
    attribute::Attribute,
    basic_block::BasicBlock,
    builtin::{
        attributes::{IntegerAttr, StringAttr, TypeAttr, VecAttr},
        op_interfaces::SymbolOpInterface,
        ops::ModuleOp,
        types::{FunctionType, IntegerType, Signedness},
    },
    common_traits::Verify,
    context::Context,
    ident,
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    printable::Printable,
    utils::apint::{APInt, bw},
};

#[test]
fn pinned_fixture_exports_from_verified_pliron_ir() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let bytes = std::fs::read(fixture).expect("fixture bytes");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("fixture import");
    let exported = serialize_pliron_to_bytes(&ctx, &module).expect("Pliron export");
    jeff::Jeff::read(exported.as_slice()).expect("upstream JEFF reader");

    let again = serialize_pliron_to_bytes(&ctx, &module).expect("deterministic export");
    assert_eq!(exported, again);

    let mut roundtrip_ctx = Context::new();
    let roundtrip =
        deserialize_to_pliron_bytes(&mut roundtrip_ctx, &exported).expect("export re-import");
    assert_eq!(
        module.get_operation().deref(&ctx).disp(&ctx).to_string(),
        roundtrip
            .get_operation()
            .deref(&roundtrip_ctx)
            .disp(&roundtrip_ctx)
            .to_string()
    );
}

#[test]
fn importer_preserves_exact_raw_opaque_metadata_after_export() {
    let mut message = capnp::message::Builder::new_default();
    let mut module = message.init_root::<jeff::jeff_capnp::module::Builder>();
    module.set_version(0);
    module.set_version_minor(3);
    module.set_version_patch(1);
    module.set_entrypoint(0);
    let mut strings = module.reborrow().init_strings(2);
    strings.set(0, "duplicate");
    strings.set(1, "duplicate");
    let mut metadata = module.reborrow().init_metadata(1);
    let mut entry = metadata.reborrow().get(0);
    entry.set_name(1);
    let data = entry.init_value().initn_as::<capnp::data::Builder>(3);
    data.copy_from_slice(&[0, 1, 255]);
    let mut functions = module.reborrow().init_functions(1);
    let mut function = functions.reborrow().get(0);
    function.set_name(0);
    function.reborrow().init_metadata(0);
    let mut declaration = function.init_declaration();
    declaration.reborrow().init_inputs(0);
    declaration.reborrow().init_outputs(0);
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message).expect("raw JEFF");

    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("import raw JEFF");
    let exported = serialize_pliron_to_bytes(&ctx, &module).expect("export raw JEFF");
    jeff::Jeff::read(exported.as_slice()).expect("upstream reader");

    let mut slice = exported.as_slice();
    let output = capnp::serialize::read_message_from_flat_slice(
        &mut slice,
        capnp::message::ReaderOptions::new(),
    )
    .expect("raw export");
    let root = output
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .expect("module");
    let output_strings = root.get_strings().expect("strings");
    assert_eq!(output_strings.len(), 2);
    assert_eq!(
        output_strings.get(0).unwrap().to_str().unwrap(),
        "duplicate"
    );
    assert_eq!(
        output_strings.get(1).unwrap().to_str().unwrap(),
        "duplicate"
    );
    let metadata = root.get_metadata().expect("metadata");
    assert_eq!(metadata.len(), 1);
    assert_eq!(metadata.get(0).get_name(), 1);
    let payload = metadata
        .get(0)
        .get_value()
        .get_as::<capnp::data::Reader<'_>>()
        .expect("opaque data");
    assert_eq!(payload, &[0, 1, 255]);
    assert_eq!(root.get_functions().unwrap().get(0).get_name(), 0);
}

fn set_attr<T: Attribute>(
    operation: pliron::context::Ptr<Operation>,
    ctx: &Context,
    key: &str,
    value: T,
) {
    operation.deref_mut(ctx).attributes.set(
        Identifier::try_from(key).expect("valid attribute key"),
        value,
    );
}

fn uint_attr(ctx: &Context, width: u32, value: u64) -> IntegerAttr {
    IntegerAttr::new(
        IntegerType::get(ctx, width, Signedness::Unsigned),
        APInt::from_u64(value, bw(width as usize)),
    )
}

#[test]
fn directly_authored_pliron_ir_exports_to_jeff() {
    let mut ctx = Context::new();
    jeff_pliron::register_jeff_dialect(&mut ctx);
    let module = ModuleOp::new(&mut ctx, ident!("generated"));
    let int8: pliron::r#type::TypeHandle = IntType::get(&ctx, 8).into();
    let signature = FunctionType::get(&ctx, vec![], vec![int8]);
    let function = FuncDefOp::new(&mut ctx);
    function.set_symbol_name(&mut ctx, ident!("generated_func"));
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_NAME,
        StringAttr::new("generated".to_string()),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_ID,
        uint_attr(&ctx, 16, 0),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_TYPE,
        TypeAttr::new(signature.into()),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_VALUE_METADATA,
        VecAttr::new(vec![]),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_VALUE_TYPES,
        VecAttr::new(vec![]),
    );
    let block = BasicBlock::new(&mut ctx, Some(ident!("entry")), vec![]);
    block.insert_at_front(function.get_operation().deref(&ctx).get_region(0), &ctx);
    block.deref_mut(&ctx).attributes.set(
        Identifier::try_from(ATTR_REGION_TARGET_IDS).expect("valid target key"),
        VecAttr::new(vec![uint_attr(&ctx, 32, 0).into()]),
    );
    let constant = IntConstOp::new(&mut ctx, vec![], vec![int8], 0);
    set_attr(
        constant.get_operation(),
        &ctx,
        ATTR_CONSTANT,
        uint_attr(&ctx, 8, 42),
    );
    set_attr(
        constant.get_operation(),
        &ctx,
        ATTR_OUTPUT_IDS,
        VecAttr::new(vec![uint_attr(&ctx, 32, 0).into()]),
    );
    set_attr(
        constant.get_operation(),
        &ctx,
        ATTR_INPUT_IDS,
        VecAttr::new(vec![]),
    );
    constant.get_operation().insert_at_back(block, &ctx);
    let constant_result = constant.get_operation().deref(&ctx).get_result(0);
    let yield_op = YieldOp::new(&mut ctx, vec![constant_result]);
    set_attr(
        yield_op.get_operation(),
        &ctx,
        ATTR_INPUT_IDS,
        VecAttr::new(vec![uint_attr(&ctx, 32, 0).into()]),
    );
    set_attr(
        yield_op.get_operation(),
        &ctx,
        ATTR_OUTPUT_IDS,
        VecAttr::new(vec![]),
    );
    yield_op.get_operation().insert_at_back(block, &ctx);
    function.get_operation().insert_at_back(
        module
            .get_operation()
            .deref(&ctx)
            .get_region(0)
            .deref(&ctx)
            .get_head()
            .expect("module body"),
        &ctx,
    );
    module
        .verify(&ctx)
        .expect("generated Pliron module verifies");

    let bytes = serialize_pliron_to_bytes(&ctx, &module).expect("export generated IR");
    let jeff = jeff::Jeff::read(bytes.as_slice()).expect("upstream reads generated JEFF");
    assert_eq!(jeff.module().functions().count(), 1);
    let roundtrip = jeff_pliron::deserialize_from_bytes(&bytes).expect("semantic re-import");
    assert_eq!(roundtrip.functions[0].name.as_deref(), Some("generated"));
}

#[test]
fn exporter_rejects_two_pliron_values_with_the_same_explicit_jeff_id() {
    let mut ctx = Context::new();
    jeff_pliron::register_jeff_dialect(&mut ctx);
    let module = ModuleOp::new(&mut ctx, ident!("collision"));
    let int8: pliron::r#type::TypeHandle = IntType::get(&ctx, 8).into();
    let signature = FunctionType::get(&ctx, vec![], vec![int8, int8]);
    let function = FuncDefOp::new(&mut ctx);
    function.set_symbol_name(&mut ctx, ident!("collision_func"));
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_NAME,
        StringAttr::new("collision".into()),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_ID,
        uint_attr(&ctx, 16, 0),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_FUNCTION_TYPE,
        TypeAttr::new(signature.into()),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_VALUE_METADATA,
        VecAttr::new(vec![]),
    );
    set_attr(
        function.get_operation(),
        &ctx,
        ATTR_VALUE_TYPES,
        VecAttr::new(vec![]),
    );
    let block = BasicBlock::new(&mut ctx, Some(ident!("entry")), vec![]);
    block.insert_at_front(function.get_operation().deref(&ctx).get_region(0), &ctx);
    block.deref_mut(&ctx).attributes.set(
        Identifier::try_from(ATTR_REGION_TARGET_IDS).expect("valid target key"),
        VecAttr::new(vec![
            uint_attr(&ctx, 32, 0).into(),
            uint_attr(&ctx, 32, 0).into(),
        ]),
    );
    let first = IntConstOp::new(&mut ctx, vec![], vec![int8], 0);
    let second = IntConstOp::new(&mut ctx, vec![], vec![int8], 0);
    for op in [&first, &second] {
        set_attr(
            op.get_operation(),
            &ctx,
            ATTR_CONSTANT,
            uint_attr(&ctx, 8, 1),
        );
        set_attr(
            op.get_operation(),
            &ctx,
            ATTR_INPUT_IDS,
            VecAttr::new(vec![]),
        );
        set_attr(
            op.get_operation(),
            &ctx,
            ATTR_OUTPUT_IDS,
            VecAttr::new(vec![uint_attr(&ctx, 32, 0).into()]),
        );
        op.get_operation().insert_at_back(block, &ctx);
    }
    let yield_first = first.get_operation().deref(&ctx).get_result(0);
    let yield_second = second.get_operation().deref(&ctx).get_result(0);
    let yield_op = YieldOp::new(&mut ctx, vec![yield_first, yield_second]);
    set_attr(
        yield_op.get_operation(),
        &ctx,
        ATTR_INPUT_IDS,
        VecAttr::new(vec![
            uint_attr(&ctx, 32, 0).into(),
            uint_attr(&ctx, 32, 0).into(),
        ]),
    );
    set_attr(
        yield_op.get_operation(),
        &ctx,
        ATTR_OUTPUT_IDS,
        VecAttr::new(vec![]),
    );
    yield_op.get_operation().insert_at_back(block, &ctx);
    function.get_operation().insert_at_back(
        module
            .get_operation()
            .deref(&ctx)
            .get_region(0)
            .deref(&ctx)
            .get_head()
            .expect("module body"),
        &ctx,
    );
    module
        .verify(&ctx)
        .expect("individual operation verifiers accept the collision");
    assert!(matches!(
        serialize_pliron_to_bytes(&ctx, &module),
        Err(JeffPlironError::PlironConversionFailed { .. })
    ));
}

#[test]
fn exporter_rejects_unsupported_module_operation() {
    let mut ctx = Context::new();
    ModuleOp::register(&mut ctx);
    let module = ModuleOp::new(&mut ctx, ident!("bad"));
    let value = uint_attr(&ctx, 32, 1);
    let constant = pliron::builtin::ops::ConstantOp::new(&mut ctx, Box::new(value));
    constant.get_operation().insert_at_back(
        module
            .get_operation()
            .deref(&ctx)
            .get_region(0)
            .deref(&ctx)
            .get_head()
            .expect("module body"),
        &ctx,
    );
    assert!(matches!(
        serialize_pliron_to_bytes(&ctx, &module),
        Err(JeffPlironError::UnsupportedPlironForJeff(_))
    ));
}

#[test]
fn pliron_file_export_matches_byte_export() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let bytes = std::fs::read(fixture).expect("fixture bytes");
    let mut ctx = Context::new();
    let module = deserialize_to_pliron_bytes(&mut ctx, &bytes).expect("fixture import");
    let expected = serialize_pliron_to_bytes(&ctx, &module).expect("byte export");
    let path = std::env::temp_dir().join(format!("jeff_pliron_export_{}.jeff", std::process::id()));
    serialize_pliron_to_file(&ctx, &module, &path).expect("file export");
    let actual = std::fs::read(&path).expect("read exported file");
    std::fs::remove_file(path).expect("remove exported file");
    assert_eq!(actual, expected);
}
