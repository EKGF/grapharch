//! The IRI of an output, which a statement can name.
use {
    super::address::OutputAddress,
    oxrdf::NamedNode,
    percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode},
    std::fmt,
};

/// The bytes that a path keeps in an IRI.
const PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// `urn:grapharch:output:` and the address that the output wants, such as
/// `urn:grapharch:output:site/pdf/core.pdf`. It is the same in every
/// checkout.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputIri(NamedNode);

impl OutputIri {
    pub(super) fn of(address: &OutputAddress) -> Self {
        Self(NamedNode::new_unchecked(format!(
            "urn:grapharch:output:{}",
            utf8_percent_encode(address.as_str(), PATH)
        )))
    }

    pub fn as_named_node(&self) -> &NamedNode { &self.0 }
}

impl fmt::Display for OutputIri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use {super::*, anyhow::Result};

    #[test]
    fn an_output_is_named_by_its_path() -> Result<()> {
        assert_eq!(
            OutputAddress::file("site/pdf/core.pdf")?.iri().to_string(),
            "<urn:grapharch:output:site/pdf/core.pdf>"
        );
        assert_eq!(
            OutputAddress::directory("my site")?.iri().to_string(),
            "<urn:grapharch:output:my%20site/>"
        );
        Ok(())
    }
}
