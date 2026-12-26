//! A YAML number, kept as the integer or float the source wrote.
use {
    serde::{Serialize, Serializer},
    std::hash::{Hash, Hasher},
};

/// An integer or a float of a YAML document.
#[derive(Clone, Copy, Debug)]
pub enum Number {
    /// An integer of zero or more.
    Unsigned(u64),
    /// An integer below zero.
    Negative(i64),
    /// A float, including `.nan` and `.inf`.
    Float(f64),
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unsigned(a), Self::Unsigned(b)) => a == b,
            (Self::Negative(a), Self::Negative(b)) => a == b,
            // Bitwise, so `.nan` equals itself and a mapping key stays
            // reflexive.
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

impl Eq for Number {}

impl Hash for Number {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Unsigned(value) => value.hash(state),
            Self::Negative(value) => value.hash(state),
            Self::Float(value) => value.to_bits().hash(state),
        }
    }
}

impl From<u64> for Number {
    fn from(value: u64) -> Self { Self::Unsigned(value) }
}

impl From<i64> for Number {
    fn from(value: i64) -> Self {
        u64::try_from(value).map_or(Self::Negative(value), Self::Unsigned)
    }
}

impl From<f64> for Number {
    fn from(value: f64) -> Self { Self::Float(value) }
}

impl Serialize for Number {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Unsigned(value) => serializer.serialize_u64(value),
            Self::Negative(value) => serializer.serialize_i64(value),
            Self::Float(value) => serializer.serialize_f64(value),
        }
    }
}
