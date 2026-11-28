mod attributes;
mod deserialization;
mod dialect;
mod error;
mod ops;
mod serialization;
mod types;

pub use attributes::{GateMetadata, JeffMeta, JeffMetaPayload, JeffMetaValue, StringTable};
#[allow(deprecated)]
pub use deserialization::{
    deserialize_from_bytes, deserialize_from_file, deserialize_function, deserialize_jeff_module,
    deserialize_module, deserialize_op, deserialize_region, deserialize_type, deserialize_value,
};
pub use dialect::{JEFF_DIALECT_NAME, jeff_dialect_name, register_jeff_dialect};
pub use error::{JeffPlironError, JeffResult};
pub use ops::{
    FuncCallOp, FuncDeclOp, FuncDefOp, JeffFloatArrayConstant, JeffFloatConstant, JeffFunction,
    JeffFunctionId, JeffFunctionKind, JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule,
    JeffOp, JeffOpKind, JeffOpPayload, JeffRegion, JeffValue, JeffValueId, JeffValueTable,
    QubitAllocOp, QubitFreeOp, QubitGateOp, QubitMeasureOp, QuregAllocOp, QuregLengthOp, ScfForOp,
    ScfSwitchOp, ScfWhileOp,
};
#[allow(deprecated)]
pub use serialization::{
    serialize_function, serialize_jeff_module, serialize_module, serialize_op, serialize_region,
    serialize_to_bytes, serialize_to_file, serialize_type, serialize_value,
};
pub use types::{
    FloatArrayType, FloatPrecision, FloatType, IntArrayType, IntType, JeffType, QubitType,
    QuregType, is_valid_float_width, is_valid_int_width,
};
