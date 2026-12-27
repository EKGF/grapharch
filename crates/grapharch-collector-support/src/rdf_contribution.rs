//! What every file collector does with each statement it reads, whatever
//! syntax it came from: label blank nodes for source isolation, leave out
//! statements with undeclared GraphArch terms in content, observe module
//! hints, describe Markdown description references, and write.
use {
    crate::{
        blank_nodes::BlankNodes,
        module_hints::ModuleHints,
        reference_facts::describe_description,
        source::FileInput,
        source_part::{PartFilter, SourcePart},
    },
    anyhow::Result,
    grapharch_core::{
        declared_terms::{TermRole, Vocabulary},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        ontology::BuiltIn,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term},
    std::{collections::BTreeSet, sync::Arc},
};

/// Stable diagnostic code of an undeclared GraphArch term in content.
pub const UNKNOWN_TERM: &str = "unknown-grapharch-term";

/// Stable diagnostic code of statements about a term of GraphArch itself.
pub const REDEFINED_TERM: &str = "redefined-grapharch-term";

/// How many distinct undeclared terms one source reports.
const MAX_UNKNOWN_TERMS: usize = 256;
/// How many redefined terms the issue of one source names.
const NAMED_TERMS: usize = 5;

/// The contribution of one source file, one statement at a time.
pub struct RdfContribution<'a> {
    input:     &'a FileInput,
    content:   bool,
    part:      Option<PartFilter>,
    /// Resources that the contribution lacks, by the names it gives them.
    // bounded: resources of budgeted definitions files.
    omitted: Arc<BTreeSet<NamedNode>>,
    blanks:    BlankNodes,
    modules:   ModuleHints,
    // bounded: MAX_UNKNOWN_TERMS distinct terms.
    unknown:   BTreeSet<String>,
    /// The first of GraphArch's own terms that the source describes.
    // bounded: NAMED_TERMS.
    redefined: BTreeSet<String>,
}

impl<'a> RdfContribution<'a> {
    /// The contribution of `input` at `revision`. A content source leaves
    /// out statements with undeclared GraphArch terms; a definitions source
    /// fails on them when they are used.
    pub fn new(
        input: &'a FileInput,
        revision: &str,
        content: bool,
    ) -> Result<Self> {
        Ok(Self {
            blanks: BlankNodes::new(
                input.project.as_str(),
                input.collector.as_str(),
                input.source(),
                revision,
            ),
            input,
            content,
            part: None,
            omitted: Arc::default(),
            modules: ModuleHints::default(),
            unknown: BTreeSet::new(),
            redefined: BTreeSet::new(),
        })
    }

    /// Leave out what does not belong to `part`.
    pub fn with_part(mut self, part: Option<SourcePart>) -> Self {
        self.part = part.map(PartFilter::new);
        self
    }

    /// Leave out the statements about the resources `omitted`, and those
    /// that name them.
    pub fn omitting(mut self, omitted: Arc<BTreeSet<NamedNode>>) -> Self {
        self.omitted = omitted;
        self
    }

    fn omits(&self, quad: &Quad) -> bool {
        matches!(&quad.subject, NamedOrBlankNode::NamedNode(subject)
            if self.omitted.contains(subject)) ||
            matches!(&quad.object, Term::NamedNode(object)
                if self.omitted.contains(object))
    }

    /// Accept one statement read from the source.
    pub async fn accept(
        &mut self,
        stream: &mut ContributionStream,
        quad: Quad,
    ) -> Result<()> {
        if let Some(part) = &mut self.part &&
            !part.accepts(&quad)
        {
            return Ok(());
        }
        // GraphArch's own definitions are in the program. What a repository
        // states about them never counts, nor does a term it adds to them.
        if !self.input.file.is_built_in() &&
            let NamedOrBlankNode::NamedNode(subject) = &quad.subject
        {
            let subject = subject.as_str();
            if BuiltIn::shipped().await?.defines(subject) {
                if self.redefined.len() < NAMED_TERMS {
                    self.redefined.insert(subject.to_owned());
                }
                return Ok(())
            }
            if Vocabulary::shipped().await?.lacks(subject) {
                return self
                    .leave_out_unknown(stream, subject, TermRole::Subject)
                    .await
            }
        }
        let quad = self.blanks.normalize(quad);
        if self.omits(&quad) {
            return Ok(());
        }
        if self.content &&
            let Some((term, role)) =
                Vocabulary::shipped().await?.unknown_in(&quad)
        {
            return self.leave_out_unknown(stream, &term, role).await
        }
        self.modules.observe(&quad)?;
        if quad.predicate.as_str() == grapharch_core::MARKDOWN_DESCRIPTION &&
            let Term::Literal(body) = &quad.object
        {
            for reference in describe_description(
                self.input,
                &quad.subject.to_string(),
                body.value(),
            ) {
                stream.write(reference).await?;
            }
        }
        stream.write(quad).await
    }

    /// Write the module statements the source's hints imply.
    pub async fn finish(self, stream: &mut ContributionStream) -> Result<()> {
        self.report_redefined(stream).await?;
        for quad in self.modules.finish()? {
            stream.write(quad).await?;
        }
        Ok(())
    }

    async fn leave_out_unknown(
        &mut self,
        stream: &mut ContributionStream,
        term: &str,
        role: TermRole,
    ) -> Result<()> {
        if self.unknown.len() < MAX_UNKNOWN_TERMS &&
            self.unknown.insert(term.to_owned())
        {
            self.report_unknown(stream, term, role).await?;
        }
        Ok(())
    }

    /// One issue for the whole source.
    async fn report_redefined(
        &self,
        stream: &mut ContributionStream,
    ) -> Result<()> {
        let Some(first) = self.redefined.first() else {
            return Ok(())
        };
        let terms: Vec<&str> =
            self.redefined.iter().map(String::as_str).collect(); // bounded: NAMED_TERMS.
        let source = self.input.source();
        Observer {
            project: self.input.project.as_str(),
            processor: self.input.collector.as_str(),
            source,
        }
        .contribute(
            stream,
            &NamedNode::new(self.input.project.as_str())?,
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
            .at(SourceLocation::file(source))
            .suggest(
                "Remove the statements, or make them about a term in a \
                 namespace of your own",
            ),
        )
        .await
    }

    async fn report_unknown(
        &self,
        stream: &mut ContributionStream,
        term: &str,
        role: TermRole,
    ) -> Result<()> {
        let source = self.input.source();
        Observer {
            project: self.input.project.as_str(),
            processor: self.input.collector.as_str(),
            source,
        }
        .contribute(
            stream,
            &NamedNode::new(self.input.project.as_str())?,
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
            .at(SourceLocation::file(source))
            .suggest(
                "Correct the term, or build with a newer GraphArch that \
                 declares it",
            ),
        )
        .await
    }
}
