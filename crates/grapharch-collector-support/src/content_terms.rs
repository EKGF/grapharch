//! The statements of one source that do not count because of the GraphArch
//! terms they use: what a source says about GraphArch's own terms, and in
//! data every statement with a term that this release does not declare. The
//! rule is the same for a file, a URL, a Git repository and an endpoint.
use {
    anyhow::Result,
    grapharch_core::{
        SourceRole,
        declared_terms::{TermRole, Vocabulary},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        ontology::BuiltIn,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Quad},
    std::collections::BTreeSet,
};

/// Stable diagnostic code of an undeclared GraphArch term in content.
pub const UNKNOWN_TERM: &str = "unknown-grapharch-term";

/// Stable diagnostic code of statements about a term of GraphArch itself.
pub const REDEFINED_TERM: &str = "redefined-grapharch-term";

/// How many distinct undeclared terms one source reports.
const MAX_UNKNOWN_TERMS: usize = 256;
/// How many redefined terms the issue of one source names.
const NAMED_TERMS: usize = 5;

/// The check of one source's statements, one at a time.
pub struct ContentTerms<'a> {
    observer:  Observer<'a>,
    role:      SourceRole,
    /// What an issue calls the source.
    file:      &'a str,
    /// The source is a file of GraphArch's own ontology.
    built_in:  bool,
    // bounded: MAX_UNKNOWN_TERMS distinct terms.
    unknown:   BTreeSet<String>,
    /// The first of GraphArch's own terms that the source describes.
    // bounded: NAMED_TERMS.
    redefined: BTreeSet<String>,
}

impl<'a> ContentTerms<'a> {
    /// The check of what `observer` reads. An undeclared term in a
    /// definition is not left out here: using it fails the build.
    pub fn new(observer: Observer<'a>, role: SourceRole) -> Self {
        Self {
            file: observer.source,
            observer,
            role,
            built_in: false,
            unknown: BTreeSet::new(),
            redefined: BTreeSet::new(),
        }
    }

    /// Call the source `file` in an issue, when its identity does not say
    /// where it is.
    pub fn in_file(mut self, file: &'a str) -> Self {
        self.file = file;
        self
    }

    /// The check of a file that is GraphArch's own ontology when `built_in`,
    /// and then defines its terms.
    pub fn of_built_in(mut self, built_in: bool) -> Self {
        self.built_in = built_in;
        self
    }

    /// Whether `quad` counts. The first use of an undeclared term is
    /// reported in `stream`.
    pub async fn accepts(
        &mut self,
        stream: &mut ContributionStream,
        quad: &Quad,
    ) -> Result<bool> {
        let vocabulary = Vocabulary::shipped().await?;
        // GraphArch's own definitions are in the program. What a repository
        // states about them never counts, nor does a term it adds to them.
        if !self.built_in &&
            let NamedOrBlankNode::NamedNode(subject) = &quad.subject
        {
            let subject = subject.as_str();
            if BuiltIn::shipped().await?.defines(subject) {
                if self.redefined.len() < NAMED_TERMS {
                    self.redefined.insert(subject.to_owned());
                }
                return Ok(false);
            }
            if vocabulary.lacks(subject) {
                self.leave_out(stream, subject, TermRole::Subject).await?;
                return Ok(false);
            }
        }
        if self.role == SourceRole::Content &&
            let Some((term, role)) = vocabulary.unknown_in(quad)
        {
            self.leave_out(stream, &term, role).await?;
            return Ok(false);
        }
        Ok(true)
    }

    async fn leave_out(
        &mut self,
        stream: &mut ContributionStream,
        term: &str,
        role: TermRole,
    ) -> Result<()> {
        if self.unknown.len() >= MAX_UNKNOWN_TERMS ||
            !self.unknown.insert(term.to_owned())
        {
            return Ok(());
        }
        self.report(
            stream,
            Diagnostic::new(
                Severity::Warning,
                UNKNOWN_TERM,
                format!(
                    "{term} is not a GraphArch term this release declares; \
                     its statements used as a {} are left out",
                    role.name()
                ),
                term,
            )
            .suggest(
                "Correct the term, or build with a newer GraphArch that \
                 declares it",
            ),
        )
        .await
    }

    /// Report the redefined terms, in one issue for the whole source.
    pub async fn finish(self, stream: &mut ContributionStream) -> Result<()> {
        let Some(first) = self.redefined.first() else {
            return Ok(());
        };
        let terms: Vec<&str> =
            self.redefined.iter().map(String::as_str).collect(); // bounded: NAMED_TERMS.
        self.report(
            stream,
            Diagnostic::new(
                Severity::Warning,
                REDEFINED_TERM,
                format!(
                    "GraphArch itself defines {}; the statements about it in \
                     this source are left out",
                    terms.join(", ")
                ),
                first,
            )
            .suggest(
                "Remove the statements, or make them about a term in a \
                 namespace of your own",
            ),
        )
        .await
    }

    async fn report(
        &self,
        stream: &mut ContributionStream,
        issue: Diagnostic,
    ) -> Result<()> {
        self.observer
            .contribute(
                stream,
                &NamedNode::new(self.observer.project)?,
                issue.at(SourceLocation::file(self.file)),
            )
            .await
    }
}
