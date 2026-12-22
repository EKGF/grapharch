//! An RDF value too large to describe.
use std::{error::Error, fmt};

/// One value of a resource exceeds a bound of its description, so the value
/// can be left out and counted while the rest is described.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpressionLimit(String);

impl ExpressionLimit {
    pub fn new(message: impl Into<String>) -> Self { Self(message.into()) }

    /// Whether `error` says that a value is too large, whatever context it
    /// carries.
    pub fn caused(error: &anyhow::Error) -> bool {
        error.downcast_ref::<Self>().is_some() ||
            error.chain().any(|cause| cause.is::<Self>())
    }
}

impl fmt::Display for ExpressionLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ExpressionLimit {}

#[cfg(test)]
mod tests {
    use {super::ExpressionLimit, anyhow::Context};

    #[test]
    fn a_limit_is_recognized_through_its_context() {
        let failed: anyhow::Result<()> =
            Err(ExpressionLimit::new("too deep").into());
        let error = failed.context("ordering facts").unwrap_err();
        assert!(ExpressionLimit::caused(&error));
        assert!(!ExpressionLimit::caused(&anyhow::anyhow!(
            "too deep"
        )));
    }
}
