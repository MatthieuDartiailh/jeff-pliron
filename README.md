# jeff-pliron

A bidirectional converter between the JEFF 0.3.x binary exchange format and
verified [Pliron](https://github.com/vaivaswatha/pliron) IR.

## Status

The crate implements the bidirectional converter. The primary public API
accepts and returns verified Pliron `ModuleOp` values and uses a caller-owned
`Context`. A separate explicitly named model codec remains available for the
development scaffold and low-level tests; it is not the Pliron conversion
boundary.

The supported JEFF protocol line is 0.3.x, pinned to `jeff-v0.3.1`.

## Conversion contract

### Public boundaries

The primary API is:

```rust,ignore
use pliron::{builtin::ops::ModuleOp, context::Context};

pub fn deserialize_from_bytes(
    ctx: &mut Context,
    bytes: &[u8],
) -> jeff_pliron::JeffResult<ModuleOp>;

pub fn deserialize_from_file(
    ctx: &mut Context,
    path: impl AsRef<std::path::Path>,
) -> jeff_pliron::JeffResult<ModuleOp>;

pub fn serialize_to_bytes(
    ctx: &Context,
    module: &ModuleOp,
) -> jeff_pliron::JeffResult<Vec<u8>>;

pub fn serialize_to_file(
    ctx: &Context,
    module: &ModuleOp,
    path: impl AsRef<std::path::Path>,
) -> jeff_pliron::JeffResult<()>;
```

These functions are the boundary between JEFF and Pliron:

- `deserialize_*` parses JEFF, constructs Pliron IR in the supplied `Context`,
  and returns a fully verified `builtin.module`.
- `serialize_*` accepts a Pliron `builtin.module`, verifies its JEFF
  representability, and emits a JEFF 0.3.x binary message.
- File functions differ from byte functions only in file I/O. File I/O errors
  are reported distinctly from parse, conversion, and verification errors.
- No intermediate `JeffModule` is required or exposed at the primary
  conversion boundary. If an internal wire model remains useful, it is an
  implementation detail and cannot discard information before the Pliron
  conversion.

```rust,ignore
use pliron::context::Context;

let mut ctx = Context::new();
let module = jeff_pliron::deserialize_from_file(&mut ctx, "program.jeff")?;
let bytes = jeff_pliron::serialize_to_bytes(&ctx, &module)?;
# Ok::<(), jeff_pliron::JeffPlironError>(())
```

`deserialize_from_bytes` and `deserialize_from_file` parse and
validate raw JEFF, construct concrete JEFF dialect operations in the supplied
context, preserve original IDs/metadata/string-table structure in typed
attributes, add structural `jeff.yield` terminators for JEFF region targets,
and run Pliron verification before returning the `ModuleOp`.

The reverse direction uses:

```rust,ignore
let bytes = jeff_pliron::serialize_to_bytes(&ctx, &module)?;
jeff_pliron::serialize_to_file(&ctx, &module, "converted.jeff")?;
# Ok::<(), jeff_pliron::JeffPlironError>(())
```

`serialize_to_*` verifies the Pliron module, rejects unsupported
operations and inconsistent value/call mappings, emits a raw JEFF 0.3.x
message, and validates that output with upstream `jeff` before returning it.

The scaffold APIs are explicitly separate:
`serialize_model_to_bytes`/`serialize_model_to_file` and
`deserialize_model_from_bytes`/`deserialize_model_from_file` exchange the
intermediate `JeffModule`. They are not aliases for the Pliron converter and
are intentionally excluded from converter-fidelity claims.

### Context and dialect ownership

The caller owns the Pliron `Context`.

- Import registers the JEFF dialect and builtin dependencies needed to
  construct the returned module, either explicitly or through a documented
  context initializer.
- Export does not mutate the caller's module or `Context`.
- Every operation, type, and attribute in the returned module belongs to the
  supplied `Context`.
- A successful import returns no partially constructed module.
- A failed export leaves the Pliron IR unchanged.

### Semantic mapping

Every supported JEFF schema element must have one documented Pliron mapping:

- JEFF types become registered `jeff.*` Pliron types with verified parameters.
- Function declarations and definitions become concrete registered Pliron
  operations with a symbol, signature, body, and verified shape.
- A JEFF function value table is represented by Pliron SSA values. Import keeps
  a function-local JEFF-ID map; export assigns a deterministic ID map from
  actual SSA values.
- Region sources and targets map to Pliron region/block arguments and results.
  Nested regions remain nested and do not invent independent value tables.
- Operation inputs and outputs reference the mapped SSA values.
- Operation families, gate payloads, constants, SCF regions, and function calls
  use concrete registered Pliron operations and typed attributes.
- Module metadata, version, tool, tool version, and entrypoint use defined
  module attributes.

The executable registry in `src/mapping.rs` is the mapping source of truth:

- `jeff_operation_mapping` is exhaustive over `JeffOpKind`; adding a variant
  without a family, Pliron operation, signature, payload, and region mapping is
  a compile-time error.
- `JEFF_SCHEMA_MAPPINGS` defines module, function, region, value, type, and
  metadata destinations.
- Canonical operations map one-to-one to the JEFF 0.3.1 wire union and are
  named `jeff.<wire_variant>`.
- The helper kinds `IntDiv`, `IntCmp`, and `FloatCmp` are identified as
  compatibility aliases for `IntDivS`, `IntEq`, and `FloatEq`. They are not
  additional wire variants and cannot acquire independent Pliron operations.
- Exact type signatures include parameterized widths/precisions and relations
  such as uniform integer operands, widening/narrowing conversions, static
  array lengths, gate control/parameter counts, and linked SCF region
  signatures. A Pliron verifier for an operation must enforce the registered
  signature.
- Gate attributes map separately from ordinary metadata: gate name or PPR,
  custom gate counts, control count, adjoint, and power are typed operation
  attributes. Operation metadata remains a distinct ordered list attribute.
- The registry's `RegionMapping` roles define the exact attachment points:
  each switch branch, optional default, `for` body, and `while` before/after.

Pliron verification is part of conversion, not an optional follow-up. JEFF
operation kinds, operand/result types, counts, call signatures, region
signatures, and payload invariants are checked by dialect verifiers.

The JEFF dialect cannot use `succ` verifiers for schema-bearing operations.
Placeholder operations are permitted only before the corresponding mapping is
implemented and must return an explicit unsupported error at the public
conversion boundary.

The current dialect implements this operation surface:

- each canonical JEFF 0.3.1 union variant is a separate registered Pliron
  operation named `jeff.<wire_variant>`;
- compatibility-only helper kinds do not create duplicate operations;
- operation constructors carry concrete Pliron operand/result `Value` handles
  and can allocate the exact number of nested regions required by the payload;
- typed payload attributes are stored with exported `ATTR_*` keys using
  Pliron's integer, float, boolean, string, vector, identifier, and type
  attributes;
- `Verify` rejects missing/wrong payloads, invalid arity and JEFF types,
  non-uniform widths, bad conversions, gate/PPR counts, wrong constant
  precision, and incorrect SCF/function region shapes.

Function-call target and SCF region signatures are also checked by the
module-level export plan; operation-local verifiers cover the remaining
payload and operand/result invariants.

### Fidelity rules

A supported JEFF message must preserve all schema semantics:

- module function order, entrypoint, version, tool, and tool version;
- function kind, name, signature, body presence, and symbol target;
- ordered value tables and every input/output/region/value ID;
- SSA sharing, repeated uses, dependency order, and nested region boundaries.
  JEFF operation-list order is not itself semantic; import deterministically
  topologically orders operations while preserving their IDs and payloads;
- exact operation union and payload;
- integer width, signedness, float precision, and constant bit patterns,
  including all NaN payload bits;
- static and dynamic array widths and lengths;
- gate name, controls, adjoint, power, custom-gate counts, and PPR operators;
- all metadata names, values, payload types/bytes, ordering, and duplicate
  entries;
- the module string table, including ordering, duplicates, unused entries, and
  original indices where the JEFF schema uses IDs.

Names that exist in a helper model but not in the JEFF schema are not a
wire-preservation requirement. They may be used as local Pliron diagnostics,
but must never supply function-call targets or value identity during export.

Opaque JEFF metadata is preserved as data. It is not stringified, guessed, or
decoded merely because it resembles a private bridge encoding. Unsupported
payloads are either retained byte-for-byte or rejected explicitly.

The converter does not claim byte-for-byte identity for Cap'n Proto container
layout when two layouts encode the same validated JEFF graph. Semantic/raw
schema equality is required; deterministic output is required for repeated
export of the same verified Pliron module.

The fidelity test oracle is intentionally split by boundary:

- `example_round_trip.rs` exercises only the real converter: JEFF bytes/file to
  verified Pliron IR, Pliron to JEFF, upstream reading, and conversion back.
- `pliron_export.rs` compares raw JEFF snapshots, including original string
  indices and ordering, every operation union and payload, source/target IDs,
  nested regions, and canonicalized opaque metadata bytes. It also contains a
  matrix covering every canonical JEFF operation and all SCF variants.
- JEFF operation-list order is normalized before semantic comparison because
  the schema declares that operation order is not significant. Value identity,
  dependencies, metadata order, and all payload fields are not normalized.
- Tests for the older public `JeffModule` codec remain separate in
  `semantic_bridge.rs`; its helper-only defaults and non-wire names are not
  valid fidelity expectations for the Pliron converter.
- `malformed_inputs.rs` rejects every fixture truncation, module/function/value
  index mutations, invalid type domains, malformed/custom/PPR payloads,
  cross-family instruction unions, out-of-range calls, and deterministic byte
  mutations. Every case is wrapped with a panic guard and must return an
  explicit error.
- The operation verifier matrix requires every canonical Pliron operation to
  reject an empty, untyped, payload-less instance in addition to the positive
  round-trip matrix.

### Validation and errors

Import validation covers the raw schema before upstream reader conversion:

- all Cap'n Proto unions and discriminants;
- string, function, call, value, array, and region references;
- static type and array domains;
- function declaration/definition shape;
- operation payload and signature compatibility;
- nested SCF regions;
- metadata pointers and opaque payload traversal;
- reader traversal limits, truncation, and trailing/additional messages.

Export validation happens before any bytes are emitted. It rejects:

- an invalid or unverified Pliron module;
- unsupported operations, types, regions, or attributes;
- missing JEFF attributes or ambiguous function targets;
- mismatched operation/function/region signatures;
- unrepresentable lengths or indices;
- nondeterministic or incomplete SSA mappings.

Conversion must never silently:

- skip nodes, attributes, metadata, branches, or values;
- coerce unsupported data into strings;
- infer sparse value tables by position or name;
- choose defaults for ambiguous targets or missing payloads;
- return valid-looking IR after a failed or partial conversion.

Errors distinguish at least:

- JEFF deserialization/malformed input;
- unsupported JEFF input;
- unsupported Pliron IR;
- Pliron verification failure;
- JEFF representability failure;
- file read/write failure.

### Definition of complete

The converter is complete only when both independent directions work:

1. A real JEFF fixture imports into verified Pliron IR, exports successfully,
   and its exported raw schema is equivalent to the input. Upstream `jeff`
   must also read the output.
2. A generated, verified Pliron module exports to JEFF and imports back into
   Pliron with equivalent dialect structure, SSA sharing, symbols, regions,
   types, attributes, and operation payloads.

A `serialize -> deserialize` test over the same helper model is not sufficient
evidence for either direction.

## Repository layout

- `src/dialect.rs` - Pliron dialect registration and naming
- `src/types.rs` - JEFF Pliron types and helper schema types
- `src/ops.rs` - JEFF operation definitions and semantic-model helpers
- `src/attributes.rs` - metadata and typed payload helpers
- `src/export_pliron.rs` - verified Pliron-to-JEFF conversion
- `src/serialization.rs` - legacy semantic-model wire serialization helpers
- `src/deserialization.rs` - raw JEFF validation and legacy semantic-model
  codec entry point
- `src/import_pliron.rs` - validated JEFF-to-Pliron IR construction
- `src/error.rs` - conversion and I/O error types
- `tests/` - import/export, raw-fidelity, malformed-input, and Pliron
  integration tests

## CI merge gates

CI uses the checked-in `rust-toolchain.toml` and `Cargo.lock`. The required
evidence is:

- `cargo fmt --all -- --check`;
- `cargo clippy --locked --all-targets --all-features -- -D warnings`;
- `cargo test --locked --all-features --all-targets`, including the pinned
  fixture, exact raw-schema snapshots, every canonical operation, all SCF
  variants, malformed-input mutations, and every fixture truncation;
- `cargo test --locked --doc`;
- a clean worktree and a PR review/required-check state with no unresolved
  correctness blockers.

This crate is not a source-language frontend or a generic textual IR converter.
