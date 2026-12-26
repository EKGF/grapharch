//! Writing a value as one block-style YAML document.
use serde::Serialize;

/// Why a value could not be written as YAML.
pub type SerializeError = serde_saphyr::ser::Error;

/// Writes `value` as a YAML document. A text value stays on one line,
/// quoted where a YAML 1.1 or 1.2 reader would otherwise read another type;
/// only text with line breaks becomes a literal block.
pub fn to_string<T: Serialize>(value: &T) -> Result<String, SerializeError> {
    serde_saphyr::to_string_with_options(value, serde_saphyr::ser_options! {
        folded_wrap_chars: usize::MAX,
    })
}
