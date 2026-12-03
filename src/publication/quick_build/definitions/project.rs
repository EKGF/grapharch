//! The projects and targets a selected definitions file declares.
use {
    super::detect::DefinitionFile,
    crate::publication::{
        Renderer,
        collect::{Collector, RdfFile},
        dataset::Dataset,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::path::PathBuf,
};

/// Most targets one defined project may publish.
const MAX_TARGETS: usize = 16;

/// One target of a defined project.
#[derive(Clone, Debug)]
pub(in crate::publication::quick_build) struct DefinedTarget {
    pub(in crate::publication::quick_build) iri:         NamedNode,
    pub(in crate::publication::quick_build) renderer:    Renderer,
    pub(in crate::publication::quick_build) destination: String,
    pub(in crate::publication::quick_build) profile:     Option<NamedNode>,
    /// The target's published address, `ga:thisVersion` or else
    /// `ga:latestVersion`.
    pub(in crate::publication::quick_build) address:     Option<url::Url>,
    /// Targets this one declares it contains (`ga:containsTarget`).
    // bounded: MAX_TARGETS.
    pub(in crate::publication::quick_build) contains: Vec<NamedNode>,
}

/// How a defined project's content is collected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::publication::quick_build) enum Pipeline {
    /// The project names its collectors (`ga:collector`): an exact-revision
    /// build of the current commit.
    Configured,
    /// The project's publication hints select its family from the tree.
    Family,
}

/// One project of a selected definitions file.
#[derive(Clone, Debug)]
pub(in crate::publication::quick_build) struct DefinedProject {
    pub(in crate::publication::quick_build) iri:         NamedNode,
    pub(in crate::publication::quick_build) definitions: PathBuf,
    pub(in crate::publication::quick_build) relative:    String,
    pub(in crate::publication::quick_build) title:       Option<String>,
    pub(in crate::publication::quick_build) pipeline:    Pipeline,
    /// Repository files the definitions collect as specification content
    /// (`ga:sourcePath`), whose home is the specification.
    // bounded: the definitions file's capped statements.
    pub(in crate::publication::quick_build) sources: Vec<String>,
    /// The Markdown files the definitions collect as specification
    /// fragments (`ga:MarkdownFileCollector`), whose home is the
    /// specification rather than a website page.
    // bounded: as above.
    pub(in crate::publication::quick_build) fragments: Vec<String>,
    // bounded: MAX_TARGETS, in IRI order.
    pub(in crate::publication::quick_build) targets:     Vec<DefinedTarget>,
}

impl DefinedProject {
    /// Read every project `file` declares, in IRI order.
    pub(in crate::publication::quick_build) async fn read(
        file: &DefinitionFile,
    ) -> Result<Vec<Self>> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let collected = RdfFile::new(
            "urn:grapharch:definitions-inspection",
            "urn:grapharch:definitions-inspection",
            file.path.clone(),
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
        let mut fragments = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path ?fragment WHERE {{ {} OPTIONAL {{ {} \
                 BIND(true AS ?fragment) }} }} ORDER BY ?path",
                view.pattern(
                    &format!(
                        "?use {} ?path",
                        crate::publication::term("sourcePath")
                    ),
                    0
                ),
                view.pattern(
                    &format!(
                        "?use {} {}",
                        crate::publication::term("collectorType"),
                        crate::publication::term("MarkdownFileCollector")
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
            if row.get("fragment").is_some() {
                fragments.push(path.value().to_owned());
            }
        }
        Ok(Self {
            sources,
            fragments,
            iri: iri.clone(),
            definitions: file.path.clone(),
            relative: file.relative.clone(),
            title,
            pipeline,
            targets,
        })
    }

    /// Targets whose output is a rendered specification or its PDF, rather
    /// than a website.
    pub(in crate::publication::quick_build) fn specifications(
        &self,
    ) -> impl Iterator<Item = &DefinedTarget> {
        self.targets
            .iter()
            .filter(|target| target.renderer != Renderer::Website)
    }

    /// The website target this project's specifications are published in:
    /// its one website target when the project is a website only, or the
    /// website target that declares it contains the others.
    pub(in crate::publication::quick_build) fn site(
        &self,
    ) -> Option<&DefinedTarget> {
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
            address,
            contains,
        })
    }
}
