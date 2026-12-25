//! The projects and targets a selected definitions file declares.
use {
    super::detect::DefinitionFile,
    anyhow::{Result, bail, ensure},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        definitions::Renderer,
        pdf_name::Slug,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::path::PathBuf,
};

/// Most targets one defined project may publish.
const MAX_TARGETS: usize = 16;

/// One target of a defined project.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DefinedTarget {
    pub(in crate::app::quick_build) iri:         NamedNode,
    pub(in crate::app::quick_build) renderer:    Renderer,
    pub(in crate::app::quick_build) destination: String,
    pub(in crate::app::quick_build) profile:     Option<NamedNode>,
    /// The target's declared `ga:slug`.
    pub(in crate::app::quick_build) slug:        Option<Slug>,
    /// The target's published address, `ga:thisVersion` or else
    /// `ga:latestVersion`.
    pub(in crate::app::quick_build) address:     Option<url::Url>,
    /// Targets this one declares it contains (`ga:containsTarget`).
    // bounded: MAX_TARGETS.
    pub(in crate::app::quick_build) contains: Vec<NamedNode>,
}

/// How a defined project's content is collected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::quick_build) enum Pipeline {
    /// The project names its collectors (`ga:collector`): an exact-revision
    /// build of the current commit.
    Configured,
    /// The project's publication hints select its family from the tree.
    Family,
}

/// One project of a selected definitions file.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DefinedProject {
    pub(in crate::app::quick_build) iri:         NamedNode,
    pub(in crate::app::quick_build) definitions: PathBuf,
    pub(in crate::app::quick_build) relative:    String,
    pub(in crate::app::quick_build) title:       Option<String>,
    /// The project's declared `ga:slug`.
    pub(in crate::app::quick_build) slug:        Option<Slug>,
    pub(in crate::app::quick_build) pipeline:    Pipeline,
    /// Repository files the definitions collect as specification content
    /// (`ga:sourcePath`); a generated specification of one is superseded.
    // bounded: the definitions file's capped statements.
    pub(in crate::app::quick_build) sources: Vec<String>,
    // bounded: MAX_TARGETS, in IRI order.
    pub(in crate::app::quick_build) targets:     Vec<DefinedTarget>,
}

impl DefinedProject {
    /// Read every project `file` declares, in IRI order.
    pub(in crate::app::quick_build) async fn read(
        file: &DefinitionFile,
    ) -> Result<Vec<Self>> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let collected = RdfFile::new(
            "urn:grapharch:definitions-inspection",
            "urn:grapharch:definitions-inspection",
            file.file.clone(),
        )?
        .collect(&writer)
        .await;
        drop(writer);
        worker.await??;
        collected?;
        let view =
            RevisionView::new(dataset.clone(), dataset.snapshot().await?);
        let mut projects = Vec::new();
        for iri in &file.projects {
            projects.push(Self::project(&view, iri, file).await?);
        }
        Ok(projects)
    }

    async fn project(
        view: &RevisionView,
        iri: &NamedNode,
        file: &DefinitionFile,
    ) -> Result<Self> {
        let title = match view
            .optional_by(
                iri,
                &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            )
            .await?
        {
            Some(Term::Literal(title)) if !title.value().trim().is_empty() => {
                Some(title.value().to_owned())
            },
            None => None,
            Some(other) => {
                bail!("{iri} dct:title must be a nonempty literal, not {other}")
            },
        };
        let slug = Slug::declared(view, iri).await?;
        let pipeline = if view
            .objects(iri, "collector")
            .await?
            .next()
            .await?
            .is_some()
        {
            Pipeline::Configured
        } else {
            Pipeline::Family
        };
        let mut targets = Vec::new();
        let mut rows = view.objects(iri, "target").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                bail!("{iri} ga:target must name an IRI")
            };
            ensure!(
                targets.len() < MAX_TARGETS,
                "{iri} declares more than {MAX_TARGETS} targets"
            );
            targets.push(DefinedTarget::read(view, target).await?);
        }
        ensure!(
            !targets.is_empty(),
            "{} declares ga:Project {iri} without a ga:target",
            file.relative
        );
        targets.sort_by(|a, b| a.iri.cmp(&b.iri));
        let mut sources = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path ?fragment WHERE {{ {} OPTIONAL {{ {} \
                 BIND(true AS ?fragment) }} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "?use {} ?path",
                        grapharch_core::namespace::term("sourcePath")
                    ),
                    0
                ),
                view.pattern(
                    &format!(
                        "?use {} {}",
                        grapharch_core::namespace::term("collectorType"),
                        grapharch_core::namespace::term(
                            "MarkdownFileCollector"
                        )
                    ),
                    1
                )
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(path) = &row["path"] else {
                bail!("ga:sourcePath must be a literal")
            };
            ensure!(
                sources.len() < 4096,
                "{} names more than 4096 source paths",
                file.relative
            );
            sources.push(path.value().to_owned());
        }
        Ok(Self {
            sources,
            iri: iri.clone(),
            definitions: file.file.path().to_owned(),
            relative: file.relative.clone(),
            title,
            slug,
            pipeline,
            targets,
        })
    }

    /// Targets whose output is a rendered specification or its PDF, rather
    /// than a website.
    pub(in crate::app::quick_build) fn specifications(
        &self,
    ) -> impl Iterator<Item = &DefinedTarget> {
        self.targets
            .iter()
            .filter(|target| target.renderer != Renderer::Website)
    }

    /// The slug of the project's specification folder as the knowledge graph
    /// declares it: the specification edition target's `ga:slug`, else the
    /// project's; `None` when neither declares one.
    pub(in crate::app::quick_build) fn declared_slug(&self) -> Option<&Slug> {
        self.targets
            .iter()
            .find(|target| {
                matches!(
                    target.renderer,
                    Renderer::Specification | Renderer::SpecificationPages
                )
            })
            .and_then(|target| target.slug.as_ref())
            .or(self.slug.as_ref())
    }

    /// The website target this project's specifications are published in:
    /// its one website target when the project is a website only, or the
    /// website target that declares it contains the others.
    pub(in crate::app::quick_build) fn site(&self) -> Option<&DefinedTarget> {
        let websites: Vec<&DefinedTarget> = self
            .targets
            .iter()
            .filter(|target| target.renderer == Renderer::Website)
            .collect(); // bounded: MAX_TARGETS.
        match websites.as_slice() {
            [only]
                if self.specifications().next().is_none() ||
                    !only.contains.is_empty() =>
            {
                Some(only)
            },
            _ => None,
        }
    }
}

impl DefinedTarget {
    async fn read(view: &RevisionView, iri: &NamedNode) -> Result<Self> {
        let renderer = view.renderer(iri).await?;
        let destination = view.text(iri, "destination").await?;
        let profile = match view.optional(iri, "profile").await? {
            None => None,
            Some(Term::NamedNode(profile)) => Some(profile),
            Some(_) => bail!("{iri} ga:profile must name an IRI"),
        };
        let slug = Slug::declared(view, iri).await?;
        let mut address = None;
        for field in ["thisVersion", "latestVersion"] {
            if address.is_none() &&
                let Some(value) = view.optional(iri, field).await?
            {
                let Term::NamedNode(value) = value else {
                    bail!("{iri} ga:{field} must be an IRI")
                };
                address = Some(url::Url::parse(value.as_str())?);
            }
        }
        let mut contains = Vec::new();
        let mut rows = view.objects(iri, "containsTarget").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                bail!("{iri} ga:containsTarget must name an IRI")
            };
            ensure!(
                contains.len() < MAX_TARGETS,
                "{iri} contains more than {MAX_TARGETS} targets"
            );
            contains.push(target.clone());
        }
        Ok(Self {
            iri: iri.clone(),
            renderer,
            destination,
            profile,
            slug,
            address,
            contains,
        })
    }
}
