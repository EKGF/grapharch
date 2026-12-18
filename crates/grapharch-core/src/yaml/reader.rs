//! Reading one YAML document into a typed value.
use {
    serde::de::DeserializeOwned,
    serde_saphyr::{
        DuplicateKeyPolicy,
        MergeKeyPolicy,
        NonFiniteFloatPolicy,
        Options,
    },
};

/// Why a YAML document could not be read, with its line and column.
pub type Error = serde_saphyr::Error;

/// The reading rules every GraphArch YAML source shares.
///
/// - Only `true` and `false` are booleans; `yes`, `no`, `on` and `off` are
///   text.
/// - `0755`, `1_000` and `0XFF` are text, not numbers.
/// - A plain `~`, `null` or empty value fills a text field with its own
///   spelling and an empty value fills a collection with no entries.
/// - `<<` is an ordinary key; no mapping is merged into another.
/// - A repeated key reaches the receiving type, so a struct and a [`Mapping`]
///   refuse it.
/// - A tag the reader does not know is read as its untagged value.
///
/// [`Mapping`]: super::Mapping
fn options() -> Options {
    serde_saphyr::options! {
        duplicate_keys: DuplicateKeyPolicy::PassThrough,
        merge_keys: MergeKeyPolicy::AsOrdinary,
        strict_booleans: true,
        leading_zero_numbers_as_strings: true,
        allow_numeric_underscores: false,
        lowercase_radix_prefixes_only: true,
        null_as_string: true,
        ignore_binary_tag_for_string: true,
        reject_tagged_field_names: false,
        non_finite_float_policy: NonFiniteFloatPolicy::PassThrough,
        with_snippet: false,
    }
}

/// Reads the one YAML document of `text`.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_saphyr::from_str_with_options(text, options())
}

/// Reads the one YAML document of UTF-8 `bytes`.
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    serde_saphyr::from_slice_with_options(bytes, options())
}
