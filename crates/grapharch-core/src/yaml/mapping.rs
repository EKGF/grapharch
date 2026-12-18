//! A YAML mapping in source order, keyed by any YAML value.
use {
    super::Value,
    indexmap::IndexMap,
    serde::{
        Deserialize,
        Deserializer,
        Serialize,
        Serializer,
        de::{Error as _, MapAccess, Visitor},
    },
    std::fmt,
};

/// The entries of a YAML mapping, in the order the source wrote them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Mapping {
    // bounded: the reader's node budget for one document.
    entries: IndexMap<Value, Value>,
}

impl Mapping {
    /// A mapping with no entries.
    pub fn new() -> Self { Self::default() }

    /// The number of entries.
    pub fn len(&self) -> usize { self.entries.len() }

    /// Whether the mapping has no entries.
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    /// The value of the text key `key`.
    pub fn get(&self, key: &str) -> Option<&Value> { self.entries.get(key) }

    /// The value of the text key `key`, for changing it in place.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.entries.get_mut(key)
    }

    /// Whether the text key `key` has an entry.
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Sets `key` to `value`, keeping the position of an existing key, and
    /// returns the value it replaced.
    pub fn insert(
        &mut self,
        key: impl Into<Value>,
        value: Value,
    ) -> Option<Value> {
        self.entries.insert(key.into(), value)
    }

    /// Removes the text key `key`, keeping the order of the other entries,
    /// and returns its value.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.entries.shift_remove(key)
    }

    /// The keys in source order.
    pub fn keys(&self) -> impl Iterator<Item = &Value> { self.entries.keys() }

    /// The entries in source order.
    pub fn iter(&self) -> indexmap::map::Iter<'_, Value, Value> {
        self.entries.iter()
    }
}

impl<'a> IntoIterator for &'a Mapping {
    type IntoIter = indexmap::map::Iter<'a, Value, Value>;
    type Item = (&'a Value, &'a Value);

    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

impl Serialize for Mapping {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_map(&self.entries)
    }
}

impl<'de> Deserialize<'de> for Mapping {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MappingVisitor)
    }
}

/// Reads the entries of a mapping, refusing a repeated key.
pub(super) struct MappingVisitor;

impl<'de> Visitor<'de> for MappingVisitor {
    type Value = Mapping;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a YAML mapping")
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut access: A,
    ) -> Result<Mapping, A::Error> {
        let mut mapping = Mapping::new();
        while let Some(key) = access.next_key::<Value>()? {
            if mapping.entries.contains_key(&key) {
                return Err(A::Error::custom(format_args!(
                    "duplicate entry with key {}",
                    key.describe()
                )));
            }
            mapping.entries.insert(key, access.next_value()?);
        }
        Ok(mapping)
    }
}
