//! The projects and targets a selected definitions file declares.
use {
    super::{
        aliases::RouteAlias,
        detect::DefinitionFile,
        revision::{ContentRevision, ContentRevisions},
        site_target::{MAX_TARGETS, SiteTarget},
    },
    anyhow::{Result, bail, ensure},
    grapharch_collectors_git::checkouts::Checkouts,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        CollectorUse,
        dataset::Dataset,
        definitions::Renderer,
        pdf_name::Slug,
        publication_url::PublicationUrl,
        view::RevisionView,
        website_address::WebsiteAddress,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::{path::PathBuf, sync::Arc},
};

/// One target of a defined project.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct DefinedTarget {
    pub(in crate::app::quick_build) iri:            NamedNode,
    pub(in crate::app::quick_build) renderer:       Renderer,
    pub(in crate::app::quick_build) destination:    String,
    /// The target's declared `ga:slug`.
    pub(in crate::app::quick_build) slug:           Option<Slug>,
    /// See [`WebsiteAddress::formerly_stated_by`].
    pub(in crate::app::quick_build) former_address: Option<PublicationUrl>,
    /// Where this very version of a specification is published,
    /// `ga:thisVersion`.
    pub(super) this_version:                        Option<url::Url>,
    /// Further addresses of its output (`ga:routeAlias`).
    pub(super) aliases:                             Vec<RouteAlias>,
    /// Its own `ga:contentRevision`s, which replace the project's.
    revisions:                                      ContentRevisions,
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
    /// One of its collectors reads from another address or runs a tool.
    pub(in crate::app::quick_build) needs_trust: bool,
    /// Repository files the definitions collect as specification content
    /// (`ga:sourcePath`); a generated specification of one is superseded.
    // bounded: the definitions file's capped statements.
    pub(in crate::app::quick_build) sources: Vec<String>,
    // bounded: MAX_TARGETS, in IRI order.
    pub(in crate::app::quick_build) targets:     Vec<DefinedTarget>,
    /// See [`Self::site`].
    site:                                        Option<SiteTarget>,
    /// The `ga:contentRevision`s of every target without its own.
    revisions:                                   ContentRevisions,
}

impl DefinedProject {
    /// Read every project `file` declares, in IRI order.
    pub(in crate::app::quick_build) async fn read(
        file: &DefinitionFile,
    ) -> Result<Vec<Self>> {
        let dataset = Dataset::memory()?;
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let inspection =
            NamedNode::new_unchecked("urn:grapharch:definitions-inspection");
        let writer = writer.identifying(Arc::new(
            Checkouts::around(&inspection, file.file.path()).await?,
        ));
        let collected = RdfFile::new(
            inspection.as_str(),
            inspection.as_str(),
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
        let collectors = CollectorUse::configured(view, iri).await?;
        let pipeline = if collectors.is_empty() {
            Pipeline::Family
        } else {
            Pipeline::Configured
        };
        let needs_trust = collectors
            .iter()
            .any(|collector| collector.kind.needs_trust());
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
        let revisions = ContentRevisions::read(view, iri).await?;
        // A website is built from the current commit only.
        if let Some(website) = targets.iter().find(|target| {
            target.renderer == Renderer::Website && !target.revisions.is_empty()
        }) {
            bail!(
                "{} is a website target, which publishes the current commit; \
                 state ga:contentRevision on a specification target or on its \
                 project",
                website.iri
            )
        }
        ensure!(
            revisions.is_empty() ||
                targets
                    .iter()
                    .any(|target| target.renderer != Renderer::Website),
            "{iri} has ga:contentRevision and no specification target to \
             publish from it"
        );
        Ok(Self {
            sources,
            iri: iri.clone(),
            definitions: file.file.path().to_owned(),
            relative: file.relative.clone(),
            title,
            slug,
            pipeline,
            needs_trust,
            targets,
            site: SiteTarget::of(view, iri).await?,
            revisions,
        })
    }

    /// The revisions that `target` publishes; none for the current commit.
    fn revisions_of<'a>(
        &'a self,
        target: &'a DefinedTarget,
    ) -> &'a ContentRevisions {
        if target.revisions.is_empty() {
            &self.revisions
        } else {
            &target.revisions
        }
    }

    /// The content revisions of the project's specifications; empty when
    /// they are built from the current commit.
    pub(super) fn content_revisions(&self) -> Result<ContentRevisions> {
        let mut revisions = ContentRevisions::default();
        for target in self.specifications() {
            let own = self.revisions_of(target);
            revisions.pull_requests |= own.pull_requests;
            for revision in &own.declared {
                if !revisions.contains(revision) {
                    revisions.declared.push(revision.clone());
                }
            }
        }
        ensure!(
            !revisions.pull_requests || !revisions.declared.is_empty(),
            "{} publishes ga:OpenPullRequests only; name the branch that is \
             published beside them, such as `ga:contentRevision \"main\"`",
            self.iri
        );
        if !revisions.is_empty() &&
            let Some(target) = self
                .specifications()
                .find(|target| self.revisions_of(target).is_empty())
        {
            bail!(
                "{} has no ga:contentRevision and other targets of {} have; \
                 state the revisions on the project, or on each target",
                target.iri,
                self.iri
            )
        }
        Ok(revisions)
    }

    /// The project as `revision` publishes it: `controlling`, the project of
    /// the revision's own definitions when it names them, without the
    /// targets that this one publishes from other revisions only.
    pub(super) fn at(
        &self,
        revision: &ContentRevision,
        mut controlling: Self,
    ) -> Self {
        controlling.targets.retain(|target| {
            self.specifications().all(|declared| {
                declared.iri != target.iri ||
                    self.revisions_of(declared).contains(revision)
            })
        });
        controlling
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

    /// The website target that the generated site stands for, which this
    /// project's specifications are published in.
    pub(in crate::app::quick_build) fn site(&self) -> Option<&DefinedTarget> {
        let site = self.site.as_ref()?;
        self.targets.iter().find(|target| target.iri == *site.iri())
    }
}

impl DefinedTarget {
    async fn read(view: &RevisionView, iri: &NamedNode) -> Result<Self> {
        let renderer = view.renderer(iri).await?;
        let destination = view.text(iri, "destination").await?;
        let slug = Slug::declared(view, iri).await?;
        let (former_address, this_version) = if renderer == Renderer::Website {
            (
                WebsiteAddress::formerly_stated_by(view, iri).await?,
                None,
            )
        } else {
            (
                None,
                published_address(view, iri, "thisVersion").await?,
            )
        };
        Ok(Self {
            iri: iri.clone(),
            renderer,
            destination,
            slug,
            former_address,
            this_version,
            aliases: RouteAlias::read(view, iri).await?,
            revisions: ContentRevisions::read(view, iri).await?,
        })
    }
}

/// The address that `node` states with `field`.
pub(super) async fn published_address(
    view: &RevisionView,
    node: &NamedNode,
    field: &str,
) -> Result<Option<url::Url>> {
    match view.optional(node, field).await? {
        None => Ok(None),
        Some(Term::NamedNode(address)) => {
            Ok(Some(url::Url::parse(address.as_str())?))
        },
        Some(_) => bail!("{node} ga:{field} must be an IRI"),
    }
}
