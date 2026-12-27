//! One output of a build.
use {
    grapharch_core::{
        output::{OutputAddress, OutputKind},
        pdf_name::Edition,
    },
    oxrdf::NamedNode,
};

/// Why a build publishes an output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputOrigin {
    /// The author declares this target.
    Declared { target: NamedNode },
    /// GraphArch found this in the repository.
    Inferred { evidence: NamedNode },
}

/// One output, before the plan gives it an IRI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedOutput {
    pub kind:      OutputKind,
    /// The address the output asks for, which names it.
    pub wanted:    OutputAddress,
    /// The address it gets. It differs from `wanted` only when something else
    /// is published there.
    pub published: OutputAddress,
    /// Further addresses that lead to it.
    // bounded: the aliases that its definitions state.
    pub further: Vec<OutputAddress>,
    /// What it documents, when the graph says so.
    pub subject:   Option<NamedNode>,
    pub origin:    OutputOrigin,
    /// The edition of its content, when that is not the one of the build.
    pub edition:   Option<Edition>,
}

impl PlannedOutput {
    /// An output that gets the address it asks for.
    pub fn new(
        kind: OutputKind,
        address: OutputAddress,
        subject: Option<NamedNode>,
        origin: OutputOrigin,
    ) -> Self {
        Self {
            kind,
            wanted: address.clone(),
            published: address,
            further: Vec::new(),
            subject,
            origin,
            edition: None,
        }
    }

    /// The output, published at `address` instead of where it wants to be.
    pub fn moved_to(mut self, address: OutputAddress) -> Self {
        self.published = address;
        self
    }

    /// The output, also reached at `addresses`.
    // bounded: as `addresses`, the stated aliases.
    pub fn also_at(mut self, addresses: Vec<OutputAddress>) -> Self {
        self.further = addresses;
        self
    }

    /// The output, of content that has an edition of its own.
    pub fn of_edition(mut self, edition: Edition) -> Self {
        self.edition = Some(edition);
        self
    }

    pub fn is_inferred(&self) -> bool {
        matches!(self.origin, OutputOrigin::Inferred { .. })
    }

    /// The order in which outputs get their IRIs: a declared output first,
    /// then by address. It depends on nothing that differs between two
    /// checkouts, such as an identifier or the order of files.
    pub(super) fn precedence(&self) -> impl Ord + '_ {
        (
            self.is_inferred(),
            &self.wanted,
            self.kind,
            self.subject.as_ref().map(NamedNode::as_str),
            &self.published,
        )
    }
}
