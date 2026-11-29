use std::fmt;

use jeff::types::{FloatPrecision as UpstreamFloatPrecision, Type as UpstreamType};
use pliron::{
    common_traits::Verify, context::Context, derive::pliron_type, location::Location,
    result::Result, verify_err,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatPrecision {
    Float32,
    Float64,
}

impl From<UpstreamFloatPrecision> for FloatPrecision {
    fn from(value: UpstreamFloatPrecision) -> Self {
        match value {
            UpstreamFloatPrecision::Float32 => Self::Float32,
            UpstreamFloatPrecision::Float64 => Self::Float64,
        }
    }
}

impl From<FloatPrecision> for UpstreamFloatPrecision {
    fn from(value: FloatPrecision) -> Self {
        match value {
            FloatPrecision::Float32 => Self::Float32,
            FloatPrecision::Float64 => Self::Float64,
        }
    }
}

impl FloatPrecision {
    pub fn bits(self) -> u8 {
        match self {
            Self::Float32 => 32,
            Self::Float64 => 64,
        }
    }
}

impl fmt::Display for FloatPrecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.bits())
    }
}

#[pliron_type(name = "jeff.qubit", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QubitType;

impl Verify for QubitType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }
}

#[pliron_type(name = "jeff.qureg", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QuregType {
    pub length: u32,
    pub is_dynamic: bool,
}

impl Verify for QuregType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        if self.is_dynamic {
            if self.length != 0 {
                return verify_err!(
                    Location::Unknown,
                    "jeff.qureg dynamic length must use length 0"
                );
            }
        } else if self.length == 0 {
            return verify_err!(
                Location::Unknown,
                "jeff.qureg static length must be greater than zero"
            );
        }
        Ok(())
    }
}

#[pliron_type(name = "jeff.int", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntType {
    pub bits: u8,
}

impl Verify for IntType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        if !is_valid_int_width(self.bits) {
            return verify_err!(
                Location::Unknown,
                "jeff.int width must be 1, 8, 16, 32, or 64; got {}",
                self.bits
            );
        }
        Ok(())
    }
}

#[pliron_type(name = "jeff.intArray", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntArrayType {
    pub bits: u8,
    pub length: u32,
    pub is_dynamic: bool,
}

impl Verify for IntArrayType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        if !is_valid_int_width(self.bits) {
            return verify_err!(
                Location::Unknown,
                "jeff.intArray width must be 1, 8, 16, 32, or 64; got {}",
                self.bits
            );
        }
        if self.is_dynamic {
            if self.length != 0 {
                return verify_err!(
                    Location::Unknown,
                    "jeff.intArray dynamic length must use length 0"
                );
            }
        } else if self.length == 0 {
            return verify_err!(
                Location::Unknown,
                "jeff.intArray static length must be greater than zero"
            );
        }
        Ok(())
    }
}

#[pliron_type(name = "jeff.float", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FloatType {
    pub bits: u8,
}

impl Verify for FloatType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        if !is_valid_float_width(self.bits) {
            return verify_err!(
                Location::Unknown,
                "jeff.float width must be 32 or 64; got {}",
                self.bits
            );
        }
        Ok(())
    }
}

#[pliron_type(name = "jeff.floatArray", format, generate_get = true)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FloatArrayType {
    pub bits: u8,
    pub length: u32,
    pub is_dynamic: bool,
}

impl Verify for FloatArrayType {
    fn verify(&self, _ctx: &Context) -> Result<()> {
        if !is_valid_float_width(self.bits) {
            return verify_err!(
                Location::Unknown,
                "jeff.floatArray width must be 32 or 64; got {}",
                self.bits
            );
        }
        if self.is_dynamic {
            if self.length != 0 {
                return verify_err!(
                    Location::Unknown,
                    "jeff.floatArray dynamic length must use length 0"
                );
            }
        } else if self.length == 0 {
            return verify_err!(
                Location::Unknown,
                "jeff.floatArray static length must be greater than zero"
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JeffType {
    Qubit,
    Qureg {
        length: Option<u32>,
    },
    Int {
        bits: u8,
    },
    IntArray {
        bits: u8,
        length: Option<u32>,
    },
    Float {
        precision: FloatPrecision,
    },
    FloatArray {
        precision: FloatPrecision,
        length: Option<u32>,
    },
}

pub fn is_valid_int_width(bits: u8) -> bool {
    matches!(bits, 1 | 8 | 16 | 32 | 64)
}

pub fn is_valid_float_width(bits: u8) -> bool {
    matches!(bits, 32 | 64)
}

impl JeffType {
    pub fn validate(&self) -> bool {
        match self {
            Self::Qubit => true,
            Self::Qureg { length } => length.is_none_or(|length| length > 0),
            Self::Int { bits } => is_valid_int_width(*bits),
            Self::IntArray { bits, length } => {
                is_valid_int_width(*bits) && length.is_none_or(|length| length > 0)
            }
            Self::Float { precision } => is_valid_float_width(precision.bits()),
            Self::FloatArray { precision, length } => {
                is_valid_float_width(precision.bits()) && length.is_none_or(|length| length > 0)
            }
        }
    }
}

impl From<UpstreamType> for JeffType {
    fn from(value: UpstreamType) -> Self {
        match value {
            UpstreamType::Qubit => Self::Qubit,
            UpstreamType::QubitRegister { length } => Self::Qureg { length },
            UpstreamType::Int { bits } => Self::Int { bits },
            UpstreamType::IntArray { bits, length } => Self::IntArray { bits, length },
            UpstreamType::Float { precision } => Self::Float {
                precision: precision.into(),
            },
            UpstreamType::FloatArray { precision, length } => Self::FloatArray {
                precision: precision.into(),
                length,
            },
        }
    }
}

impl From<JeffType> for UpstreamType {
    fn from(value: JeffType) -> Self {
        match value {
            JeffType::Qubit => Self::Qubit,
            JeffType::Qureg { length } => Self::QubitRegister { length },
            JeffType::Int { bits } => Self::Int { bits },
            JeffType::IntArray { bits, length } => Self::IntArray { bits, length },
            JeffType::Float { precision } => Self::Float {
                precision: precision.into(),
            },
            JeffType::FloatArray { precision, length } => Self::FloatArray {
                precision: precision.into(),
                length,
            },
        }
    }
}

impl fmt::Display for JeffType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Qubit => write!(f, "!jeff.qubit"),
            Self::Qureg { length: None } => write!(f, "!jeff.qureg"),
            Self::Qureg { length: Some(len) } => write!(f, "!jeff.qureg<{len}>"),
            Self::Int { bits } => write!(f, "!jeff.int<{bits}>"),
            Self::IntArray { bits, length: None } => write!(f, "!jeff.intArray<{bits}, dynamic>"),
            Self::IntArray {
                bits,
                length: Some(len),
            } => {
                write!(f, "!jeff.intArray<{bits}, static({len})>")
            }
            Self::Float { precision } => write!(f, "!jeff.float<{precision}>"),
            Self::FloatArray {
                precision,
                length: None,
            } => {
                write!(f, "!jeff.floatArray<{precision}, dynamic>")
            }
            Self::FloatArray {
                precision,
                length: Some(len),
            } => {
                write!(f, "!jeff.floatArray<{precision}, static({len})>")
            }
        }
    }
}

impl JeffType {
    pub fn qubit() -> Self {
        Self::Qubit
    }

    pub fn qureg(length: Option<u32>) -> Self {
        Self::Qureg { length }
    }

    pub fn int(bits: u8) -> Self {
        Self::Int { bits }
    }

    pub fn int_array(bits: u8, length: Option<u32>) -> Self {
        Self::IntArray { bits, length }
    }

    pub fn float(precision: FloatPrecision) -> Self {
        Self::Float { precision }
    }

    pub fn float_array(precision: FloatPrecision, length: Option<u32>) -> Self {
        Self::FloatArray { precision, length }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliron::{common_traits::Verify, context::Context};

    #[test]
    fn type_display_is_semantic() {
        assert_eq!(JeffType::Qubit.to_string(), "!jeff.qubit");
        assert_eq!(JeffType::Int { bits: 8 }.to_string(), "!jeff.int<8>");
        assert_eq!(
            JeffType::IntArray {
                bits: 8,
                length: None
            }
            .to_string(),
            "!jeff.intArray<8, dynamic>"
        );
        assert_eq!(
            JeffType::FloatArray {
                precision: FloatPrecision::Float64,
                length: Some(16)
            }
            .to_string(),
            "!jeff.floatArray<64, static(16)>"
        );
    }

    #[test]
    fn jeff_type_validation_rejects_invalid_domains() {
        assert!(JeffType::Qubit.validate());
        assert!(JeffType::Qureg { length: None }.validate());
        assert!(!JeffType::Qureg { length: Some(0) }.validate());
        assert!(JeffType::Int { bits: 64 }.validate());
        assert!(!JeffType::Int { bits: 3 }.validate());
        assert!(
            JeffType::IntArray {
                bits: 32,
                length: Some(16),
            }
            .validate()
        );
        assert!(
            !JeffType::IntArray {
                bits: 32,
                length: Some(0),
            }
            .validate()
        );
        assert!(
            JeffType::Float {
                precision: FloatPrecision::Float32,
            }
            .validate()
        );
        assert!(
            JeffType::FloatArray {
                precision: FloatPrecision::Float64,
                length: None,
            }
            .validate()
        );
    }

    #[test]
    fn pliron_type_verifiers_enforce_jeff_invariants() {
        let ctx = Context::new();

        assert!(
            QuregType {
                length: 0,
                is_dynamic: true,
            }
            .verify(&ctx)
            .is_ok()
        );
        assert!(
            QuregType {
                length: 8,
                is_dynamic: false,
            }
            .verify(&ctx)
            .is_ok()
        );
        assert!(
            QuregType {
                length: 8,
                is_dynamic: true,
            }
            .verify(&ctx)
            .is_err()
        );

        assert!(IntType { bits: 32 }.verify(&ctx).is_ok());
        assert!(IntType { bits: 3 }.verify(&ctx).is_err());
        assert!(
            IntArrayType {
                bits: 16,
                length: 0,
                is_dynamic: true,
            }
            .verify(&ctx)
            .is_ok()
        );
        assert!(
            IntArrayType {
                bits: 16,
                length: 0,
                is_dynamic: false,
            }
            .verify(&ctx)
            .is_err()
        );

        assert!(FloatType { bits: 32 }.verify(&ctx).is_ok());
        assert!(FloatType { bits: 16 }.verify(&ctx).is_err());
        assert!(
            FloatArrayType {
                bits: 64,
                length: 4,
                is_dynamic: false,
            }
            .verify(&ctx)
            .is_ok()
        );
        assert!(
            FloatArrayType {
                bits: 64,
                length: 0,
                is_dynamic: false,
            }
            .verify(&ctx)
            .is_err()
        );
    }
}
