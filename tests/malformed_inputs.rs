use jeff_pliron::deserialize_to_pliron_bytes;
use pliron::context::Context;

type Mutation = (&'static str, fn(&mut jeff::jeff_capnp::module::Builder<'_>));

fn fixture_bytes() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    ))
    .expect("fixture bytes")
}

fn mutate_fixture(
    name: &str,
    mutate: impl FnOnce(&mut jeff::jeff_capnp::module::Builder<'_>),
) -> Vec<u8> {
    let original = fixture_bytes();
    let mut input = original.as_slice();
    let reader = capnp::serialize::read_message_from_flat_slice(
        &mut input,
        capnp::message::ReaderOptions::new(),
    )
    .expect("fixture message");
    let module = reader
        .get_root::<jeff::jeff_capnp::module::Reader<'_>>()
        .expect("fixture module");
    let mut message = capnp::message::Builder::new_default();
    message.set_root(module).expect("copy fixture root");
    {
        let mut root = message
            .get_root::<jeff::jeff_capnp::module::Builder>()
            .expect("mutable copied root");
        mutate(&mut root);
    }
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message)
        .unwrap_or_else(|error| panic!("{name} mutation serialization failed: {error}"));
    bytes
}

fn assert_malformed_without_panic(name: &str, bytes: &[u8]) {
    let result = std::panic::catch_unwind(|| {
        let mut ctx = Context::new();
        deserialize_to_pliron_bytes(&mut ctx, bytes)
    });
    assert!(result.is_ok(), "{name} panicked");
    assert!(
        result.unwrap().is_err(),
        "{name} unexpectedly converted successfully"
    );
}

#[test]
fn raw_module_reference_mutations_are_rejected_without_panicking() {
    let mutations: &[Mutation] = &[
        ("entrypoint outside functions", |module| {
            module.set_entrypoint(u16::MAX)
        }),
        ("empty module with entrypoint", |module| {
            module.reborrow().init_functions(0);
            module.set_entrypoint(1);
        }),
        ("module metadata string ID", |module| {
            let mut metadata = module.reborrow().init_metadata(1);
            metadata.reborrow().get(0).set_name(u16::MAX);
        }),
        ("function name string ID", |module| {
            module
                .reborrow()
                .get_functions()
                .unwrap()
                .reborrow()
                .get(0)
                .set_name(u16::MAX);
        }),
        ("function metadata string ID", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            let mut metadata = function.reborrow().init_metadata(1);
            metadata.reborrow().get(0).set_name(u16::MAX);
        }),
    ];
    for (name, mutate) in mutations {
        assert_malformed_without_panic(name, &mutate_fixture(name, mutate));
    }
}

#[test]
fn raw_type_and_union_mutations_are_rejected_without_panicking() {
    let mutations: &[Mutation] = &[
        ("invalid integer width", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(mut definition) => {
                    definition
                        .reborrow()
                        .get_values()
                        .unwrap()
                        .get(0)
                        .init_type()
                        .set_int(3);
                }
                _ => panic!("fixture definition expected"),
            }
        }),
        ("zero static qureg length", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(mut definition) => {
                    definition
                        .reborrow()
                        .get_values()
                        .unwrap()
                        .get(0)
                        .init_type()
                        .init_qureg()
                        .set_static(0);
                }
                _ => panic!("fixture definition expected"),
            }
        }),
    ];
    for (name, mutate) in mutations {
        assert_malformed_without_panic(name, &mutate_fixture(name, mutate));
    }
}

#[test]
fn raw_operation_reference_and_payload_mutations_are_rejected() {
    let mutations: &[Mutation] = &[
        ("operation input out of range", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            let definition = match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(definition) => definition,
                _ => panic!("fixture definition expected"),
            };
            definition
                .get_body()
                .unwrap()
                .get_operations()
                .unwrap()
                .get(0)
                .init_inputs(1)
                .set(0, u32::MAX);
        }),
        ("custom gate string ID", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            let definition = match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(definition) => definition,
                _ => panic!("fixture definition expected"),
            };
            let mut operations = definition.get_body().unwrap().get_operations().unwrap();
            for index in 0..operations.len() {
                let mut operation = operations.reborrow().get(index);
                if let jeff::jeff_capnp::op::instruction::Which::Qubit(qubit) =
                    operation.reborrow().get_instruction().which().unwrap()
                {
                    let mut qubit = qubit.unwrap();
                    if let jeff::jeff_capnp::qubit_op::Which::Gate(gate) =
                        qubit.reborrow().which().unwrap()
                    {
                        let mut custom = gate.unwrap().init_custom();
                        custom.set_name(u16::MAX);
                        return;
                    }
                }
            }
            panic!("fixture must contain a gate");
        }),
        ("empty PPR payload", |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            let definition = match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(definition) => definition,
                _ => panic!("fixture definition expected"),
            };
            let mut operations = definition.get_body().unwrap().get_operations().unwrap();
            for index in 0..operations.len() {
                let mut operation = operations.reborrow().get(index);
                if let jeff::jeff_capnp::op::instruction::Which::Qubit(qubit) =
                    operation.reborrow().get_instruction().which().unwrap()
                {
                    let mut qubit = qubit.unwrap();
                    if let jeff::jeff_capnp::qubit_op::Which::Gate(gate) =
                        qubit.reborrow().which().unwrap()
                    {
                        let ppr = gate.unwrap().init_ppr();
                        ppr.init_pauli_string(0);
                        return;
                    }
                }
            }
            panic!("fixture must contain a gate");
        }),
    ];
    for (name, mutate) in mutations {
        assert_malformed_without_panic(name, &mutate_fixture(name, mutate));
    }
}

#[test]
fn raw_function_call_target_out_of_range_is_rejected() {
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
    let mut body = definition.init_body();
    body.reborrow().init_sources(0);
    body.reborrow().init_targets(0);
    body.reborrow().init_metadata(0);
    let mut operations = body.init_operations(1);
    let mut operation = operations.reborrow().get(0);
    operation.reborrow().init_inputs(0);
    operation.reborrow().init_outputs(0);
    operation.reborrow().init_metadata(0);
    operation
        .init_instruction()
        .init_func()
        .set_func_call(u16::MAX);
    let mut bytes = Vec::new();
    capnp::serialize::write_message(&mut bytes, &message).expect("serialize raw call");
    assert_malformed_without_panic("function call target", &bytes);
}

#[test]
fn replacing_an_instruction_with_each_other_family_is_rejected() {
    #[derive(Clone, Copy)]
    enum Family {
        Qubit,
        Qureg,
        Int,
        IntArray,
        Float,
        FloatArray,
        Scf,
        Func,
    }
    for family in [
        Family::Qubit,
        Family::Qureg,
        Family::Int,
        Family::IntArray,
        Family::Float,
        Family::FloatArray,
        Family::Scf,
        Family::Func,
    ] {
        let bytes = mutate_fixture("instruction family", move |module| {
            let mut function = module.reborrow().get_functions().unwrap().get(0);
            let mut definition = match function.reborrow().which().unwrap() {
                jeff::jeff_capnp::function::Which::Definition(definition) => definition,
                _ => panic!("fixture definition expected"),
            };
            let mut operation = definition
                .reborrow()
                .get_body()
                .unwrap()
                .get_operations()
                .unwrap()
                .get(0);
            let instruction = operation.reborrow().init_instruction();
            match family {
                Family::Qubit => instruction.init_qubit().set_alloc(()),
                Family::Qureg => instruction.init_qureg().set_alloc(()),
                Family::Int => instruction.init_int().set_const8(0),
                Family::IntArray => instruction.init_int_array().set_zero(8),
                Family::Float => instruction.init_float().set_const32(0.0),
                Family::FloatArray => instruction
                    .init_float_array()
                    .set_zero(jeff::jeff_capnp::FloatPrecision::Float32),
                Family::Scf => {
                    let mut switch = instruction.init_scf().init_switch();
                    switch.reborrow().init_branches(0);
                }
                Family::Func => instruction.init_func().set_func_call(0),
            }
        });
        assert_malformed_without_panic("cross-family instruction", &bytes);
    }
}

#[test]
fn every_truncation_returns_an_error_without_panicking() {
    let bytes = fixture_bytes();
    for len in 0..bytes.len() {
        let mut ctx = Context::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            deserialize_to_pliron_bytes(&mut ctx, &bytes[..len])
        }));
        assert!(result.is_ok(), "truncation at byte {len} panicked");
        assert!(
            result.unwrap().is_err(),
            "truncation at byte {len} succeeded"
        );
    }
}

#[test]
fn deterministic_byte_mutations_never_panic() {
    let bytes = fixture_bytes();
    let mut accepted = 0usize;
    for offset in (0..bytes.len()).step_by(17) {
        for mask in [1, 0x40, 0x80, 0xff] {
            let mut mutated = bytes.clone();
            mutated[offset] ^= mask;
            let result = std::panic::catch_unwind(|| {
                let mut ctx = Context::new();
                deserialize_to_pliron_bytes(&mut ctx, &mutated)
            });
            assert!(
                result.is_ok(),
                "mutation at byte {offset} with mask {mask:#x} panicked"
            );
            accepted += usize::from(result.unwrap().is_ok());
        }
    }
    assert!(
        accepted > 0,
        "every mutation unexpectedly succeeded into validation"
    );
}
