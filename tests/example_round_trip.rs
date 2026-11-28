use sha2::{Digest, Sha256};
use std::fs;

use jeff_pliron::{JeffFunction, JeffMeta, JeffModule, JeffOp, JeffRegion, JeffValue, StringTable};

fn normalize_metadata(metadata: &[JeffMeta]) -> Vec<(String, String)> {
    let mut entries: Vec<_> = metadata
        .iter()
        .map(|meta| (meta.name.clone(), meta.value.clone()))
        .collect();
    entries.sort();
    entries
}

fn assert_metadata_equal(left: &[JeffMeta], right: &[JeffMeta], context: &str) {
    assert_eq!(
        normalize_metadata(left),
        normalize_metadata(right),
        "metadata mismatch at {context}"
    );
}

fn assert_value_equal(left: &JeffValue, right: &JeffValue, context: &str) {
    assert_eq!(left.ty, right.ty, "value type mismatch at {context}");
    assert_eq!(left.name, right.name, "value name mismatch at {context}");
    assert_eq!(left.index, right.index, "value index mismatch at {context}");
    assert_eq!(
        left.metadata, right.metadata,
        "value metadata mismatch at {context}"
    );
    assert_eq!(
        left.metadata_payload, right.metadata_payload,
        "value typed metadata mismatch at {context}"
    );
}

fn assert_op_equal(left: &JeffOp, right: &JeffOp, context: &str) {
    assert_eq!(left.kind, right.kind, "op kind mismatch at {context}");
    assert_eq!(left.name, right.name, "op name mismatch at {context}");
    assert_eq!(
        left.input_ids, right.input_ids,
        "op input ID mismatch at {context}"
    );
    assert_eq!(
        left.output_ids, right.output_ids,
        "op output ID mismatch at {context}"
    );
    assert_eq!(
        left.payload, right.payload,
        "op payload mismatch at {context}"
    );
    assert_eq!(
        left.metadata_payload, right.metadata_payload,
        "op typed metadata mismatch at {context}"
    );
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
    assert_eq!(left.name, right.name, "region name mismatch at {context}");
    assert_eq!(
        left.sources, right.sources,
        "region source mismatch at {context}"
    );
    assert_eq!(
        left.targets, right.targets,
        "region target mismatch at {context}"
    );
    assert_eq!(
        left.metadata_payload, right.metadata_payload,
        "region typed metadata mismatch at {context}"
    );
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
    assert_eq!(left.kind, right.kind, "function kind mismatch at {context}");
    assert_eq!(
        left.values.entries, right.values.entries,
        "function value table mismatch at {context}"
    );
    assert_eq!(
        left.metadata_payload, right.metadata_payload,
        "function typed metadata mismatch at {context}"
    );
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

fn assert_string_table_equal(left: &StringTable, right: &StringTable, context: &str) {
    for original in &left.entries {
        assert!(
            right.entries.contains(original),
            "original string {original} missing at {context}"
        );
    }
}

fn assert_module_equal(left: &JeffModule, right: &JeffModule, context: &str) {
    assert_eq!(left.name, right.name, "module name mismatch at {context}");
    assert_eq!(
        left.version, right.version,
        "module version mismatch at {context}"
    );
    assert_eq!(
        left.entrypoint, right.entrypoint,
        "module entrypoint mismatch at {context}"
    );
    assert_eq!(left.tool, right.tool, "module tool mismatch at {context}");
    assert_eq!(
        left.tool_version, right.tool_version,
        "module tool version mismatch at {context}"
    );
    assert_eq!(
        left.metadata_payload, right.metadata_payload,
        "module typed metadata mismatch at {context}"
    );
    assert_eq!(
        left.functions.len(),
        right.functions.len(),
        "module function count mismatch at {context}"
    );
    assert_string_table_equal(&left.strings, &right.strings, context);
    for (idx, (left_function, right_function)) in
        left.functions.iter().zip(&right.functions).enumerate()
    {
        assert_function_equal(
            left_function,
            right_function,
            &format!("{context} function[{idx}]"),
        );
    }
    assert_metadata_equal(&left.metadata, &right.metadata, context);
}

#[test]
fn example_module_round_trips_through_pliron_dialect() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalyst_tket_opt.jeff"
    );
    let bytes = fs::read(fixture).expect("pinned JEFF fixture should be available");
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    assert_eq!(
        format!("{:x}", hasher.finalize()),
        "45f7f0b41319dd8a59a1d5f63e824809e562071eb0c33f84015d0174d98689a7",
        "pinned JEFF fixture changed unexpectedly"
    );
    let from_bytes =
        jeff_pliron::deserialize_from_bytes(&bytes).expect("module should deserialize from bytes");
    from_bytes
        .validate()
        .expect("imported example should have valid JEFF cross-references");
    assert!(
        from_bytes
            .functions
            .iter()
            .all(|function| function.kind.is_some()),
        "imported functions should preserve declaration/definition kind"
    );

    let lowered =
        jeff_pliron::deserialize_from_file(fixture).expect("module should deserialize from file");
    assert_eq!(from_bytes, lowered, "file and byte import should agree");
    assert!(
        !lowered.functions.is_empty(),
        "module should contain at least one function"
    );

    let roundtrip_bytes =
        jeff_pliron::serialize_to_bytes(&lowered).expect("lowered module should serialize back");
    let roundtrip = jeff_pliron::deserialize_from_bytes(&roundtrip_bytes)
        .expect("serialized JEFF bytes should deserialize");
    assert_module_equal(&lowered, &roundtrip, "module round-trip comparison");
    assert_eq!(roundtrip.functions.len(), lowered.functions.len());
    assert_eq!(roundtrip.functions[0].name, lowered.functions[0].name);
}
