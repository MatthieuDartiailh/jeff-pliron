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
}

pub type JeffResult<T> = Result<T, JeffPlironError>;

impl From<std::io::Error> for JeffPlironError {
    fn from(error: std::io::Error) -> Self {
        JeffPlironError::SerializationFailed(error.to_string())
    }
}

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
