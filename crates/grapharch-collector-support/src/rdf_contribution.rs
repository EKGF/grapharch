//! What every file collector does with each statement it reads, whatever
//! syntax it came from: label blank nodes for source isolation, leave out
//! statements with undeclared GraphArch terms in content, observe module
//! hints, describe Markdown description references, and write.
use {
    crate::{
        blank_nodes::BlankNodes,
        content_terms::ContentTerms,
        module_hints::ModuleHints,
        reference_facts::describe_description,
        source::FileInput,
        source_part::{PartFilter, SourcePart},
    },
    anyhow::Result,
    grapharch_core::{
        SourceRole,
        diagnostic_graph::Observer,
        writer::ContributionStream,
    },
    oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term},
    std::{collections::BTreeSet, sync::Arc},
};

/// The contribution of one source file, one statement at a time.
pub struct RdfContribution<'a> {
    input:   &'a FileInput,
    part:    Option<PartFilter>,
    /// Resources that the contribution lacks, by the names it gives them.
    // bounded: resources of budgeted definitions files.
    omitted: Arc<BTreeSet<NamedNode>>,
    blanks:  BlankNodes,
    modules: ModuleHints,
    terms:   ContentTerms<'a>,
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
            terms: ContentTerms::new(
                Observer {
                    project:   input.project.as_str(),
                    processor: input.collector.as_str(),
                    source:    input.source(),
                },
                if content {
                    SourceRole::Content
                } else {
                    SourceRole::Definition
                },
            )
            .of_built_in(input.file.is_built_in()),
            input,
            part: None,
            omitted: Arc::default(),
            modules: ModuleHints::default(),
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
        let quad = self.blanks.normalize(quad);
        if self.omits(&quad) || !self.terms.accepts(stream, &quad).await? {
            return Ok(());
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
        self.terms.finish(stream).await?;
        for quad in self.modules.finish()? {
            stream.write(quad).await?;
        }
        Ok(())
    }
}
