//! Exact Git commit identifiers accepted as build inputs.
use anyhow::{Result, ensure};

/// Accept only a full, lowercase, nonzero 40-character Git object id.
pub(crate) fn exact_commit(value: &str, label: &str) -> Result<()> {
    ensure!(
        value.len() == 40 &&
            value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) &&
            value.bytes().any(|b| b != b'0'),
        "{label} requires an exact lowercase 40-character Git commit, not \
         {value:?}"
    );
    Ok(())
}
