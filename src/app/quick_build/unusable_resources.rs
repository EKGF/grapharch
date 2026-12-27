//! GraphArch resources in the collected data that are incomplete or wrong.
//! One in the project's own definitions ends the build. One in data, whether
//! a file of the repository or a source that the project names, is no
//! GraphArch resource: the data is kept without the statements that make it
//! one, and an issue says why.
use {
    super::{definitions::OwnDefinitions, discover::Inventory},
    anyhow::{Result, bail},
    grapharch_collector_support::{
        restated::RestatedContribution,
        unusable_resources::UnusableResources,
    },
    grapharch_core::{
        Collector,
        CollectorUse,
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
/// The classes whose resources only GraphArch makes, from files it retains.
const GENERATED: [&str; 3] = ["BinaryAsset", "TextAsset", "FletcherDiagram"];

/// The contribution of one source: its processor and the source's name.
type Contribution = (NamedNode, String);

/// The data of one website: what these processors collected.
pub(crate) struct CollectedData<'a> {
    dataset:    &'a Dataset,
    project:    &'a NamedNode,
    /// Says which files are the project's own definitions.
    inventory:  Option<&'a Inventory>,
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
            inventory: Some(inventory),
            processors,
        })
    }

    /// What `processor` alone collected, none of it definitions.
    pub(crate) fn of(
        dataset: &'a Dataset,
        project: &'a NamedNode,
        processor: NamedNode,
    ) -> Self {
        Self {
            dataset,
            project,
            inventory: None,
            processors: BTreeSet::from([processor]),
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
        let own = match self.inventory {
            Some(inventory) => {
                Some(OwnDefinitions::read(&view, inventory).await?)
            },
            None => None,
        };
        let mut found: BTreeMap<Contribution, UnusableResources> =
            BTreeMap::new(); // bounded: as `processors`.
        let checks: BTreeMap<&str, ClassCheck> = ClassCheck::all()
            .map(|check| (check.class(), check))
            .collect(); // bounded: the fixed vocabulary schema.
        for class in checks.keys().copied().chain(GENERATED) {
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
                    let Err(refused) =
                        self.require(&view, checks.get(class), subject).await
                    else {
                        continue;
                    };
                    if let Some(own) =
                        own.as_ref().filter(|own| own.contains(source))
                    {
                        bail!(
                            "{} describes an unusable ga:{class}: {refused:#}",
                            own.relative(source)
                        );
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
        check: Option<&ClassCheck>,
        subject: &NamedNode,
    ) -> Result<()> {
        match check {
            Some(check) => {
                check.require(view, subject, Some(self.project)).await
            },
            None => bail!("only GraphArch itself makes one"),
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
            .chain(GENERATED)
            .map(|class| term(class).to_string())
            .collect::<Vec<_>>() // bounded: the fixed vocabulary schema.
            .join(" ")
    }
}
