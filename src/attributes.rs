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
