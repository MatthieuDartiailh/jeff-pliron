//! Bidirectional JEFF 0.3.x and Pliron IR conversion.
//!
//! The conversion contract is defined in the repository README. The primary
//! entry points must convert between JEFF binaries and verified
//! [`pliron::builtin::ops::ModuleOp`] values in a caller-owned
//! [`pliron::context::Context`].
//!
//! A JEFF wire model can remain an internal implementation aid, but conversion
//! must not discard schema semantics, infer value identity by name or
//! position, skip unsupported IR, or return partially converted/verified
//! modules. Unsupported input is always an error.
//!
//! The types currently re-exported below include the existing scaffold model;
//! it is not itself the completed Pliron conversion boundary.

mod attributes;
mod deserialization;
mod dialect;
mod error;
mod mapping;
mod ops;
mod serialization;
mod types;

pub use attributes::{GateMetadata, JeffMeta, JeffMetaPayload, JeffMetaValue, StringTable};
pub use deserialization::{deserialize_from_bytes, deserialize_from_file};
pub use dialect::{JEFF_DIALECT_NAME, jeff_dialect_name, register_jeff_dialect};
pub use error::{JeffPlironError, JeffResult};
pub use mapping::{
    JEFF_SCHEMA_MAPPINGS, JeffPayloadMapping, JeffSchemaMapping, OperationFamily, OperationMapping,
    RegionMapping, jeff_operation_mapping,
};
pub use ops::{
    FuncCallOp, FuncDeclOp, FuncDefOp, JeffFloatArrayConstant, JeffFloatConstant, JeffFunction,
    JeffFunctionId, JeffFunctionKind, JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule,
    JeffOp, JeffOpKind, JeffOpPayload, JeffRegion, JeffValue, JeffValueId, JeffValueTable,
    QubitAllocOp, QubitFreeOp, QubitGateOp, QubitMeasureOp, QuregAllocOp, QuregLengthOp, ScfForOp,
    ScfSwitchOp, ScfWhileOp,
};
pub use serialization::{serialize_to_bytes, serialize_to_file};
pub use types::{
    FloatArrayType, FloatPrecision, FloatType, IntArrayType, IntType, JeffType, QubitType,
    QuregType, is_valid_float_width, is_valid_int_width,
};
