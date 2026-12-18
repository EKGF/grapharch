//! The tree of a YAML document whose shape the source decides.
use {
    super::{Mapping, Number, mapping::MappingVisitor},
    indexmap::Equivalent,
    serde::{
        Deserialize,
        Deserializer,
        Serialize,
        Serializer,
        de::{MapAccess, SeqAccess, Visitor},
    },
    std::{
        fmt,
        hash::{Hash, Hasher},
    },
};

/// One node of a YAML document.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Value {
    /// `null`, `~` or an omitted value.
    #[default]
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An integer or a float.
    Number(Number),
    /// Text.
    String(String),
    /// A sequence, in source order.
    // bounded: the reader's node budget for one document.
    Sequence(Vec<Self>),
    /// A mapping, in source order.
    Mapping(Mapping),
}

impl Value {
    /// The text of a text node.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// The truth value of a `true` or `false` node.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The entries of a mapping node.
    pub fn as_mapping(&self) -> Option<&Mapping> {
        match self {
            Self::Mapping(mapping) => Some(mapping),
            _ => None,
        }
    }

    /// The items of a sequence node.
    pub fn as_sequence(&self) -> Option<&[Self]> {
        match self {
            Self::Sequence(items) => Some(items),
            _ => None,
        }
    }

    /// Whether this is a null node.
    pub fn is_null(&self) -> bool { matches!(self, Self::Null) }

    /// Whether this is `true` or `false`.
    pub fn is_bool(&self) -> bool { matches!(self, Self::Bool(_)) }

    /// Whether this is a text node.
    pub fn is_string(&self) -> bool { matches!(self, Self::String(_)) }

    /// Whether this is a sequence node.
    pub fn is_sequence(&self) -> bool { matches!(self, Self::Sequence(_)) }

    /// Whether this is a mapping node.
    pub fn is_mapping(&self) -> bool { matches!(self, Self::Mapping(_)) }

    /// The value of the text key `key`, when this is a mapping that has it.
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_mapping()?.get(key)
    }

    /// How a message names this node as a mapping key.
    pub(super) fn describe(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(value) => value.to_string(),
            Self::Number(Number::Unsigned(value)) => value.to_string(),
            Self::Number(Number::Negative(value)) => value.to_string(),
            Self::Number(Number::Float(value)) => value.to_string(),
            Self::String(text) => format!("{text:?}"),
            Self::Sequence(_) => "that is a sequence".into(),
            Self::Mapping(_) => "that is a mapping".into(),
        }
    }
}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            // A text key hashes as its `str`, so a mapping is looked up by
            // `&str` without building a `Value`.
            Self::String(text) => text.as_str().hash(state),
            Self::Null => 0_u8.hash(state),
            Self::Bool(value) => value.hash(state),
            Self::Number(number) => number.hash(state),
            Self::Sequence(items) => items.hash(state),
            Self::Mapping(mapping) => {
                for entry in mapping {
                    entry.hash(state);
                }
            },
        }
    }
}

impl Equivalent<Value> for str {
    fn equivalent(&self, key: &Value) -> bool { key.as_str() == Some(self) }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self { Self::String(text.to_owned()) }
}

impl From<String> for Value {
    fn from(text: String) -> Self { Self::String(text) }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Number(number) => number.serialize(serializer),
            Self::String(text) => serializer.serialize_str(text),
            Self::Sequence(items) => items.serialize(serializer),
            Self::Mapping(mapping) => mapping.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("any YAML value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }

    fn visit_str<E>(self, text: &str) -> Result<Value, E> {
        Ok(Value::String(text.to_owned()))
    }

    fn visit_string<E>(self, text: String) -> Result<Value, E> {
        Ok(Value::String(text))
    }

    fn visit_unit<E>(self) -> Result<Value, E> { Ok(Value::Null) }

    fn visit_none<E>(self) -> Result<Value, E> { Ok(Value::Null) }

    fn visit_some<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Value, D::Error> {
        Value::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut access: A,
    ) -> Result<Value, A::Error> {
        let mut items = Vec::new(); // bounded: the reader's node budget.
        while let Some(item) = access.next_element()? {
            items.push(item);
        }
        Ok(Value::Sequence(items))
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        access: A,
    ) -> Result<Value, A::Error> {
        MappingVisitor.visit_map(access).map(Value::Mapping)
    }
}
