//! Bidirectional JEFF 0.3.x and Pliron IR conversion.
//!
//! The conversion contract is defined in the repository README. The primary
//! `serialize_to_*` and `deserialize_from_*` entry points convert between JEFF binaries and verified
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
mod export_pliron;
mod import_pliron;
mod mapping;
mod ops;
mod pliron_ops;
mod serialization;
mod types;

pub use attributes::{GateMetadata, JeffMeta, JeffMetaPayload, JeffMetaValue, StringTable};
pub use deserialization::{deserialize_model_from_bytes, deserialize_model_from_file};
pub use dialect::{JEFF_DIALECT_NAME, jeff_dialect_name, register_jeff_dialect};
pub use error::{JeffPlironError, JeffResult};
pub use export_pliron::{serialize_to_bytes, serialize_to_file};
pub use import_pliron::{deserialize_from_bytes, deserialize_from_file};
pub use mapping::{
    CANONICAL_OPERATION_KINDS, JEFF_SCHEMA_MAPPINGS, JeffPayloadMapping, JeffSchemaMapping,
    OperationFamily, OperationMapping, RegionMapping, jeff_operation_mapping,
};
pub use ops::{
    JeffFloatArrayConstant, JeffFloatConstant, JeffFunction, JeffFunctionId, JeffFunctionKind,
    JeffIntegerArrayConstant, JeffIntegerConstant, JeffModule, JeffOp, JeffOpKind, JeffOpPayload,
    JeffRegion, JeffValue, JeffValueId, JeffValueTable,
};
pub use pliron_ops::{
    ATTR_ARRAY_ZERO_PRECISION, ATTR_ARRAY_ZERO_WIDTH, ATTR_CONSTANT, ATTR_CUSTOM_NAME,
    ATTR_CUSTOM_NAME_INDEX, ATTR_CUSTOM_PARAMS, ATTR_CUSTOM_QUBITS, ATTR_DECL_INPUT_METADATA,
    ATTR_DECL_OUTPUT_METADATA, ATTR_FUNCTION_ID, ATTR_FUNCTION_NAME, ATTR_FUNCTION_NAME_INDEX,
    ATTR_FUNCTION_TARGET, ATTR_FUNCTION_TYPE, ATTR_GATE_ADJOINT, ATTR_GATE_CONTROL_QUBITS,
    ATTR_GATE_POWER, ATTR_INPUT_IDS, ATTR_METADATA, ATTR_MODULE_ENTRYPOINT, ATTR_MODULE_STRINGS,
    ATTR_MODULE_TOOL, ATTR_MODULE_TOOL_VERSION, ATTR_MODULE_VERSION_MAJOR,
    ATTR_MODULE_VERSION_MINOR, ATTR_MODULE_VERSION_PATCH, ATTR_OUTPUT_IDS, ATTR_PPR_PAULIS,
    ATTR_REGION_SOURCE_IDS, ATTR_REGION_TARGET_IDS, ATTR_SWITCH_BRANCHES, ATTR_SWITCH_DEFAULT,
    ATTR_VALUE_METADATA, ATTR_VALUE_TYPES, CustomOp, FloatAbsOp, FloatAcosOp, FloatAcoshOp,
    FloatAddOp, FloatArrayConstOp, FloatArrayCreateOp, FloatArrayGetIndexOp, FloatArrayLengthOp,
    FloatArraySetIndexOp, FloatArrayZeroOp, FloatAsinOp, FloatAsinhOp, FloatAtan2Op, FloatAtanOp,
    FloatAtanhOp, FloatCeilOp, FloatConstOp, FloatCosOp, FloatCoshOp, FloatDivOp, FloatEqOp,
    FloatExpOp, FloatExtOp, FloatFloorOp, FloatIsInfOp, FloatIsNanOp, FloatLogOp, FloatLtOp,
    FloatLteOp, FloatMaxOp, FloatMinOp, FloatMulOp, FloatPowOp, FloatSelectOp, FloatSinOp,
    FloatSinhOp, FloatSqrtOp, FloatSubOp, FloatTanOp, FloatTanhOp, FloatToSIntOp, FloatToUIntOp,
    FloatTruncOp, FuncCallOp, FuncDeclOp, FuncDefOp, GPhaseOp, HOp, IOp, IntAbsOp, IntAddOp,
    IntArrayConstOp, IntArrayCreateOp, IntArrayGetIndexOp, IntArrayLengthOp, IntArraySetIndexOp,
    IntArrayZeroOp, IntBitAndOp, IntBitOrOp, IntBitXorOp, IntConstOp, IntDivSOp, IntDivUOp,
    IntEqOp, IntExtSOp, IntExtUOp, IntLtSOp, IntLtUOp, IntLteSOp, IntLteUOp, IntMaxSOp, IntMaxUOp,
    IntMinSOp, IntMinUOp, IntMulOp, IntNotOp, IntPowOp, IntRemSOp, IntRemUOp, IntSelectOp,
    IntShlOp, IntShrOp, IntSubOp, IntToFloatSOp, IntToFloatUOp, IntTruncOp, PprOp, QubitAllocOp,
    QubitFreeOp, QubitFreeZeroOp, QubitMeasureNdOp, QubitMeasureOp, QubitResetOp, QuregAllocOp,
    QuregCreateOp, QuregExtractIndexOp, QuregExtractSliceOp, QuregFreeOp, QuregFreeZeroOp,
    QuregInsertIndexOp, QuregInsertSliceOp, QuregJoinOp, QuregLengthOp, QuregSplitOp, R1Op, RxOp,
    RyOp, RzOp, SOp, ScfForOp, ScfSwitchOp, ScfWhileOp, SwapOp, TOp, UOp, XOp, YOp, YieldOp, ZOp,
};
pub use serialization::{serialize_model_to_bytes, serialize_model_to_file};
pub use types::{
    FloatArrayType, FloatPrecision, FloatType, IntArrayType, IntType, JeffType, QubitType,
    QuregType, is_valid_float_width, is_valid_int_width,
};
