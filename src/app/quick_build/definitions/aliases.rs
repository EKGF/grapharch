//! Further addresses of a published edition (`ga:routeAlias`). A page there
//! redirects to the published page; a file that programs read is a copy,
//! since they do not follow a page's redirect.
use {
    super::{
        placement::{PlacedBuild, PlacedTarget},
        render::PublishedFile,
        revision::ContentRevision,
    },
    crate::registry::renderers::Publication,
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        specs::EditionRoute,
        view::RevisionView,
    },
    grapharch_render_engine::files::validate_artifact_path,
    grapharch_renderers_specification::EditionOutline,
    oxrdf::{NamedNode, Term},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
};

/// Most aliases of one target or revision.
const MAX_ALIASES: usize = 64;
/// Most ontologies with aliases in one edition.
const MAX_PAGES: usize = 1024;
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
/// The files that programs, and pages of other websites, read: data,
/// documents and images.
const COPIED: [&str; 24] = [
    "avif", "csv", "gif", "jpeg", "jpg", "json", "jsonl", "jsonld", "n3", "nq",
    "nt", "obo", "ofn", "omn", "owl", "owx", "pdf", "png", "rdf", "svg",
    "trig", "ttl", "webp", "yamlld",
];

/// A stated alias: a folder, without a leading `/` and with a trailing one,
/// or empty for the edition's own folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RouteAlias {
    /// From the website's root: `/spec/`.
    Website(String),
    /// From the folder of the edition: `specification/`.
    Edition(String),
}

impl RouteAlias {
    /// The `ga:routeAlias`es of `node`, in order.
    pub(super) async fn read(
        view: &RevisionView,
        node: &NamedNode,
    ) -> Result<Vec<Self>> {
        let mut stated = BTreeSet::new(); // bounded: MAX_ALIASES.
        let mut rows = view.objects(node, "routeAlias").await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(value) = &row["value"] else {
                bail!("{node} ga:routeAlias must be a literal")
            };
            ensure!(
                stated.len() < MAX_ALIASES,
                "{node} has more than {MAX_ALIASES} ga:routeAlias"
            );
            stated.insert(value.value().to_owned());
        }
        stated
            .iter()
            .map(|value| {
                Self::parse(value)
                    .with_context(|| format!("{node} ga:routeAlias {value:?}"))
            })
            .collect() // bounded: MAX_ALIASES.
    }

    fn parse(value: &str) -> Result<Self> {
        let folder = |path: &str| -> Result<String> {
            let path = path.strip_suffix('/').unwrap_or(path);
            Ok(EditionRoute::try_new(&format!("{path}/"))?
                .as_str()
                .to_owned())
        };
        Ok(match value.strip_prefix('/') {
            Some("") => Self::Website(String::new()),
            Some(path) => Self::Website(folder(path)?),
            None if matches!(value, "." | "./") => Self::Edition(String::new()),
            None => Self::Edition(folder(value.trim_start_matches("./"))?),
        })
    }

    /// The website folder that the alias gives an edition at `edition`.
    fn folder(&self, edition: &EditionRoute) -> String {
        match self {
            Self::Website(folder) => folder.clone(),
            Self::Edition(folder) => format!("{}{folder}", edition.as_str()),
        }
    }

    /// The website folder of an alias that is stated from the root.
    pub(super) fn website(&self) -> Option<&str> {
        match self {
            Self::Website(folder) => Some(folder),
            Self::Edition(_) => None,
        }
    }
}

/// The page of an edition that documents an ontology with aliases.
pub(in crate::app::quick_build) struct AliasedPage {
    title:   String,
    /// Beneath the edition's folder, or empty for the edition itself.
    folder:  String,
    // bounded: MAX_ALIASES.
    aliases: Vec<RouteAlias>,
}

impl AliasedPage {
    /// The ontologies in `view` that state a `ga:routeAlias`, with their
    /// pages in the edition that `outline` describes.
    pub(super) async fn read(
        view: &RevisionView,
        outline: &EditionOutline,
    ) -> Result<Vec<Self>> {
        // Targets, versions, images and authored pages have the property too.
        // A subject without any type is most likely a misspelt ontology.
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?subject WHERE {{ {} OPTIONAL {{ {} }} \
                 FILTER(!BOUND(?type) || ?type = <{OWL_ONTOLOGY}>) }} ORDER \
                 BY ?subject",
                view.pattern(
                    &format!("?subject {} ?alias", term("routeAlias")),
                    0
                ),
                view.pattern(&format!("?subject <{RDF_TYPE}> ?type"), 1),
            ))
            .await?;
        let mut pages = Vec::new(); // bounded: MAX_PAGES.
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(ontology) = &row["subject"] else {
                bail!("a resource with ga:routeAlias must have an IRI")
            };
            let page = outline
                .pages
                .iter()
                .find(|page| page.ontology.as_ref() == Some(ontology));
            let (title, folder) = match page {
                Some(page) => (&page.title, page.folder.clone()),
                None if outline.ontology.as_ref() == Some(ontology) => {
                    (&outline.title, String::new())
                },
                None => {
                    bail!(
                        "{ontology} states ga:routeAlias, but {:?} has no \
                         page of its own for an ontology with this IRI",
                        outline.title
                    )
                },
            };
            ensure!(
                pages.len() < MAX_PAGES,
                "more than {MAX_PAGES} ontologies state ga:routeAlias"
            );
            pages.push(Self {
                title: title.clone(),
                folder,
                aliases: RouteAlias::read(view, ontology).await?,
            });
        }
        Ok(pages)
    }
}

impl PlacedBuild {
    fn version_aliases(&self) -> &[RouteAlias] {
        self.build
            .version
            .as_ref()
            .map_or(&[][..], |version| &version.aliases)
    }

    /// Those of `aliases` that this build gives. A website address is one of
    /// a declared version: a preview has the same targets and ontologies and
    /// would claim it too.
    fn given<'a>(
        &self,
        aliases: &'a [RouteAlias],
    ) -> impl Iterator<Item = &'a RouteAlias> + use<'a> {
        let preview = self
            .build
            .version
            .as_ref()
            .is_some_and(ContentRevision::is_preview);
        aliases
            .iter()
            .filter(move |alias| !preview || alias.website().is_none())
    }

    /// The further website folders of `target`, before anything is rendered:
    /// its own aliases and, for the edition, those of the version and of its
    /// pages.
    // bounded: MAX_ALIASES for the target, the version and each page.
    pub(super) fn alias_folders(&self, target: &PlacedTarget) -> Vec<String> {
        // Rendering reports aliases without an edition.
        let Some(edition) = self.edition() else {
            return Vec::new()
        };
        let (versions, pages) = if edition.target.iri == target.target.iri {
            (self.version_aliases(), &self.pages[..])
        } else {
            (&[][..], &[][..])
        };
        self.given(&target.target.aliases)
            .chain(versions)
            .chain(pages.iter().flat_map(|page| self.given(&page.aliases)))
            .map(|alias| alias.folder(&edition.route))
            .collect()
    }
}

/// What an alias leads to.
#[derive(Debug, PartialEq, Eq)]
struct Destination {
    /// The published file, from the website's root.
    file:  String,
    title: String,
}

/// The files at the aliases of a website's editions.
#[derive(Default)]
pub(super) struct EditionAliases {
    // bounded: the website's artifact budget, checked when they are written.
    files: BTreeMap<String, Destination>,
}

impl EditionAliases {
    /// Add the aliases of `placed`, whose targets published `targets`.
    pub(super) fn add(
        &mut self,
        placed: &PlacedBuild,
        targets: &[Vec<PublishedFile>],
    ) -> Result<()> {
        let versions = placed.version_aliases();
        if versions.is_empty() &&
            placed.pages.is_empty() &&
            placed
                .targets
                .iter()
                .all(|target| target.target.aliases.is_empty())
        {
            return Ok(());
        }
        let edition = placed.edition().with_context(|| {
            format!(
                "{} has ga:routeAlias and no specification that is published \
                 there",
                placed.project()
            )
        })?;
        let title = placed
            .outline
            .as_ref()
            .map_or("the specification", |outline| &outline.title);
        // Everything beneath the edition's folder, its aliases included.
        // bounded: the targets' artifact budgets.
        let mut beneath: BTreeMap<String, &str> = BTreeMap::new();
        for file in targets.iter().flatten() {
            if let Some(path) = file.file.strip_prefix(edition.route.as_str()) {
                beneath.insert(path.to_owned(), &file.file);
            }
        }
        for (target, files) in placed.targets.iter().zip(targets) {
            for alias in placed.given(&target.target.aliases) {
                let folder = alias.folder(&edition.route);
                for file in files {
                    let address = format!("{folder}{}", file.path);
                    if self.insert(address, &file.file, title)? &&
                        let RouteAlias::Edition(folder) = alias
                    {
                        beneath
                            .entry(format!("{folder}{}", file.path))
                            .or_insert(&file.file);
                    }
                }
            }
        }
        for page in &placed.pages {
            let own: Vec<(String, &str)> = targets
                .iter()
                .flatten()
                .filter_map(|file| {
                    let path = file
                        .file
                        .strip_prefix(edition.route.as_str())?
                        .strip_prefix(&page.folder)?;
                    Some((path.to_owned(), file.file.as_str()))
                })
                .collect(); // bounded: the targets' artifact budgets.
            for alias in placed.given(&page.aliases) {
                let folder = alias.folder(&edition.route);
                for (path, file) in &own {
                    if self.insert(
                        format!("{folder}{path}"),
                        file,
                        &page.title,
                    )? && let RouteAlias::Edition(folder) = alias
                    {
                        beneath
                            .entry(format!("{folder}{path}"))
                            .or_insert(file);
                    }
                }
            }
        }
        for alias in versions {
            let folder = alias.folder(&edition.route);
            for (path, file) in &beneath {
                self.insert(format!("{folder}{path}"), file, title)?;
            }
        }
        Ok(())
    }

    /// Lead `address` to `file`, unless it is of a kind that only the
    /// published pages use, such as their style sheet.
    fn insert(
        &mut self,
        address: String,
        file: &str,
        title: &str,
    ) -> Result<bool> {
        if !Self::is_page(file) && !Self::is_copied(file) {
            return Ok(false);
        }
        let destination =
            Destination { file: file.to_owned(), title: title.to_owned() };
        if let Some(other) = self.files.get(&address) &&
            other.file != destination.file
        {
            bail!(
                "ga:routeAlias leads {address} to both {} and {file}",
                other.file
            )
        }
        self.files.insert(address, destination);
        Ok(true)
    }

    fn is_page(file: &str) -> bool { file.ends_with(".html") }

    pub(super) fn is_copied(file: &str) -> bool {
        Path::new(file)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                COPIED.contains(&extension.to_ascii_lowercase().as_str())
            })
    }

    /// Write the files into the complete `website`.
    pub(super) async fn write(self, website: &mut Publication) -> Result<()> {
        if self.files.is_empty() {
            return Ok(());
        }
        // Some file systems hold no two names that differ only in case.
        let published: BTreeSet<String> = website
            .manifest
            .files
            .iter()
            .map(|file| file.to_ascii_lowercase())
            .collect(); // bounded: the website's artifact budget.
        for (address, destination) in &self.files {
            validate_artifact_path(address)?;
            let lower = address.to_ascii_lowercase();
            let mut taken = std::iter::once(lower.as_str())
                .chain(lower.match_indices('/').map(|(at, _)| &lower[..at]));
            if let Some(taken) = taken.find(|path| published.contains(*path)) {
                bail!(
                    "ga:routeAlias leads {address} to {}, but the website \
                     publishes {taken}",
                    destination.file
                )
            }
        }
        website.adopt(self.files.keys().cloned()).await?;
        for (address, destination) in &self.files {
            let path = website.directory.join(address);
            let folder = path.parent().context("a file has a folder")?;
            async_fs_io::ensure_dir(folder).await?;
            if Self::is_page(address) {
                let up = "../".repeat(address.matches('/').count());
                let page = destination
                    .file
                    .strip_suffix("index.html")
                    .filter(|folder| folder.is_empty() || folder.ends_with('/'))
                    .unwrap_or(&destination.file);
                let html = grapharch_renderers_website::redirect_page(
                    &format!("{up}{page}"),
                    &destination.title,
                )?;
                async_fs_io::write_bytes(&path, html.as_bytes()).await?;
            } else {
                async_fs_io::copy(
                    website.directory.join(&destination.file),
                    &path,
                )
                .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alias_starts_at_the_website_or_at_the_edition() -> Result<()> {
        let edition = EditionRoute::try_new("spec/main/")?;
        for (stated, folder) in [
            ("/spec/", "spec/"),
            ("/spec/archive/1.0", "spec/archive/1.0/"),
            ("specification/", "spec/main/specification/"),
            ("./", "spec/main/"),
            ("/", ""),
        ] {
            assert_eq!(
                RouteAlias::parse(stated)?.folder(&edition),
                folder,
                "{stated}"
            );
        }
        for stated in ["", "//", "../spec/", "/spec//x/", "https://e.org/"] {
            assert!(RouteAlias::parse(stated).is_err(), "{stated}");
        }
        Ok(())
    }
}
