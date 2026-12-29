//! GraphArch resources in the collected data that are incomplete or wrong.
//! One in the project's own definitions ends the build. One in data, whether
//! a file of the repository or a source that the project names, is no
//! GraphArch resource: the data is kept without the statements that make it
//! one, and an issue says why.
use {
    super::{
        definitions::OwnDefinitions,
        discover::Inventory,
        hints::PROCESSOR as SITE_HINTS,
    },
    anyhow::{Result, bail},
    grapharch_collector_support::{
        restated::RestatedContribution,
        unusable_resources::UnusableResources,
    },
    grapharch_core::{
        Collector,
        CollectorUse,
        Mistake,
        collect_all,
        dataset::{CONTROL, Dataset, Rows},
        namespace::{RDF_TYPE, term},
        view::{ClassCheck, RevisionView},
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
};

const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
/// The classes whose resources GraphArch makes, from files it retains, and
/// what it needs of each to publish it.
const GENERATED: [(&str, &[&str]); 3] = [
    ("BinaryAsset", &[
        "route",
        "format",
        "contentDigest",
        "contentSize",
        "chunk",
    ]),
    ("TextAsset", &["route", "format", "body"]),
    ("FletcherDiagram", &[
        "route",
        "sourcePath",
        "typstImageSource",
        "body",
        "asset",
    ]),
];

/// Collects the definitions of a declared website.
pub(crate) const WEBSITE_DEFINITIONS: &str =
    "urn:grapharch:website-definitions";
/// Collects the definitions of a project's RDF targets.
pub(in crate::app::quick_build) const RDF_TARGET_DEFINITIONS: &str =
    "urn:grapharch:rdf-target-definitions";
/// Collects the other definitions files of a project.
pub(in crate::app::quick_build) const MORE_DEFINITIONS: &str =
    "urn:grapharch:more-definitions";

/// The contribution of one source: its processor and the source's name.
type Contribution = (NamedNode, String);

/// Which contributions are the project's own definitions.
enum Own<'a> {
    /// Those of the files that this inventory says are.
    Files(&'a Inventory),
    /// Those of this processor, if any.
    Processor(Option<NamedNode>),
}

/// The data of one publication: what these processors collected.
pub(crate) struct CollectedData<'a> {
    dataset:    &'a Dataset,
    project:    &'a NamedNode,
    own:        Own<'a>,
    // bounded: the discovery source budget and the configured collectors.
    processors: BTreeSet<NamedNode>,
}

impl<'a> CollectedData<'a> {
    /// What `processors` and the collectors that the project configures
    /// collected. `inventory` says which files are the project's own
    /// definitions.
    pub(super) async fn new(
        dataset: &'a Dataset,
        project: &'a NamedNode,
        inventory: &'a Inventory,
        mut processors: BTreeSet<NamedNode>,
    ) -> Result<Self> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project.as_str()).await?,
        );
        processors.extend(
            CollectorUse::configured(&view, project)
                .await?
                .into_iter()
                .filter(|used| used.kind.reads_graph_data())
                .map(|used| used.processor),
        );
        Ok(Self {
            dataset,
            project,
            own: Own::Files(inventory),
            processors,
        })
    }

    /// What `processors` collected, of which `definitions` collected the
    /// project's own definitions.
    pub(crate) fn of(
        dataset: &'a Dataset,
        project: &'a NamedNode,
        processors: BTreeSet<NamedNode>,
        definitions: Option<NamedNode>,
    ) -> Self {
        Self {
            dataset,
            project,
            own: Own::Processor(definitions),
            processors,
        }
    }

    /// Write the data that has unusable resources again without them, until
    /// what is left is usable: a resource can need another one.
    pub(crate) async fn leave_out_unusable(
        &self,
        writer: &GraphWriter,
    ) -> Result<()> {
        if !self.states_grapharch_resources().await? {
            return Ok(());
        }
        loop {
            // Each round leaves out at least one more statement.
            let unusable = self.find_unusable().await?;
            if unusable.is_empty() {
                return Ok(());
            }
            let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: as `processors`.
            for ((processor, source), resources) in unusable {
                work.push(Arc::new(
                    RestatedContribution::new(
                        self.dataset,
                        self.project,
                        processor,
                        source,
                        resources,
                    )
                    .await?,
                ));
            }
            collect_all(work, writer, 4).await?;
        }
    }

    /// Fail when the project's own definitions describe a resource of a class
    /// that GraphArch makes, and nothing gives it what publishing it needs.
    /// They are no data, and the check of the definitions themselves knows
    /// only the classes that a project configures. Collectors can complete
    /// such a resource, so this comes after them.
    pub(crate) async fn require_complete_assets(&self) -> Result<()> {
        if let Own::Processor(None) = self.own {
            return Ok(());
        }
        let snapshot = self
            .dataset
            .snapshot_document_input_for(self.project.as_str())
            .await?;
        let view = RevisionView::new(self.dataset.clone(), snapshot);
        let files = match self.own {
            Own::Files(inventory) => {
                Some(OwnDefinitions::read(&view, inventory).await?)
            },
            Own::Processor(_) => None,
        };
        for (class, needed) in GENERATED {
            for stated in Self::made_by(&view, class).await? {
                let mut rows = Self::statements(
                    &view,
                    "",
                    &format!("?subject <{RDF_TYPE}> {stated}"),
                )
                .await?;
                while let Some(row) = rows.next().await? {
                    let (
                        Term::NamedNode(processor),
                        Term::Literal(source),
                        Term::NamedNode(subject),
                    ) = (&row["collector"], &row["source"], &row["subject"])
                    else {
                        continue;
                    };
                    let own = match processor.as_str() {
                        WEBSITE_DEFINITIONS |
                        RDF_TARGET_DEFINITIONS |
                        MORE_DEFINITIONS => true,
                        // Files elsewhere can have hints too, and the
                        // definitions can be data as well.
                        name => {
                            match (&self.own, &files) {
                                (Own::Processor(own), _) => {
                                    own.as_ref() == Some(processor)
                                },
                                (_, Some(files)) => {
                                    (name == SITE_HINTS ||
                                        self.processors.contains(processor)) &&
                                        files.contains(source.value())
                                },
                                _ => false,
                            }
                        },
                    };
                    if !own {
                        continue;
                    }
                    for name in needed {
                        let mut values = view.objects(subject, name).await?;
                        if values.next().await?.is_some() {
                            continue;
                        }
                        drop(values);
                        return view
                            .refuse(Mistake::new(
                                subject,
                                format!(
                                    "has no ga:{name}, which GraphArch states \
                                     of each ga:{class} that it makes"
                                ),
                                "Name the file in a ga:CollectorUse, which \
                                 makes the resource, or remove its class",
                            ))
                            .await;
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether the data names a GraphArch class of a resource or a class.
    /// Most websites have none, and need no further look.
    async fn states_grapharch_resources(&self) -> Result<bool> {
        let snapshot = self
            .dataset
            .snapshot_collected_for(self.project.as_str())
            .await?;
        let view = RevisionView::new(self.dataset.clone(), snapshot);
        let mut rows = Self::statements(
            &view,
            &format!(
                "VALUES ?relation {{ <{RDF_TYPE}> <{SUBCLASS}> }} VALUES \
                 ?class {{ {} }}",
                Self::classes()
            ),
            "?subject ?relation ?class",
        )
        .await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(processor) = &row["collector"] &&
                self.processors.contains(processor)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The unusable resources of each contribution.
    async fn find_unusable(
        &self,
    ) -> Result<BTreeMap<Contribution, UnusableResources>> {
        let snapshot = self
            .dataset
            .snapshot_document_input_for(self.project.as_str())
            .await?;
        let view = RevisionView::new(self.dataset.clone(), snapshot);
        let files = match self.own {
            Own::Files(inventory) => {
                Some(OwnDefinitions::read(&view, inventory).await?)
            },
            Own::Processor(_) => None,
        };
        let mut found: BTreeMap<Contribution, UnusableResources> =
            BTreeMap::new(); // bounded: as `processors`.
        let checks: BTreeMap<&str, ClassCheck> = ClassCheck::all()
            .map(|check| (check.class(), check))
            .collect(); // bounded: the fixed vocabulary schema.
        for class in checks
            .keys()
            .copied()
            .chain(GENERATED.map(|(class, _)| class))
        {
            for stated in Self::made_by(&view, class).await? {
                let mut rows = Self::statements(
                    &view,
                    "",
                    &format!("?subject <{RDF_TYPE}> {stated}"),
                )
                .await?;
                while let Some(row) = rows.next().await? {
                    let (
                        Term::NamedNode(processor),
                        Term::Literal(source),
                        Term::NamedNode(subject),
                    ) = (&row["collector"], &row["source"], &row["subject"])
                    else {
                        continue;
                    };
                    let source = source.value();
                    if !self.processors.contains(processor) ||
                        !view.has_type(subject, class).await?
                    {
                        continue;
                    }
                    let Err(refused) = self
                        .require(&view, class, checks.get(class), subject)
                        .await
                    else {
                        continue;
                    };
                    let own = match (&self.own, &files) {
                        (_, Some(own)) => own.contains(source),
                        (Own::Processor(own), _) => {
                            own.as_ref() == Some(processor)
                        },
                        _ => false,
                    };
                    if own {
                        // `require_complete_assets` decides about these.
                        if !checks.contains_key(class) {
                            continue;
                        }
                        return Err(view.placed(refused).await);
                    }
                    found
                        .entry((processor.clone(), source.to_owned()))
                        .or_default()
                        .leave_out(
                            subject,
                            &stated,
                            class,
                            &format!("{refused:#}"),
                        );
                }
            }
        }
        Ok(found)
    }

    /// Fail when `subject` is not usable as a resource of the class that
    /// `check` is for, or of one that has no check because no source may
    /// state it.
    async fn require(
        &self,
        view: &RevisionView,
        class: &str,
        check: Option<&ClassCheck>,
        subject: &NamedNode,
    ) -> Result<()> {
        match check {
            Some(check) => {
                check.require(view, subject, Some(self.project)).await
            },
            None => {
                bail!(Mistake::new(
                    subject,
                    format!(
                        "is described as a ga:{class}, which only GraphArch \
                         itself makes"
                    ),
                    "Give it a class of your own",
                ))
            },
        }
    }

    /// `class` and each class of the sources beneath it.
    async fn made_by(
        view: &RevisionView,
        class: &str,
    ) -> Result<Vec<NamedNode>> {
        let class = term(class);
        let pattern = view.pattern(&format!("?made <{SUBCLASS}> {class}"), 0);
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?made WHERE {{ {pattern} }} ORDER BY ?made"
            ))
            .await?;
        // bounded: the subclasses that repositories define of one class.
        let mut made = vec![class.clone()];
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(subclass) = &row["made"] &&
                *subclass != class
            {
                made.push(subclass.clone());
            }
        }
        Ok(made)
    }

    /// Every match of `pattern`, with the contribution that states it.
    async fn statements(
        view: &RevisionView,
        values: &str,
        pattern: &str,
    ) -> Result<Rows> {
        view.dataset()
            .select(format!(
                "SELECT DISTINCT ?subject ?collector ?source WHERE {{ \
                 {values} {} GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \
                 \"collect\" ; {} ?collector ; {} ?source }} }}",
                view.pattern(pattern, 0),
                Dataset::logical_attempt(0),
                term("stage"),
                term("collector"),
                term("source")
            ))
            .await
    }

    /// The names of the checked classes, for a query.
    fn classes() -> String {
        ClassCheck::all()
            .map(|check| check.class())
            .chain(GENERATED.map(|(class, _)| class))
            .map(|class| term(class).to_string())
            .collect::<Vec<_>>() // bounded: the fixed vocabulary schema.
            .join(" ")
    }
}
