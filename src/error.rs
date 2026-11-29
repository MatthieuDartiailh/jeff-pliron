use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum JeffPlironError {
    #[error("unknown module symbol: {0}")]
    UnknownSymbol(String),
    #[error("missing string entry: {0}")]
    MissingString(String),
    #[error("invalid value mapping: {0}")]
    InvalidValueMapping(String),
    #[error("unsupported JEFF op kind: {0}")]
    UnsupportedOp(String),
    #[error("serialization failed: {0}")]
    SerializationFailed(String),
    #[error("deserialization failed: {0}")]
    DeserializationFailed(String),
    #[error(
        "invalid value id {value_id} in function {function}; function has {value_count} values"
    )]
    InvalidValueId {
        function: String,
        value_id: usize,
        value_count: usize,
    },
    #[error("invalid function id {function_id}; module has {function_count} functions")]
    InvalidFunctionId {
        function_id: u32,
        function_count: usize,
    },
    #[error("invalid string-table index {index}; table has {count} entries")]
    InvalidStringTableIndex { index: usize, count: usize },
    #[error("invalid metadata payload for {name}: {reason}")]
    InvalidMetadataPayload { name: String, reason: String },
    #[error("invalid JEFF type: {0}")]
    InvalidType(String),
    #[error("invalid JEFF function shape: {0}")]
    InvalidFunctionShape(String),
    #[error("invalid JEFF operation payload for {kind}: {reason}")]
    InvalidOpPayload { kind: String, reason: String },
    #[error("JEFF value snapshot mismatch in function {function} at id {value_id}: {reason}")]
    ValueSnapshotMismatch {
        function: String,
        value_id: usize,
        reason: String,
    },
    #[error("JEFF value {value_id} is not representable by {field}: {reason}")]
    UnrepresentableValue {
        value_id: usize,
        field: String,
        reason: String,
    },
    #[error("JEFF representability error in {0}: {1}")]
    InvalidRepresentability(String, String),
    #[error("unsupported JEFF input for Pliron conversion: {0}")]
    UnsupportedJeffForPliron(String),
    #[error("failed to construct Pliron IR from JEFF at {context}: {reason}")]
    PlironConversionFailed { context: String, reason: String },
    #[error("unsupported Pliron IR for JEFF conversion: {0}")]
    UnsupportedPlironForJeff(String),
    #[error("constructed Pliron IR failed verification: {0}")]
    PlironVerificationFailed(String),
    #[error("malformed JEFF at {context}: {reason}")]
    MalformedJeff { context: String, reason: String },
    #[error("failed to read JEFF file {path}: {reason}")]
    ReadFileFailed { path: PathBuf, reason: String },
    #[error("failed to write JEFF file {path}: {reason}")]
    WriteFileFailed { path: PathBuf, reason: String },
}

pub type JeffResult<T> = Result<T, JeffPlironError>;

impl From<jeff::JeffError> for JeffPlironError {
    fn from(error: jeff::JeffError) -> Self {
        JeffPlironError::DeserializationFailed(error.to_string())
    }
}

impl From<capnp::Error> for JeffPlironError {
    fn from(error: capnp::Error) -> Self {
        JeffPlironError::DeserializationFailed(error.to_string())
    }
}
