use std::collections::HashMap;

/// A single key/value pair attached to a JEFF operation or region.
///
/// JEFF stores metadata as semantic attributes rather than source-span text,
/// so these entries preserve the binary schema’s string-keyed payloads without
/// treating them as a textual frontend AST.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JeffMeta {
    pub name: String,
    pub value: String,
}

/// Typed representation of JEFF metadata payloads.
///
/// String-valued metadata is kept as text for common JEFF metadata. Numeric,
/// boolean, and raw payloads are represented explicitly instead of being
/// stringified and losing type information.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JeffMetaValue {
    Text(String),
    Bool(bool),
    I64(i64),
    U64(u64),
    F32(u32),
    F64(u64),
    Bytes(Vec<u8>),
    Null,
    Unsupported(String),
}

pub(crate) const META_TAG_PREFIX: &[u8] = b"JEFFM1\0";

pub(crate) fn encode_tagged_metadata(value: &JeffMetaValue) -> Option<Vec<u8>> {
    match value {
        JeffMetaValue::Bool(value) => {
            let mut bytes = META_TAG_PREFIX.to_vec();
            bytes.push(b'b');
            bytes.push(if *value { 1 } else { 0 });
            Some(bytes)
        }
        JeffMetaValue::I64(value) => {
            let mut bytes = META_TAG_PREFIX.to_vec();
            bytes.push(b'i');
            bytes.extend_from_slice(&value.to_le_bytes());
            Some(bytes)
        }
        JeffMetaValue::U64(value) => {
            let mut bytes = META_TAG_PREFIX.to_vec();
            bytes.push(b'u');
            bytes.extend_from_slice(&value.to_le_bytes());
            Some(bytes)
        }
        JeffMetaValue::F32(value) => {
            let mut bytes = META_TAG_PREFIX.to_vec();
            bytes.push(b'f');
            bytes.extend_from_slice(&value.to_le_bytes());
            Some(bytes)
        }
        JeffMetaValue::F64(value) => {
            let mut bytes = META_TAG_PREFIX.to_vec();
            bytes.push(b'd');
            bytes.extend_from_slice(&value.to_le_bytes());
            Some(bytes)
        }
        JeffMetaValue::Bytes(bytes) => {
            let mut encoded = META_TAG_PREFIX.to_vec();
            encoded.push(b'B');
            let len = bytes.len() as u64;
            encoded.extend_from_slice(&len.to_le_bytes());
            encoded.extend_from_slice(bytes);
            Some(encoded)
        }
        _ => None,
    }
}

pub(crate) fn decode_tagged_metadata(bytes: &[u8]) -> Option<JeffMetaValue> {
    if bytes.len() < META_TAG_PREFIX.len() + 1 || &bytes[..META_TAG_PREFIX.len()] != META_TAG_PREFIX
    {
        return None;
    }
    let kind = bytes[META_TAG_PREFIX.len()];
    match kind {
        b'b' if bytes.len() == META_TAG_PREFIX.len() + 2 => {
            Some(JeffMetaValue::Bool(bytes[META_TAG_PREFIX.len() + 1] != 0))
        }
        b'i' if bytes.len() == META_TAG_PREFIX.len() + 9 => {
            let mut payload = [0u8; 8];
            payload.copy_from_slice(&bytes[META_TAG_PREFIX.len() + 1..]);
            Some(JeffMetaValue::I64(i64::from_le_bytes(payload)))
        }
        b'u' if bytes.len() == META_TAG_PREFIX.len() + 9 => {
            let mut payload = [0u8; 8];
            payload.copy_from_slice(&bytes[META_TAG_PREFIX.len() + 1..]);
            Some(JeffMetaValue::U64(u64::from_le_bytes(payload)))
        }
        b'f' if bytes.len() == META_TAG_PREFIX.len() + 5 => {
            let mut payload = [0u8; 4];
            payload.copy_from_slice(&bytes[META_TAG_PREFIX.len() + 1..]);
            Some(JeffMetaValue::F32(u32::from_le_bytes(payload)))
        }
        b'd' if bytes.len() == META_TAG_PREFIX.len() + 9 => {
            let mut payload = [0u8; 8];
            payload.copy_from_slice(&bytes[META_TAG_PREFIX.len() + 1..]);
            Some(JeffMetaValue::F64(u64::from_le_bytes(payload)))
        }
        b'B' if bytes.len() >= META_TAG_PREFIX.len() + 9 => {
            let mut len_bytes = [0u8; 8];
            let start = META_TAG_PREFIX.len() + 1;
            len_bytes.copy_from_slice(&bytes[start..start + 8]);
            let len = u64::from_le_bytes(len_bytes) as usize;
            if len == bytes.len() - start - 8 {
                Some(JeffMetaValue::Bytes(bytes[start + 8..].to_vec()))
            } else {
                None
            }
        }
        _ => None,
    }
}

impl From<String> for JeffMetaValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for JeffMetaValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl JeffMetaValue {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JeffMetaPayload {
    pub name: String,
    pub value: JeffMetaValue,
}

impl JeffMetaPayload {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: JeffMetaValue::Text(value.into()),
        }
    }
}

/// Gate-specific metadata attached to a JEFF operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateMetadata {
    pub gate_name: Option<String>,
    pub adjoint: bool,
    pub power: Option<i32>,
    pub control_count: usize,
    pub custom: Vec<String>,
    pub metadata: Vec<JeffMeta>,
    pub pauli_string: Option<String>,
}

/// A compact string interning table used by the JEFF dialect.
///
/// The table keeps stable IDs for names and metadata keys while preserving a
/// semantic binary representation, instead of converting the program into a source
/// file or pseudo-textual IR.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct StringTable {
    pub entries: Vec<String>,
    index: HashMap<String, usize>,
}

impl StringTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern(&mut self, value: impl Into<String>) -> usize {
        let value = value.into();
        if let Some(&idx) = self.index.get(&value) {
            return idx;
        }
        let idx = self.entries.len();
        self.entries.push(value.clone());
        self.index.insert(value, idx);
        idx
    }

    pub fn get(&self, idx: usize) -> Option<&str> {
        self.entries.get(idx).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::StringTable;

    #[test]
    fn string_table_interns_unique_entries_and_reuses_ids() {
        let mut table = StringTable::new();

        let alpha = table.intern("alpha");
        let beta = table.intern("beta");
        let alpha_again = table.intern("alpha");

        assert_eq!(alpha, 0);
        assert_eq!(beta, 1);
        assert_eq!(alpha_again, alpha);
        assert_eq!(table.entries, vec!["alpha".to_string(), "beta".to_string()]);
        assert_eq!(table.get(alpha), Some("alpha"));
        assert_eq!(table.get(beta), Some("beta"));
        assert_eq!(table.get(99), None);
    }
}
