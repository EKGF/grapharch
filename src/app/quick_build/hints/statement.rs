//! The statements of one resource that refines a website.
use {
    super::{super::definitions::SiteTarget, files::HintPlace, rules::Rule},
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most statements that one resource makes about a website.
const MAX_STATEMENTS: usize = 8192;
/// Most resources that refine one website.
const MAX_NODES: usize = 256;

/// The files that hints are read from, by the name a contribution records.
// bounded: the definitions files of one repository.
pub(super) type Places = BTreeMap<String, HintPlace>;

/// How specific a resource is about the website. The most specific one
/// decides a property as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Specificity {
    /// A site overlay, or a project and its profile.
    Project,
    /// A website target and its profile.
    Target,
}

/// A resource that states something about the website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HintNode {
    pub(super) node:        NamedNode,
    pub(super) specificity: Specificity,
    /// Its `dct:title` is the title of the website. The titles of a profile
    /// or a target name that resource itself.
    pub(super) titled:      bool,
    /// The specifications of the project have the same resource, so what it
    /// states can be about them.
    pub(super) shared:      bool,
}

/// One value that a file states about the website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HintStatement {
    pub(super) property:    NamedNode,
    pub(super) value:       Term,
    pub(super) node:        NamedNode,
    pub(super) specificity: Specificity,
    pub(super) file:        String,
    pub(super) place:       HintPlace,
    /// The statement is of a shared [`HintNode`].
    pub(super) shared:      bool,
}

impl HintNode {
    pub(super) fn overlay(node: NamedNode) -> Self {
        Self {
            node,
            specificity: Specificity::Project,
            titled: true,
            shared: false,
        }
    }

    /// `project` with its profile, and its site with its profile.
    pub(super) async fn of_project(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<Self>> {
        let site = SiteTarget::of(view, project).await?;
        // The profiles of the project's other targets.
        let mut others = Vec::new(); // bounded: MAX_TARGETS of a project.
        let mut specified = false;
        let mut rows = view.objects(project, "target").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                bail!("{project} ga:target must name an IRI")
            };
            if site.as_ref().is_some_and(|site| site.iri() == target) {
                continue;
            }
            specified = true;
            others.extend(Self::profile(view, target).await?);
        }
        let node = |node: NamedNode, specificity, shared| {
            Self { node, specificity, titled: false, shared }
        };
        let mut nodes = vec![Self {
            titled: true,
            ..node(project.clone(), Specificity::Project, specified)
        }];
        if let Some(profile) = Self::profile(view, project).await? {
            let shared = others.contains(&profile);
            nodes.push(node(profile, Specificity::Project, shared));
        }
        if let Some(site) = site {
            if let Some(profile) = Self::profile(view, site.iri()).await? {
                let shared = others.contains(&profile);
                nodes.push(node(profile, Specificity::Target, shared));
            }
            nodes.push(node(
                site.iri().clone(),
                Specificity::Target,
                false,
            ));
        }
        Ok(nodes)
    }

    async fn profile(
        view: &RevisionView,
        owner: &NamedNode,
    ) -> Result<Option<NamedNode>> {
        Ok(match view.optional(owner, "profile").await? {
            None => None,
            Some(Term::NamedNode(node)) => Some(node),
            Some(_) => bail!("{owner} ga:profile must name a resource"),
        })
    }

    /// The resources of `class` that the files of `places` declare, with the
    /// file, in the order of their files.
    pub(super) async fn declared(
        view: &RevisionView,
        class: &str,
        places: &Places,
    ) -> Result<Vec<(String, NamedNode)>> {
        let mut found = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?node ?file WHERE {{ {} GRAPH <{CONTROL}> {{ \
                 {} ?_attempt0 {} ?file }} }} ORDER BY ?file ?node",
                view.pattern(&format!("?node a {}", term(class)), 0),
                Dataset::logical_attempt(0),
                term("source")
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            // Collection names blank nodes, so every resource has an IRI.
            let (Term::NamedNode(node), Term::Literal(file)) =
                (&row["node"], &row["file"])
            else {
                continue;
            };
            if !places.contains_key(file.value()) {
                continue;
            }
            if found.len() == MAX_NODES {
                bail!(
                    "more than {MAX_NODES} ga:{class} resources refine the \
                     website"
                );
            }
            found.push((file.value().to_owned(), node.clone()));
        }
        Ok(found)
    }

    /// What the files of `places` state about this resource.
    pub(super) async fn statements(
        &self,
        view: &RevisionView,
        places: &Places,
    ) -> Result<Vec<HintStatement>> {
        let mut statements = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?property ?value ?file WHERE {{ {} GRAPH \
                 <{CONTROL}> {{ {} ?_attempt0 {} ?file }} }} ORDER BY ?file \
                 ?property ?value",
                view.pattern(&format!("{} ?property ?value", self.node), 0),
                Dataset::logical_attempt(0),
                term("source")
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(property), Term::Literal(file)) =
                (&row["property"], &row["file"])
            else {
                continue;
            };
            let Some(place) = places.get(file.value()) else {
                continue
            };
            let rule = Rule::of(property);
            if rule.is_own() || (rule.is_title() && !self.titled) {
                continue;
            }
            if statements.len() == MAX_STATEMENTS {
                bail!(
                    "{} makes more than {MAX_STATEMENTS} statements",
                    self.node
                );
            }
            statements.push(HintStatement {
                property:    property.clone(),
                value:       row["value"].clone(),
                node:        self.node.clone(),
                specificity: self.specificity,
                file:        file.value().to_owned(),
                place:       *place,
                shared:      self.shared,
            });
        }
        Ok(statements)
    }
}
