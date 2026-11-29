use jeff::reader::ReadJeff;
use jeff_pliron::{
    ATTR_CONSTANT, ATTR_FUNCTION_ID, ATTR_FUNCTION_NAME, ATTR_FUNCTION_TYPE, ATTR_INPUT_IDS,
    ATTR_OUTPUT_IDS, ATTR_REGION_TARGET_IDS, ATTR_VALUE_METADATA, ATTR_VALUE_TYPES, FloatPrecision,
    FuncDefOp, GateMetadata, IntConstOp, IntType, JeffFloatArrayConstant, JeffFloatConstant,
    JeffFunction, JeffFunctionKind, JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule,
    JeffOp, JeffOpKind, JeffOpPayload, JeffPlironError, JeffRegion, JeffType, JeffValue,
    JeffValueTable, StringTable, YieldOp, deserialize_to_pliron_bytes, serialize_pliron_to_bytes,
    serialize_pliron_to_file,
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
    assert_raw_jeff_equal(&bytes, &exported);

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawRegion {
    sources: Vec<u32>,
    targets: Vec<u32>,
    metadata: Vec<RawMeta>,
    operations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawFunction {
    name: u16,
    metadata: Vec<RawMeta>,
    shape: RawFunctionShape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RawFunctionShape {
    Declaration {
        inputs: Vec<(String, Vec<RawMeta>)>,
        outputs: Vec<(String, Vec<RawMeta>)>,
    },
    Definition {
        values: Vec<(String, Vec<RawMeta>)>,
        body: RawRegion,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawMeta {
    name: u16,
    payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawModule {
    version: (u32, u32, u32),
    tool: Option<String>,
    tool_version: Option<String>,
    strings: Vec<String>,
    metadata: Vec<RawMeta>,
    entrypoint: u16,
    functions: Vec<RawFunction>,
    semantic: jeff_pliron::JeffModule,
}

fn assert_raw_jeff_equal(expected: &[u8], actual: &[u8]) {
    assert_eq!(
        raw_module_snapshot(expected),
        raw_module_snapshot(actual),
        "raw JEFF schema snapshot changed"
    );
}

fn raw_module_snapshot(bytes: &[u8]) -> RawModule {
    let mut slice = bytes;
    let message = capnp::serialize::read_message_from_flat_slice(
        &mut slice,
        capnp::message::ReaderOptions::new(),
    )
    .expect("read raw JEFF snapshot");
    assert!(slice.is_empty(), "snapshot input has trailing bytes");
    let module = message
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .expect("raw JEFF module");
    let strings = module.get_strings().expect("string table");
    let string_values = strings
        .iter()
        .map(|value| value.expect("string").to_str().expect("UTF-8").to_string())
        .collect();
    let mut semantic = jeff_pliron::deserialize_from_bytes(bytes).expect("semantic raw oracle");
    sort_semantic_operations(&mut semantic);
    RawModule {
        version: (
            module.get_version(),
            module.get_version_minor(),
            module.get_version_patch(),
        ),
        tool: module.has_tool().then(|| {
            module
                .get_tool()
                .expect("tool")
                .to_str()
                .expect("tool UTF-8")
                .to_string()
        }),
        tool_version: module.has_tool_version().then(|| {
            module
                .get_tool_version()
                .expect("tool version")
                .to_str()
                .expect("tool version UTF-8")
                .to_string()
        }),
        strings: string_values,
        metadata: raw_metadata(strings, module.get_metadata().expect("module metadata")),
        entrypoint: module.get_entrypoint(),
        functions: module
            .get_functions()
            .expect("functions")
            .iter()
            .map(|function| raw_function(strings, function))
            .collect(),
        semantic,
    }
}

fn raw_function(
    strings: capnp::text_list::Reader<'_>,
    function: jeff::jeff_capnp::function::Reader<'_>,
) -> RawFunction {
    RawFunction {
        name: function.get_name(),
        metadata: raw_metadata(strings, function.get_metadata().expect("function metadata")),
        shape: match function.which().expect("function union") {
            jeff::jeff_capnp::function::Which::Declaration(declaration) => {
                RawFunctionShape::Declaration {
                    inputs: raw_values(
                        strings,
                        declaration.get_inputs().expect("declaration inputs"),
                    ),
                    outputs: raw_values(
                        strings,
                        declaration.get_outputs().expect("declaration outputs"),
                    ),
                }
            }
            jeff::jeff_capnp::function::Which::Definition(definition) => {
                RawFunctionShape::Definition {
                    values: raw_values(strings, definition.get_values().expect("value table")),
                    body: raw_region(strings, definition.get_body().expect("function body")),
                }
            }
        },
    }
}

fn raw_values(
    strings: capnp::text_list::Reader<'_>,
    values: capnp::struct_list::Reader<'_, jeff::jeff_capnp::value::Owned>,
) -> Vec<(String, Vec<RawMeta>)> {
    values
        .iter()
        .map(|value| {
            let ty = value.get_type().expect("value type");
            (
                raw_type(ty),
                raw_metadata(strings, value.get_metadata().expect("value metadata")),
            )
        })
        .collect()
}

fn raw_region(
    strings: capnp::text_list::Reader<'_>,
    region: jeff::jeff_capnp::region::Reader<'_>,
) -> RawRegion {
    let mut operations: Vec<_> = region
        .get_operations()
        .expect("region operations")
        .iter()
        .map(|operation| raw_operation(strings, operation))
        .collect();
    operations.sort();
    RawRegion {
        sources: region.get_sources().expect("sources").iter().collect(),
        targets: region.get_targets().expect("targets").iter().collect(),
        metadata: raw_metadata(strings, region.get_metadata().expect("region metadata")),
        operations,
    }
}

fn raw_operation(
    strings: capnp::text_list::Reader<'_>,
    operation: jeff::jeff_capnp::op::Reader<'_>,
) -> String {
    let instruction = operation.get_instruction();
    let payload = match instruction.which().expect("instruction union") {
        jeff::jeff_capnp::op::instruction::Which::Qubit(qubit) => {
            raw_qubit_instruction(qubit.expect("qubit instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::Scf(scf) => {
            let scf = scf.expect("SCF instruction");
            match scf.which().expect("SCF union") {
                jeff::jeff_capnp::scf_op::Which::Switch(switch) => {
                    let branches: Vec<_> = switch
                        .get_branches()
                        .expect("branches")
                        .iter()
                        .map(|branch| raw_region(strings, branch))
                        .collect();
                    let default = switch
                        .has_default()
                        .then(|| raw_region(strings, switch.get_default().expect("default")));
                    format!("switch({branches:?},{default:?})")
                }
                jeff::jeff_capnp::scf_op::Which::For(region) => {
                    format!(
                        "for({:?})",
                        raw_region(strings, region.expect("for region"))
                    )
                }

                jeff::jeff_capnp::scf_op::Which::While(while_op) => format!(
                    "while({:?},{:?})",
                    raw_region(strings, while_op.get_before().expect("before")),
                    raw_region(strings, while_op.get_after().expect("after"))
                ),
            }
        }
        jeff::jeff_capnp::op::instruction::Which::Qureg(qureg) => {
            raw_qureg_instruction(qureg.expect("qureg instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::Int(int) => {
            raw_int_instruction(int.expect("int instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::IntArray(array) => {
            raw_int_array_instruction(array.expect("int-array instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::Float(float) => {
            raw_float_instruction(float.expect("float instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::FloatArray(array) => {
            raw_float_array_instruction(array.expect("float-array instruction"))
        }
        jeff::jeff_capnp::op::instruction::Which::Func(function) => {
            format!(
                "func-call({})",
                function.expect("function call").get_func_call()
            )
        }
    };
    format!(
        "inputs={:?};outputs={:?};metadata={:?};instruction={payload}",
        operation
            .get_inputs()
            .expect("operation inputs")
            .iter()
            .collect::<Vec<_>>(),
        operation
            .get_outputs()
            .expect("operation outputs")
            .iter()
            .collect::<Vec<_>>(),
        raw_metadata(
            strings,
            operation.get_metadata().expect("operation metadata")
        )
    )
}

fn raw_qubit_instruction(qubit: jeff::jeff_capnp::qubit_op::Reader<'_>) -> String {
    match qubit.which().expect("qubit union") {
        jeff::jeff_capnp::qubit_op::Which::Alloc(_) => "alloc".to_string(),
        jeff::jeff_capnp::qubit_op::Which::Free(_) => "free".to_string(),
        jeff::jeff_capnp::qubit_op::Which::FreeZero(_) => "free-zero".to_string(),
        jeff::jeff_capnp::qubit_op::Which::Measure(_) => "measure".to_string(),
        jeff::jeff_capnp::qubit_op::Which::MeasureNd(_) => "measure-nd".to_string(),
        jeff::jeff_capnp::qubit_op::Which::Reset(_) => "reset".to_string(),
        jeff::jeff_capnp::qubit_op::Which::Gate(gate) => {
            let gate = gate.expect("gate");
            let payload = match gate.which().expect("gate union") {
                jeff::jeff_capnp::qubit_gate::Which::WellKnown(gate) => {
                    format!("well-known-{:?}", gate.expect("well-known gate"))
                }

                jeff::jeff_capnp::qubit_gate::Which::Custom(custom) => format!(
                    "custom(index={},qubits={},params={})",
                    custom.get_name(),
                    custom.get_num_qubits(),
                    custom.get_num_params()
                ),
                jeff::jeff_capnp::qubit_gate::Which::Ppr(ppr) => format!(
                    "ppr({:?})",
                    ppr.get_pauli_string()
                        .expect("PPR string")
                        .iter()
                        .map(|pauli| pauli.expect("Pauli"))
                        .collect::<Vec<_>>()
                ),
            };
            format!(
                "gate(control={},adjoint={},power={};{})",
                gate.get_control_qubits(),
                gate.get_adjoint(),
                gate.get_power(),
                payload
            )
        }
    }
}

fn raw_qureg_instruction(qureg: jeff::jeff_capnp::qureg_op::Reader<'_>) -> String {
    match qureg.which().expect("qureg union") {
        jeff::jeff_capnp::qureg_op::Which::Alloc(_) => "qureg-alloc",
        jeff::jeff_capnp::qureg_op::Which::Free(_) => "qureg-free",
        jeff::jeff_capnp::qureg_op::Which::FreeZero(_) => "qureg-free-zero",
        jeff::jeff_capnp::qureg_op::Which::ExtractIndex(_) => "qureg-extract-index",
        jeff::jeff_capnp::qureg_op::Which::InsertIndex(_) => "qureg-insert-index",
        jeff::jeff_capnp::qureg_op::Which::ExtractSlice(_) => "qureg-extract-slice",
        jeff::jeff_capnp::qureg_op::Which::InsertSlice(_) => "qureg-insert-slice",
        jeff::jeff_capnp::qureg_op::Which::Length(_) => "qureg-length",
        jeff::jeff_capnp::qureg_op::Which::Split(_) => "qureg-split",
        jeff::jeff_capnp::qureg_op::Which::Join(_) => "qureg-join",
        jeff::jeff_capnp::qureg_op::Which::Create(_) => "qureg-create",
    }
    .to_string()
}

fn raw_int_instruction(int: jeff::jeff_capnp::int_op::Reader<'_>) -> String {
    match int.which().expect("int union") {
        jeff::jeff_capnp::int_op::Which::Const1(value) => format!("int-const1({value})"),
        jeff::jeff_capnp::int_op::Which::Const8(value) => format!("int-const8({value})"),
        jeff::jeff_capnp::int_op::Which::Const16(value) => format!("int-const16({value})"),
        jeff::jeff_capnp::int_op::Which::Const32(value) => format!("int-const32({value})"),
        jeff::jeff_capnp::int_op::Which::Const64(value) => format!("int-const64({value})"),
        jeff::jeff_capnp::int_op::Which::Add(_) => "int-add".to_string(),
        jeff::jeff_capnp::int_op::Which::Sub(_) => "int-sub".to_string(),
        jeff::jeff_capnp::int_op::Which::Mul(_) => "int-mul".to_string(),
        jeff::jeff_capnp::int_op::Which::DivS(_) => "int-divs".to_string(),
        jeff::jeff_capnp::int_op::Which::DivU(_) => "int-divu".to_string(),
        jeff::jeff_capnp::int_op::Which::Pow(_) => "int-pow".to_string(),
        jeff::jeff_capnp::int_op::Which::And(_) => "int-and".to_string(),
        jeff::jeff_capnp::int_op::Which::Or(_) => "int-or".to_string(),
        jeff::jeff_capnp::int_op::Which::Xor(_) => "int-xor".to_string(),
        jeff::jeff_capnp::int_op::Which::Select(_) => "int-select".to_string(),
        jeff::jeff_capnp::int_op::Which::Not(_) => "int-not".to_string(),
        jeff::jeff_capnp::int_op::Which::MinS(_) => "int-mins".to_string(),
        jeff::jeff_capnp::int_op::Which::MinU(_) => "int-minu".to_string(),
        jeff::jeff_capnp::int_op::Which::MaxS(_) => "int-maxs".to_string(),
        jeff::jeff_capnp::int_op::Which::MaxU(_) => "int-maxu".to_string(),
        jeff::jeff_capnp::int_op::Which::Eq(_) => "int-eq".to_string(),
        jeff::jeff_capnp::int_op::Which::LtS(_) => "int-lts".to_string(),
        jeff::jeff_capnp::int_op::Which::LteS(_) => "int-ltes".to_string(),
        jeff::jeff_capnp::int_op::Which::LtU(_) => "int-ltu".to_string(),
        jeff::jeff_capnp::int_op::Which::LteU(_) => "int-lteu".to_string(),
        jeff::jeff_capnp::int_op::Which::Abs(_) => "int-abs".to_string(),
        jeff::jeff_capnp::int_op::Which::RemS(_) => "int-rems".to_string(),
        jeff::jeff_capnp::int_op::Which::RemU(_) => "int-remu".to_string(),
        jeff::jeff_capnp::int_op::Which::Shl(_) => "int-shl".to_string(),
        jeff::jeff_capnp::int_op::Which::Shr(_) => "int-shr".to_string(),
        jeff::jeff_capnp::int_op::Which::ExtS(_) => "int-exts".to_string(),
        jeff::jeff_capnp::int_op::Which::ExtU(_) => "int-extu".to_string(),
        jeff::jeff_capnp::int_op::Which::Trunc(_) => "int-trunc".to_string(),
        jeff::jeff_capnp::int_op::Which::ToFloatS(_) => "int-to-floats".to_string(),
        jeff::jeff_capnp::int_op::Which::ToFloatU(_) => "int-to-floatu".to_string(),
    }
    .to_string()
}

fn raw_int_array_instruction(array: jeff::jeff_capnp::int_array_op::Reader<'_>) -> String {
    match array.which().expect("int-array union") {
        jeff::jeff_capnp::int_array_op::Which::Const1(values) => {
            format!(
                "int-array-const1({:?})",
                values.expect("values").iter().collect::<Vec<_>>()
            )
        }
        jeff::jeff_capnp::int_array_op::Which::Const8(values) => {
            format!(
                "int-array-const8({:?})",
                values.expect("values").iter().collect::<Vec<_>>()
            )
        }
        jeff::jeff_capnp::int_array_op::Which::Const16(values) => {
            format!(
                "int-array-const16({:?})",
                values.expect("values").iter().collect::<Vec<_>>()
            )
        }
        jeff::jeff_capnp::int_array_op::Which::Const32(values) => {
            format!(
                "int-array-const32({:?})",
                values.expect("values").iter().collect::<Vec<_>>()
            )
        }
        jeff::jeff_capnp::int_array_op::Which::Const64(values) => {
            format!(
                "int-array-const64({:?})",
                values.expect("values").iter().collect::<Vec<_>>()
            )
        }
        jeff::jeff_capnp::int_array_op::Which::Zero(bits) => format!("int-array-zero({bits})"),
        jeff::jeff_capnp::int_array_op::Which::GetIndex(_) => "int-array-get".to_string(),
        jeff::jeff_capnp::int_array_op::Which::SetIndex(_) => "int-array-set".to_string(),
        jeff::jeff_capnp::int_array_op::Which::Length(_) => "int-array-length".to_string(),
        jeff::jeff_capnp::int_array_op::Which::Create(_) => "int-array-create".to_string(),
    }
}

fn raw_float_instruction(float: jeff::jeff_capnp::float_op::Reader<'_>) -> String {
    match float.which().expect("float union") {
        jeff::jeff_capnp::float_op::Which::Const32(value) => {
            format!("float-const32({:08x})", value.to_bits())
        }
        jeff::jeff_capnp::float_op::Which::Const64(value) => {
            format!("float-const64({:016x})", value.to_bits())
        }
        jeff::jeff_capnp::float_op::Which::Add(_) => "float-add".to_string(),
        jeff::jeff_capnp::float_op::Which::Sub(_) => "float-sub".to_string(),
        jeff::jeff_capnp::float_op::Which::Mul(_) => "float-mul".to_string(),
        jeff::jeff_capnp::float_op::Which::Div(_) => "float-div".to_string(),
        jeff::jeff_capnp::float_op::Which::Pow(_) => "float-pow".to_string(),
        jeff::jeff_capnp::float_op::Which::Eq(_) => "float-eq".to_string(),
        jeff::jeff_capnp::float_op::Which::Lt(_) => "float-lt".to_string(),
        jeff::jeff_capnp::float_op::Which::Lte(_) => "float-lte".to_string(),
        jeff::jeff_capnp::float_op::Which::Sqrt(_) => "float-sqrt".to_string(),
        jeff::jeff_capnp::float_op::Which::Abs(_) => "float-abs".to_string(),
        jeff::jeff_capnp::float_op::Which::Ceil(_) => "float-ceil".to_string(),
        jeff::jeff_capnp::float_op::Which::Floor(_) => "float-floor".to_string(),
        jeff::jeff_capnp::float_op::Which::IsNan(_) => "float-is-nan".to_string(),
        jeff::jeff_capnp::float_op::Which::IsInf(_) => "float-is-inf".to_string(),
        jeff::jeff_capnp::float_op::Which::Exp(_) => "float-exp".to_string(),
        jeff::jeff_capnp::float_op::Which::Log(_) => "float-log".to_string(),
        jeff::jeff_capnp::float_op::Which::Sin(_) => "float-sin".to_string(),
        jeff::jeff_capnp::float_op::Which::Cos(_) => "float-cos".to_string(),
        jeff::jeff_capnp::float_op::Which::Tan(_) => "float-tan".to_string(),
        jeff::jeff_capnp::float_op::Which::Asin(_) => "float-asin".to_string(),
        jeff::jeff_capnp::float_op::Which::Acos(_) => "float-acos".to_string(),
        jeff::jeff_capnp::float_op::Which::Atan(_) => "float-atan".to_string(),
        jeff::jeff_capnp::float_op::Which::Atan2(_) => "float-atan2".to_string(),
        jeff::jeff_capnp::float_op::Which::Sinh(_) => "float-sinh".to_string(),
        jeff::jeff_capnp::float_op::Which::Cosh(_) => "float-cosh".to_string(),
        jeff::jeff_capnp::float_op::Which::Tanh(_) => "float-tanh".to_string(),
        jeff::jeff_capnp::float_op::Which::Asinh(_) => "float-asinh".to_string(),
        jeff::jeff_capnp::float_op::Which::Acosh(_) => "float-acosh".to_string(),
        jeff::jeff_capnp::float_op::Which::Atanh(_) => "float-atanh".to_string(),
        jeff::jeff_capnp::float_op::Which::Max(_) => "float-max".to_string(),
        jeff::jeff_capnp::float_op::Which::Min(_) => "float-min".to_string(),
        jeff::jeff_capnp::float_op::Which::Select(_) => "float-select".to_string(),
        jeff::jeff_capnp::float_op::Which::Ext(_) => "float-ext".to_string(),
        jeff::jeff_capnp::float_op::Which::Trunc(_) => "float-trunc".to_string(),
        jeff::jeff_capnp::float_op::Which::ToSInt(_) => "float-to-sint".to_string(),
        jeff::jeff_capnp::float_op::Which::ToUInt(_) => "float-to-uint".to_string(),
    }
    .to_string()
}

fn raw_float_array_instruction(array: jeff::jeff_capnp::float_array_op::Reader<'_>) -> String {
    match array.which().expect("float-array union") {
        jeff::jeff_capnp::float_array_op::Which::Const32(values) => format!(
            "float-array-const32({:?})",
            values
                .expect("values")
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>()
        ),
        jeff::jeff_capnp::float_array_op::Which::Const64(values) => format!(
            "float-array-const64({:?})",
            values
                .expect("values")
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>()
        ),
        jeff::jeff_capnp::float_array_op::Which::Zero(precision) => {
            format!("float-array-zero({:?})", precision.expect("precision"))
        }
        jeff::jeff_capnp::float_array_op::Which::GetIndex(_) => "float-array-get".to_string(),
        jeff::jeff_capnp::float_array_op::Which::SetIndex(_) => "float-array-set".to_string(),
        jeff::jeff_capnp::float_array_op::Which::Length(_) => "float-array-length".to_string(),
        jeff::jeff_capnp::float_array_op::Which::Create(_) => "float-array-create".to_string(),
    }
}

fn raw_type(ty: jeff::jeff_capnp::type_::Reader<'_>) -> String {
    match ty.which().expect("type union") {
        jeff::jeff_capnp::type_::Which::Qubit(_) => "qubit".to_string(),
        jeff::jeff_capnp::type_::Which::Qureg(length) => match length.which().expect("length") {
            jeff::jeff_capnp::type_::qureg::Which::Dynamic(_) => "qureg<dynamic>".to_string(),
            jeff::jeff_capnp::type_::qureg::Which::Static(length) => {
                format!("qureg<{length}>")
            }
        },
        jeff::jeff_capnp::type_::Which::Int(bits) => format!("int<{bits}>"),
        jeff::jeff_capnp::type_::Which::IntArray(array) => {
            format!(
                "int-array<{},{:?}>",
                array.get_bitwidth(),
                match array.get_length().which().expect("array length") {
                    jeff::jeff_capnp::type_::int_array::length::Which::Dynamic(_) => None,
                    jeff::jeff_capnp::type_::int_array::length::Which::Static(length) =>
                        Some(length),
                }
            )
        }
        jeff::jeff_capnp::type_::Which::Float(precision) => {
            format!("float<{:?}>", precision.expect("precision"))
        }
        jeff::jeff_capnp::type_::Which::FloatArray(array) => format!(
            "float-array<{:?},{:?}>",
            array.get_precision(),
            match array.get_length().which().expect("array length") {
                jeff::jeff_capnp::type_::float_array::length::Which::Dynamic(_) => None,
                jeff::jeff_capnp::type_::float_array::length::Which::Static(length) => Some(length),
            }
        ),
    }
}

fn sort_semantic_operations(module: &mut jeff_pliron::JeffModule) {
    fn sort_region(region: &mut jeff_pliron::JeffRegion) {
        region.ops.sort_by_key(|operation| format!("{operation:?}"));
        for operation in &mut region.ops {
            match &mut operation.payload {
                jeff_pliron::JeffOpPayload::Switch {
                    branches,
                    default_branch,
                } => {
                    for branch in branches {
                        sort_region(branch);
                    }
                    if let Some(default) = default_branch {
                        sort_region(default);
                    }
                }
                jeff_pliron::JeffOpPayload::For { region } => sort_region(region),
                jeff_pliron::JeffOpPayload::While { before, after } => {
                    sort_region(before);
                    sort_region(after);
                }
                _ => {}
            }
        }
    }
    for function in &mut module.functions {
        for region in &mut function.regions {
            sort_region(region);
        }
    }
}

fn raw_metadata(
    strings: capnp::text_list::Reader<'_>,
    metadata: capnp::struct_list::Reader<'_, jeff::jeff_capnp::meta::Owned>,
) -> Vec<RawMeta> {
    metadata
        .iter()
        .map(|entry| {
            let name = entry.get_name();
            strings
                .get(u32::from(name))
                .expect("metadata name")
                .to_str()
                .expect("metadata name UTF-8");
            RawMeta {
                name,
                payload: any_pointer_snapshot(entry.get_value()),
            }
        })
        .collect()
}

fn any_pointer_snapshot(pointer: capnp::any_pointer::Reader<'_>) -> Vec<u8> {
    let mut message = capnp::message::Builder::new_default();
    message
        .set_root_canonical::<capnp::any_pointer::Owned>(pointer)
        .expect("snapshot AnyPointer");
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message).expect("serialize AnyPointer");
    bytes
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

fn value(ty: JeffType, id: usize) -> JeffValue {
    JeffValue::new(ty).with_index(id)
}

fn sample_operation(kind: JeffOpKind) -> (Vec<JeffType>, Vec<JeffType>, JeffOpPayload) {
    let q = JeffType::Qubit;
    let qr = JeffType::qureg(Some(4));
    let i1 = JeffType::int(1);
    let i8 = JeffType::int(8);
    let i32 = JeffType::int(32);
    let i64 = JeffType::int(64);
    let fp32 = JeffType::float(FloatPrecision::Float32);
    let fp64 = JeffType::float(FloatPrecision::Float64);
    let ia8 = JeffType::int_array(8, Some(4));
    let fa64 = JeffType::float_array(FloatPrecision::Float64, Some(4));
    let gate = || {
        JeffOpPayload::Gate(GateMetadata {
            gate_name: None,
            adjoint: true,
            power: Some(2),
            control_count: 0,
            custom: vec![],
            metadata: vec![],
            pauli_string: None,
        })
    };
    match kind {
        JeffOpKind::QubitAlloc => (vec![], vec![q.clone()], JeffOpPayload::None),
        JeffOpKind::QubitFree | JeffOpKind::QubitFreeZero => {
            (vec![q.clone()], vec![], JeffOpPayload::None)
        }
        JeffOpKind::QubitMeasure => (vec![q.clone()], vec![i1.clone()], JeffOpPayload::None),
        JeffOpKind::QubitMeasureNd => (
            vec![q.clone()],
            vec![q.clone(), i1.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QubitReset => (vec![q.clone()], vec![q.clone()], JeffOpPayload::None),
        JeffOpKind::GPhase => (vec![fp64.clone()], vec![], gate()),
        JeffOpKind::I
        | JeffOpKind::X
        | JeffOpKind::Y
        | JeffOpKind::Z
        | JeffOpKind::S
        | JeffOpKind::T
        | JeffOpKind::H => (vec![q.clone()], vec![q.clone()], gate()),
        JeffOpKind::R1 | JeffOpKind::Rx | JeffOpKind::Ry | JeffOpKind::Rz => {
            (vec![q.clone(), fp64.clone()], vec![q.clone()], gate())
        }
        JeffOpKind::U => (
            vec![q.clone(), fp64.clone(), fp64.clone(), fp64.clone()],
            vec![q.clone()],
            gate(),
        ),
        JeffOpKind::Swap => (
            vec![q.clone(), q.clone()],
            vec![q.clone(), q.clone()],
            gate(),
        ),
        JeffOpKind::Ppr => (
            vec![q.clone(), q.clone(), fp64.clone()],
            vec![q.clone(), q.clone()],
            JeffOpPayload::Gate(GateMetadata {
                gate_name: Some("ppr".to_string()),
                adjoint: false,
                power: Some(1),
                control_count: 0,
                custom: vec![],
                metadata: vec![],
                pauli_string: Some("XZ".to_string()),
            }),
        ),
        JeffOpKind::Custom => (
            vec![q.clone(), q.clone(), fp64.clone()],
            vec![q.clone(), q.clone()],
            JeffOpPayload::Gate(GateMetadata {
                gate_name: Some("custom".to_string()),
                adjoint: false,
                power: Some(1),
                control_count: 0,
                custom: vec!["custom".to_string(), "2".to_string(), "1".to_string()],
                metadata: vec![],
                pauli_string: None,
            }),
        ),
        JeffOpKind::QuregAlloc => (vec![i32.clone()], vec![qr.clone()], JeffOpPayload::None),
        JeffOpKind::QuregFree | JeffOpKind::QuregFreeZero => {
            (vec![qr.clone()], vec![], JeffOpPayload::None)
        }
        JeffOpKind::QuregExtractIndex => (
            vec![qr.clone(), i32.clone()],
            vec![qr.clone(), q.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregInsertIndex => (
            vec![qr.clone(), i32.clone(), q.clone()],
            vec![qr.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregExtractSlice => (
            vec![qr.clone(), i32.clone(), i32.clone()],
            vec![qr.clone(), qr.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregInsertSlice => (
            vec![qr.clone(), i32.clone(), qr.clone()],
            vec![qr.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregLength => (
            vec![qr.clone()],
            vec![qr.clone(), i32.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregSplit => (
            vec![qr.clone(), i32.clone()],
            vec![qr.clone(), qr.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregJoin => (
            vec![qr.clone(), qr.clone()],
            vec![qr.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::QuregCreate => (vec![q.clone(), q.clone()], vec![qr], JeffOpPayload::None),
        JeffOpKind::IntConst => (
            vec![],
            vec![i8.clone()],
            JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const8(0x81)),
        ),
        JeffOpKind::IntNot | JeffOpKind::IntAbs => {
            (vec![i8.clone()], vec![i8.clone()], JeffOpPayload::None)
        }
        JeffOpKind::IntEq
        | JeffOpKind::IntLtS
        | JeffOpKind::IntLteS
        | JeffOpKind::IntLtU
        | JeffOpKind::IntLteU => (
            vec![i8.clone(), i8.clone()],
            vec![i1.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::IntSelect => (
            vec![i1.clone(), i8.clone(), i8.clone()],
            vec![i8.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::IntExtS | JeffOpKind::IntExtU => {
            (vec![i8.clone()], vec![i64.clone()], JeffOpPayload::None)
        }
        JeffOpKind::IntTrunc => (vec![i64.clone()], vec![i32.clone()], JeffOpPayload::None),
        JeffOpKind::IntToFloatS | JeffOpKind::IntToFloatU => {
            (vec![i32.clone()], vec![fp64.clone()], JeffOpPayload::None)
        }
        JeffOpKind::IntArrayConst => (
            vec![],
            vec![ia8.clone()],
            JeffOpPayload::IntegerArrayConstant(JeffIntegerArrayConstant::Const8(vec![1, 2, 3, 4])),
        ),
        JeffOpKind::IntArrayZero => (
            vec![i32.clone()],
            vec![ia8.clone()],
            JeffOpPayload::IntegerArrayZero { bits: 8 },
        ),
        JeffOpKind::IntArrayGetIndex => (
            vec![ia8.clone(), i32.clone()],
            vec![i8.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::IntArraySetIndex => (
            vec![ia8.clone(), i32.clone(), i8.clone()],
            vec![ia8.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::IntArrayLength => (vec![ia8.clone()], vec![i32.clone()], JeffOpPayload::None),
        JeffOpKind::IntArrayCreate => (
            vec![i8.clone(), i8.clone(), i8.clone(), i8.clone()],
            vec![ia8],
            JeffOpPayload::None,
        ),
        JeffOpKind::FloatConst => (
            vec![],
            vec![fp64.clone()],
            JeffOpPayload::FloatConstant(JeffFloatConstant::Const64(
                f64::from_bits(0x7ff8_0000_0000_1234).to_bits(),
            )),
        ),
        JeffOpKind::FloatAdd
        | JeffOpKind::FloatSub
        | JeffOpKind::FloatMul
        | JeffOpKind::FloatDiv
        | JeffOpKind::FloatPow
        | JeffOpKind::FloatAtan2
        | JeffOpKind::FloatMax
        | JeffOpKind::FloatMin => (
            vec![fp64.clone(), fp64.clone()],
            vec![fp64.clone()],
            JeffOpPayload::None,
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
        | JeffOpKind::FloatAtanh => (vec![fp64.clone()], vec![fp64.clone()], JeffOpPayload::None),
        JeffOpKind::FloatEq | JeffOpKind::FloatLt | JeffOpKind::FloatLte => (
            vec![fp64.clone(), fp64.clone()],
            vec![i1.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::FloatIsNan | JeffOpKind::FloatIsInf => {
            (vec![fp64.clone()], vec![i1.clone()], JeffOpPayload::None)
        }
        JeffOpKind::FloatSelect => (
            vec![i1, fp64.clone(), fp64.clone()],
            vec![fp64.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::FloatExt => (vec![fp32], vec![fp64.clone()], JeffOpPayload::None),
        JeffOpKind::FloatTrunc => (vec![fp64.clone()], vec![fp32], JeffOpPayload::None),
        JeffOpKind::FloatToSInt | JeffOpKind::FloatToUInt => {
            (vec![fp64.clone()], vec![i64], JeffOpPayload::None)
        }
        JeffOpKind::FloatArrayConst => (
            vec![],
            vec![fa64.clone()],
            JeffOpPayload::FloatArrayConstant(JeffFloatArrayConstant::Const64(vec![
                1.0f64.to_bits(),
                (-0.0f64).to_bits(),
                f64::NAN.to_bits(),
                f64::INFINITY.to_bits(),
            ])),
        ),
        JeffOpKind::FloatArrayZero => (
            vec![i32.clone()],
            vec![fa64.clone()],
            JeffOpPayload::FloatArrayZero {
                precision: FloatPrecision::Float64,
            },
        ),
        JeffOpKind::FloatArrayGetIndex => (
            vec![fa64.clone(), i32.clone()],
            vec![fp64.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::FloatArraySetIndex => (
            vec![fa64.clone(), i32.clone(), fp64.clone()],
            vec![fa64.clone()],
            JeffOpPayload::None,
        ),
        JeffOpKind::FloatArrayLength => (vec![fa64.clone()], vec![i32], JeffOpPayload::None),
        JeffOpKind::FloatArrayCreate => (
            vec![fp64.clone(), fp64.clone(), fp64.clone(), fp64.clone()],
            vec![fa64],
            JeffOpPayload::None,
        ),
        JeffOpKind::FuncCall => (
            vec![i8.clone()],
            vec![i8.clone()],
            JeffOpPayload::FunctionCall { function_id: 1 },
        ),
        JeffOpKind::ScfSwitch | JeffOpKind::ScfFor | JeffOpKind::ScfWhile => {
            panic!("SCF kinds are tested separately")
        }
        JeffOpKind::IntDiv | JeffOpKind::IntCmp | JeffOpKind::FloatCmp => {
            panic!("compatibility alias")
        }
        _ => (vec![i8.clone(), i8.clone()], vec![i8], JeffOpPayload::None),
    }
}

#[test]
fn every_non_scf_wire_operation_survives_pliron_conversion() {
    for kind in jeff_pliron::CANONICAL_OPERATION_KINDS
        .iter()
        .copied()
        .filter(|kind| {
            !matches!(
                kind,
                JeffOpKind::ScfSwitch | JeffOpKind::ScfFor | JeffOpKind::ScfWhile
            )
        })
    {
        let (input_types, output_types, payload) = sample_operation(kind);
        let mut operation = JeffOp::new(kind);
        for ty in &input_types {
            let id = operation.inputs.len();
            operation.inputs.push(value(ty.clone(), id));
            operation.input_ids.push(id);
        }
        for ty in &output_types {
            let id = input_types.len() + operation.outputs.len();
            operation.outputs.push(value(ty.clone(), id));
            operation.output_ids.push(id);
        }
        operation.payload = payload;

        let inputs: Vec<_> = input_types
            .iter()
            .enumerate()
            .map(|(id, ty)| value(ty.clone(), id))
            .collect();
        let outputs: Vec<_> = output_types
            .iter()
            .enumerate()
            .map(|(offset, ty)| value(ty.clone(), input_types.len() + offset))
            .collect();
        let values = JeffValueTable {
            entries: inputs.iter().chain(&outputs).cloned().collect(),
        };
        let function = JeffFunction {
            name: Some("main".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: inputs.clone(),
            results: outputs.clone(),
            regions: vec![JeffRegion {
                sources: operation.input_ids.clone(),
                targets: operation.output_ids.clone(),
                ops: vec![operation],
                ..JeffRegion::default()
            }],
            ..JeffFunction::default()
        };
        let mut functions = vec![function];
        if kind == JeffOpKind::FuncCall {
            functions.push(JeffFunction {
                name: Some("callee".to_string()),
                kind: Some(JeffFunctionKind::Declaration),
                arguments: inputs,
                results: outputs,
                ..JeffFunction::default()
            });
        }
        let module = JeffModule {
            strings: StringTable::new(),
            functions,
            version: Some(semver::Version::new(0, 3, 1)),
            entrypoint: Some(0),
            ..JeffModule::default()
        };
        let original = jeff_pliron::serialize_to_bytes(&module)
            .unwrap_or_else(|error| panic!("{kind:?} failed semantic serialization: {error}"));
        let mut ctx = Context::new();
        let pliron = deserialize_to_pliron_bytes(&mut ctx, &original)
            .unwrap_or_else(|error| panic!("{kind:?} failed Pliron import: {error}"));
        let exported = serialize_pliron_to_bytes(&ctx, &pliron)
            .unwrap_or_else(|error| panic!("{kind:?} failed Pliron export: {error}"));
        assert_raw_jeff_equal(&original, &exported);
    }
}

#[test]
fn every_scf_variant_preserves_nested_raw_regions() {
    let i32 = JeffType::int(32);
    let i1 = JeffType::int(1);
    let mut constants = Vec::new();
    for id in 0..4 {
        let mut operation = JeffOp::new(JeffOpKind::IntConst).with_output(value(i32.clone(), id));
        operation.output_ids = vec![id];
        operation.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const32(id as u32));
        constants.push(operation);
    }

    let mut switch = JeffOp::new(JeffOpKind::ScfSwitch).with_input(value(i32.clone(), 0));
    switch.input_ids = vec![0];
    switch.payload = JeffOpPayload::Switch {
        branches: vec![JeffRegion::default()],
        default_branch: Some(JeffRegion::default()),
    };

    let mut for_loop = JeffOp::new(JeffOpKind::ScfFor);
    for id in 1..=3 {
        for_loop.inputs.push(value(i32.clone(), id));
        for_loop.input_ids.push(id);
    }
    for_loop.payload = JeffOpPayload::For {
        region: JeffRegion {
            sources: vec![4],
            targets: vec![],
            ..JeffRegion::default()
        },
    };

    let mut condition = JeffOp::new(JeffOpKind::IntConst).with_output(value(i1.clone(), 5));
    condition.output_ids = vec![5];
    condition.payload = JeffOpPayload::IntegerConstant(JeffIntegerConstant::Const1(true));
    let mut while_loop = JeffOp::new(JeffOpKind::ScfWhile);
    while_loop.payload = JeffOpPayload::While {
        before: JeffRegion {
            sources: vec![],
            targets: vec![5],
            ops: vec![condition],
            ..JeffRegion::default()
        },
        after: JeffRegion::default(),
    };

    let values = JeffValueTable {
        entries: vec![
            value(i32.clone(), 0),
            value(i32.clone(), 1),
            value(i32.clone(), 2),
            value(i32, 3),
            value(JeffType::int(32), 4),
            value(i1, 5),
        ],
    };
    let mut operations = constants;
    operations.extend([switch, for_loop, while_loop]);
    let module = JeffModule {
        strings: StringTable::new(),
        functions: vec![JeffFunction {
            name: Some("scf".to_string()),
            kind: Some(JeffFunctionKind::Definition),
            values,
            arguments: vec![],
            results: vec![],
            regions: vec![JeffRegion {
                sources: vec![],
                targets: vec![],
                ops: operations,
                ..JeffRegion::default()
            }],
            ..JeffFunction::default()
        }],
        version: Some(semver::Version::new(0, 3, 1)),
        entrypoint: Some(0),
        ..JeffModule::default()
    };
    let original = jeff_pliron::serialize_to_bytes(&module).expect("serialize SCF module");
    let mut ctx = Context::new();
    let pliron = deserialize_to_pliron_bytes(&mut ctx, &original).expect("import SCF module");
    let exported = serialize_pliron_to_bytes(&ctx, &pliron).expect("export SCF module");
    assert_raw_jeff_equal(&original, &exported);
}
