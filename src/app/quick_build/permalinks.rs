//! Routes a site overlay pins for source files: `ga:filePermalink [
//! ga:sourcePath "vocab/core.ttl" ; ga:permalink "/core/" ]`. A pinned
//! route outlasts any change to the file's content or to the generated
//! route scheme. A `ga:slug` stated on an ontology or concept scheme IRI
//! names its slug.
//!
//! Any RDF file may state both. The project's own definitions come first, and
//! a wrong value in them ends the build; a wrong value in another file is a
//! quality issue.
use {
    super::{
        definitions::{OwnDefinitions, Statement},
        discover::Inventory,
    },
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        dataset::identity,
        namespace::term,
        page::route,
        pdf_name::Slug,
        site_issue::SiteIssue,
        view::RevisionView,
    },
    grapharch_documentors_rdf::RdfSource,
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet, btree_map::Entry},
};

/// Most permalinks one website uses.
const MAX_PERMALINKS: usize = 4096;

/// The pinned route of each source path, and the declared slug of each
/// naming IRI.
#[derive(Default)]
pub(super) struct Permalinks {
    // bounded: MAX_PERMALINKS.
    routes: BTreeMap<String, String>,
    // bounded: one per collected model file.
    slugs:  BTreeMap<NamedNode, Slug>,
    // bounded: one per property and file.
    issues: BTreeMap<(&'static str, String), SiteIssue>,
}

impl Permalinks {
    /// The permalinks and slugs declared in the revision. A permalink names
    /// a collected RDF file with a page, once, with a valid route.
    pub(super) async fn read(
        view: &RevisionView,
        inventory: &Inventory,
        project: &NamedNode,
        sources: &[RdfSource],
    ) -> Result<Self> {
        let own = OwnDefinitions::read(view, inventory).await?;
        let mut permalinks = Self::default();
        // bounded: one per collected RDF file.
        let pages: BTreeSet<&str> = sources
            .iter()
            .filter(|source| source.has_page())
            .map(|source| source.relative.as_str())
            .collect();
        // The hints that count are about the profile of a generated website. A
        // declared one may state them on any of its resources.
        let declared = view
            .objects(project, "target")
            .await?
            .next()
            .await?
            .is_some();
        let counts = if declared {
            String::new()
        } else {
            view.pattern(
                &format!(
                    "{} {} ?entry",
                    identity("quick-profile", &[project.as_str()]),
                    term("filePermalink")
                ),
                1,
            )
        };
        permalinks
            .declare(
                view,
                &own,
                "ga:permalink",
                &format!(
                    "?overlay {} ?entry . ?entry {} ?subject ; {} ?value",
                    term("filePermalink"),
                    term("sourcePath"),
                    term("permalink")
                ),
                &counts,
                |found, statement| found.pin(statement, &pages),
            )
            .await?;
        let roots: Vec<String> = sources
            .iter()
            .filter_map(|source| source.model.as_ref()?.1.as_ref())
            .map(ToString::to_string)
            .collect(); // bounded: one per collected model file.
        if !roots.is_empty() {
            permalinks
                .declare(
                    view,
                    &own,
                    "ga:slug",
                    &format!(
                        "VALUES ?subject {{ {} }} ?subject {} ?value",
                        roots.join(" "),
                        term("slug")
                    ),
                    "",
                    Self::name,
                )
                .await?;
        }
        Ok(permalinks)
    }

    /// Apply each statement that `pattern` and `counts` match: first those of
    /// the project's own definitions, then those of other files about anything
    /// else.
    async fn declare(
        &mut self,
        view: &RevisionView,
        own: &OwnDefinitions<'_>,
        property: &'static str,
        pattern: &str,
        counts: &str,
        apply: impl Fn(&mut Self, &Statement) -> Result<()>,
    ) -> Result<()> {
        // bounded: what `apply` accepts of the definitions.
        let mut decided = BTreeSet::new();
        let mut rows = Statement::rows(view, pattern, counts).await?;
        while let Some(statement) = Statement::next(&mut rows).await? {
            if own.contains(&statement.file) {
                apply(self, &statement)?;
                decided.insert(statement.subject.to_string());
            }
        }
        let mut rows = Statement::rows(view, pattern, counts).await?;
        while let Some(statement) = Statement::next(&mut rows).await? {
            if own.contains(&statement.file) ||
                decided.contains(&statement.subject.to_string())
            {
                continue;
            }
            if let Err(error) = apply(self, &statement) {
                let file = own.relative(&statement.file);
                self.issues.entry((property, file.clone())).or_insert_with(
                    || {
                        SiteIssue::UnusableHint {
                            file,
                            property: property.to_owned(),
                            reason: format!("{error:#}"),
                        }
                    },
                );
            }
        }
        Ok(())
    }

    /// Pin the route of one of `pages`.
    fn pin(
        &mut self,
        statement: &Statement,
        pages: &BTreeSet<&str>,
    ) -> Result<()> {
        let (Term::Literal(path), Term::Literal(link)) =
            (&statement.subject, &statement.value)
        else {
            bail!(
                "a ga:filePermalink entry's ga:sourcePath and ga:permalink \
                 must be literals"
            )
        };
        let path = path.value();
        ensure!(
            pages.contains(path),
            "ga:permalink {} names {path}, which is not a collected RDF file \
             with a page",
            link.value()
        );
        let pinned = route("index.md", Some(link.value()))?;
        ensure!(
            !pinned.is_empty(),
            "ga:permalink of {path} cannot claim the website root"
        );
        let declared = self.routes.len();
        match self.routes.entry(path.to_owned()) {
            Entry::Occupied(other) => {
                ensure!(
                    *other.get() == pinned,
                    "{path} has more than one ga:permalink ({})",
                    other.get()
                );
            },
            Entry::Vacant(entry) => {
                ensure!(
                    declared < MAX_PERMALINKS,
                    "the website declares more than {MAX_PERMALINKS} \
                     permalinks"
                );
                entry.insert(pinned);
            },
        }
        Ok(())
    }

    /// Give an ontology or concept scheme its slug.
    fn name(&mut self, statement: &Statement) -> Result<()> {
        let Term::NamedNode(root) = &statement.subject else {
            bail!("a ga:slug names an ontology or concept scheme by its IRI")
        };
        let Term::Literal(slug) = &statement.value else {
            bail!("the ga:slug of {root} must be a literal")
        };
        let slug = Slug::try_new(slug.value())?;
        match self.slugs.entry(root.clone()) {
            Entry::Occupied(other) => {
                ensure!(
                    *other.get() == slug,
                    "{root} has more than one ga:slug ({})",
                    other.get()
                );
            },
            Entry::Vacant(entry) => {
                entry.insert(slug);
            },
        }
        Ok(())
    }

    /// The values that are not used, once.
    pub(super) fn take_issues(&mut self) -> Vec<SiteIssue> {
        std::mem::take(&mut self.issues).into_values().collect()
    }

    /// The slug declared for the ontology or concept scheme `root`.
    pub(super) fn slug(&self, root: &NamedNode) -> Option<&Slug> {
        self.slugs.get(root)
    }

    /// The pinned route of the file at `relative`.
    pub(super) fn get(&self, relative: &str) -> Option<&str> {
        self.routes.get(relative).map(String::as_str)
    }
}
