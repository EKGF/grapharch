//! The outputs of one target that a build publishes.
use {
    super::{
        paired_pdf::PairedPdf,
        planned::{OutputOrigin, PlannedOutput},
        website::WebsiteOutputs,
    },
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::{Dataset, identity},
        definitions::Renderer,
        namespace::term,
        output::{OutputAddress, OutputKind},
        pdf_name::{Edition, PdfName},
        rdf_target::RdfTarget,
        resolved_plan::ResolvedPlan,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
};

const PUBLISHES_FAMILY: &str =
    "https://ekgf.org/ontology/artifact-publication#publishesFamily";

/// One target, the revision that defines it, and where it is published.
#[derive(Clone)]
pub struct PublishedTarget {
    view:      RevisionView,
    project:   NamedNode,
    target:    NamedNode,
    directory: OutputAddress,
    /// Where its PDF goes instead of beside its other files.
    pdf:       Option<OutputAddress>,
    /// Further directories that lead to its files.
    // bounded: the aliases that its definitions state.
    aliases: Vec<OutputAddress>,
    /// GraphArch made the target; no author declares it.
    inferred:  bool,
}

impl PublishedTarget {
    /// The target of a resolved plan, at its `ga:destination`.
    pub async fn of_plan(
        dataset: &Dataset,
        plan: &ResolvedPlan,
    ) -> Result<Self> {
        let planned = RevisionView::new(dataset.clone(), plan.snapshot.clone());
        let revision = planned.node(&plan.id, "inputRevision").await?;
        Ok(Self {
            view:      RevisionView::new(dataset.clone(), revision),
            project:   planned.node(&plan.id, "project").await?,
            target:    planned.node(&plan.id, "target").await?,
            directory: OutputAddress::directory(
                &planned.text(&plan.id, "destination").await?,
            )?,
            pdf:       None,
            aliases:   Vec::new(),
            inferred:  false,
        })
    }

    /// The target `iri` of the same project, published at its
    /// `ga:destination` beneath this one.
    pub async fn hosting(&self, iri: &NamedNode) -> Result<Self> {
        let destination = self.view.text(iri, "destination").await?;
        Ok(Self {
            target: iri.clone(),
            directory: self
                .directory
                .within(&format!("{}/", destination.trim_end_matches('/')))?,
            pdf: None,
            aliases: Vec::new(),
            inferred: false,
            ..self.clone()
        })
    }

    /// This target, made by GraphArch.
    pub fn inferred(mut self) -> Self {
        self.inferred = true;
        self
    }

    /// This target, published in `directory`.
    pub fn at(mut self, directory: OutputAddress) -> Self {
        self.directory = directory;
        self
    }

    /// This target, with its PDF at `address`.
    pub fn with_pdf_at(mut self, address: OutputAddress) -> Self {
        self.pdf = Some(address);
        self
    }

    /// This target, whose files are also reached in `directories`.
    // bounded: as `directories`, the stated aliases.
    pub fn with_aliases(mut self, directories: Vec<OutputAddress>) -> Self {
        self.aliases = directories;
        self
    }

    pub fn directory(&self) -> &OutputAddress { &self.directory }

    pub fn project(&self) -> &NamedNode { &self.project }

    /// Everything the target publishes. `edition` names its PDFs.
    // bounded: the target's files, and for a website two per ontology.
    pub async fn outputs(
        &self,
        edition: &Edition,
    ) -> Result<Vec<PlannedOutput>> {
        self.own_outputs(edition)
            .await?
            .into_iter()
            .map(|output| {
                let further = self
                    .aliases
                    .iter()
                    .filter_map(|alias| {
                        output.published.moved(&self.directory, alias)
                    })
                    .collect::<Result<_>>()?; // bounded: the aliases.
                Ok(output.also_at(further))
            })
            .collect() // bounded: as the outputs.
    }

    /// The outputs, each at its own address only.
    async fn own_outputs(
        &self,
        edition: &Edition,
    ) -> Result<Vec<PlannedOutput>> {
        let renderer = self.view.renderer(&self.target).await?;
        let origin = self.origin().await?;
        let kind = match renderer {
            Renderer::Rdf => return self.rdf_files(origin).await,
            Renderer::Typst => {
                return Ok(vec![PlannedOutput::new(
                    OutputKind::Pdf,
                    self.pdf_address(edition).await?,
                    self.subject(renderer).await?,
                    origin,
                )]);
            },
            Renderer::Website | Renderer::Html => OutputKind::Website,
            Renderer::Specification |
            Renderer::SpecificationPages |
            Renderer::Bookshelf => {
                if self.family().await?.is_some() {
                    OutputKind::Family
                } else {
                    OutputKind::Specification
                }
            },
        };
        let subject = self.subject(renderer).await?;
        let mut outputs = vec![PlannedOutput::new(
            kind,
            self.directory.clone(),
            subject.clone(),
            origin,
        )];
        if renderer == Renderer::Website {
            outputs.extend(
                WebsiteOutputs {
                    view:      &self.view,
                    project:   &self.project,
                    target:    &self.target,
                    directory: &self.directory,
                }
                .read()
                .await?,
            );
        } else if self.has_pdf(renderer).await? {
            outputs.push(PlannedOutput::new(
                OutputKind::Pdf,
                self.pdf_address(edition).await?,
                subject,
                // The target declares its pages, not their PDF.
                OutputOrigin::Inferred { evidence: self.target.clone() },
            ));
        }
        Ok(outputs)
    }

    async fn has_pdf(&self, renderer: Renderer) -> Result<bool> {
        Ok(renderer.arranges_scope() &&
            PairedPdf::read(&self.view, &self.target, renderer).await? ==
                PairedPdf::Compiled)
    }

    async fn pdf_address(&self, edition: &Edition) -> Result<OutputAddress> {
        match &self.pdf {
            Some(address) => Ok(address.clone()),
            None => {
                self.directory.within(
                    &PdfName::read(&self.view, &self.target, Some(edition))
                        .await?
                        .file_name(),
                )
            },
        }
    }

    async fn rdf_files(
        &self,
        origin: OutputOrigin,
    ) -> Result<Vec<PlannedOutput>> {
        let names = RdfTarget::read(&self.view, &self.project, &self.target)
            .await?
            .file_names(&self.view)
            .await?;
        names
            .iter()
            .map(|name| {
                Ok(PlannedOutput::new(
                    OutputKind::Rdf,
                    self.directory.within(name.as_str())?,
                    Some(self.project.clone()),
                    origin.clone(),
                ))
            })
            .collect() // bounded: the formats of one target.
    }

    async fn origin(&self) -> Result<OutputOrigin> {
        Ok(if self.inferred {
            OutputOrigin::Inferred { evidence: self.evidence().await? }
        } else {
            OutputOrigin::Declared { target: self.target.clone() }
        })
    }

    /// The page an inferred website is published for: the first one that an
    /// author wrote, by path, else the first one that GraphArch wrote.
    async fn evidence(&self) -> Result<NamedNode> {
        let page = self.view.pattern(
            &format!(
                "?page a {} ; {} ?path",
                term("Page"),
                term("sourcePath")
            ),
            0,
        );
        let generated = self
            .view
            .pattern(&format!("?page {} ?section", term("section")), 1);
        let mut rows = self
            .view
            .dataset()
            .select(format!(
                "SELECT ?page WHERE {{ {page} OPTIONAL {{ {generated} }} }} \
                 ORDER BY BOUND(?section) ?path ?page LIMIT 1"
            ))
            .await?;
        match rows.next().await?.map(|row| row["page"].clone()) {
            Some(Term::NamedNode(page)) => Ok(page),
            Some(_) => bail!("a page must have an IRI"),
            // A website without pages of its own still documents its project.
            None => Ok(self.project.clone()),
        }
    }

    async fn subject(&self, renderer: Renderer) -> Result<Option<NamedNode>> {
        match renderer {
            Renderer::Website | Renderer::Html | Renderer::Rdf => {
                Ok(Some(self.project.clone()))
            },
            _ => {
                match self.family().await? {
                    Some(family) => Ok(Some(family)),
                    None => self.ontology().await,
                }
            },
        }
    }

    async fn family(&self) -> Result<Option<NamedNode>> {
        let profile = self.view.node(&self.target, "profile").await?;
        match self
            .view
            .optional_by(
                &profile,
                &NamedNode::new_unchecked(PUBLISHES_FAMILY),
            )
            .await?
        {
            Some(Term::NamedNode(family)) => Ok(Some(family)),
            Some(_) => bail!("artpub:publishesFamily must be an IRI"),
            None => Ok(None),
        }
    }

    /// The ontology of the target's `ga:ontologySource`, whose file a
    /// processor of its own collects.
    async fn ontology(&self) -> Result<Option<NamedNode>> {
        if self
            .view
            .optional(&self.target, "ontologySource")
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let processor = identity("ontology-source", &[
            self.project.as_str(),
            self.target.as_str(),
        ]);
        let dataset = self.view.dataset();
        let source = RevisionView::new(
            dataset.clone(),
            dataset
                .snapshot_for_processor(
                    self.project.as_str(),
                    processor.as_str(),
                )
                .await?,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT ?ontology WHERE {{ {} }} ORDER BY ?ontology LIMIT 1",
                source.pattern(
                    "?ontology a <http://www.w3.org/2002/07/owl#Ontology>",
                    0
                )
            ))
            .await?;
        Ok(
            match rows.next().await?.map(|row| row["ontology"].clone()) {
                Some(Term::NamedNode(ontology)) => Some(ontology),
                _ => None,
            },
        )
    }
}

#[cfg(test)]
mod tests;
