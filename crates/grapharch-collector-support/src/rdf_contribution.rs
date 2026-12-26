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
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, Quad, Term},
    std::collections::BTreeSet,
};

/// Stable diagnostic code of an undeclared GraphArch term in content.
pub const UNKNOWN_TERM: &str = "unknown-grapharch-term";

/// How many distinct undeclared terms one source reports.
const MAX_UNKNOWN_TERMS: usize = 256;

/// The contribution of one source file, one statement at a time.
pub struct RdfContribution<'a> {
    input:   &'a FileInput,
    content: bool,
    part:    Option<PartFilter>,
    blanks:  BlankNodes,
    modules: ModuleHints,
    // bounded: MAX_UNKNOWN_TERMS distinct terms.
    unknown: BTreeSet<String>,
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
            modules: ModuleHints::default(),
            unknown: BTreeSet::new(),
        })
    }

    /// Leave out what does not belong to `part`.
    pub fn with_part(mut self, part: Option<SourcePart>) -> Self {
        self.part = part.map(PartFilter::new);
        self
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
        let quad = self.blanks.normalize(quad);
        if self.content &&
            let Some((term, role)) =
                Vocabulary::shipped().await?.unknown_in(&quad)
        {
            if self.unknown.len() < MAX_UNKNOWN_TERMS &&
                self.unknown.insert(term.clone())
            {
                self.report_unknown(stream, &term, role).await?;
            }
            return Ok(())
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
        for quad in self.modules.finish()? {
            stream.write(quad).await?;
        }
        Ok(())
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
