use sha2::{Digest, Sha256};
use std::fs;

use jeff::reader::ReadJeff;
use jeff_pliron::{
    deserialize_to_pliron_bytes, deserialize_to_pliron_file, serialize_pliron_to_bytes,
};
use pliron::{context::Context, op::Op, operation::verify_operation, printable::Printable};

#[test]
fn example_module_round_trips_through_pliron_ir() {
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

    let mut byte_ctx = Context::new();
    let from_bytes = deserialize_to_pliron_bytes(&mut byte_ctx, &bytes)
        .expect("module should import from bytes");
    verify_operation(from_bytes.get_operation(), &byte_ctx)
        .expect("byte import should return verified Pliron IR");

    let mut file_ctx = Context::new();
    let from_file =
        deserialize_to_pliron_file(&mut file_ctx, fixture).expect("module should import from file");
    verify_operation(from_file.get_operation(), &file_ctx)
        .expect("file import should return verified Pliron IR");
    assert_eq!(
        from_bytes
            .get_operation()
            .deref(&byte_ctx)
            .disp(&byte_ctx)
            .to_string(),
        from_file
            .get_operation()
            .deref(&file_ctx)
            .disp(&file_ctx)
            .to_string(),
        "file and byte conversion should agree"
    );

    let exported =
        serialize_pliron_to_bytes(&byte_ctx, &from_bytes).expect("Pliron IR should export");
    let upstream = jeff::Jeff::read(exported.as_slice()).expect("upstream should read export");
    assert!(
        upstream.module().functions().next().is_some(),
        "export should retain JEFF functions"
    );

    let mut roundtrip_ctx = Context::new();
    let roundtrip = deserialize_to_pliron_bytes(&mut roundtrip_ctx, &exported)
        .expect("export should import back into Pliron");
    verify_operation(roundtrip.get_operation(), &roundtrip_ctx)
        .expect("round-tripped Pliron IR should verify");
    assert_eq!(
        from_bytes
            .get_operation()
            .deref(&byte_ctx)
            .disp(&byte_ctx)
            .to_string(),
        roundtrip
            .get_operation()
            .deref(&roundtrip_ctx)
            .disp(&roundtrip_ctx)
            .to_string(),
        "JEFF -> Pliron -> JEFF -> Pliron should preserve structure"
    );
}
