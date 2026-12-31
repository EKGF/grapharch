//! The documented software project, read from the repository facts in the
//! pinned graph, for canonical repository pages and resource links.
mod packages;
mod presentation;
mod python;

use {
    super::catalog::Catalog,
    anyhow::Result,
    grapharch_core::{
        namespace::term,
        repository::package::Ecosystem,
        view::RevisionView,
    },
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
};

const DOAP: &str = "http://usefulinc.com/ns/doap#";
const SCHEMA: &str = "https://schema.org/";
/// Most registry or reference links shown.
const MAX_LINKS: usize = 16;
/// Most registry pages the README links or workflows publish to.
const MAX_CONFIRMED: usize = 8192;

fn predicate(namespace: &str, local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{namespace}{local}"))
}

/// One labelled link of the project facts.
pub(super) struct FactLink {
    pub(super) label: String,
    pub(super) url:   String,
}

/// What the website shows about the documented software project.
#[derive(Default)]
pub(super) struct Software {
    pub(super) version:      Option<String>,
    pub(super) license:      Option<(String, Option<String>)>,
    pub(super) links:        Vec<FactLink>, // bounded: MAX_LINKS.
    pub(super) listings:     Vec<FactLink>, // bounded: MAX_LINKS.
    pub(super) licenses:     Vec<FactLink>, // bounded: MAX_LINKS.
    pub(super) contributing: Option<FactLink>,
    /// Workspace packages with their own versions, when there is no single
    /// project version.
    pub(super) packages:     Vec<PackageFact>, // bounded: MAX_PACKAGES.
}

/// Most workspace packages listed on the home page.
const MAX_PACKAGES: usize = 64;

/// One package of a workspace: name, version and registry page.
pub(super) struct PackageFact {
    pub(super) name:    String,
    manifest:           String,
    description:        Option<String>,
    python:             python::PackageMetadata,
    pub(super) version: Option<String>,
    ecosystem:          Option<Ecosystem>,
    /// The package's registry page, when something shows that it exists.
    listing:            Option<String>,
    reference:          Option<String>,
    /// Whether the package installs a command.
    executable:         bool,
}

impl Software {
    /// The version of the software `project`: the one its manifest declares,
    /// else the latest tag of its repository.
    pub(super) async fn version(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<String>> {
        let literal = |term: Option<Term>| {
            match term {
                Some(Term::Literal(value)) => Some(value.value().to_owned()),
                _ => None,
            }
        };
        let declared = literal(
            view.optional_by(project, &predicate(SCHEMA, "softwareVersion"))
                .await?,
        );
        if declared.is_some() {
            return Ok(declared);
        }
        match view
            .optional_by(project, &predicate(DOAP, "repository"))
            .await?
        {
            Some(Term::NamedNode(repository)) => {
                Ok(literal(
                    view.optional(&repository, "latestTag").await?,
                ))
            },
            _ => Ok(None),
        }
    }

    pub(super) async fn read(
        plan: &Plan,
        catalog: &Catalog,
    ) -> Result<Option<Self>> {
        let view = &plan.source;
        let Some(Term::NamedNode(project)) =
            view.optional(&plan.project, "softwareProject").await?
        else {
            return Ok(None);
        };
        let literal = |term: Option<Term>| {
            match term {
                Some(Term::Literal(value)) => Some(value.value().to_owned()),
                _ => None,
            }
        };
        let iri = |term: Option<Term>| {
            match term {
                Some(Term::NamedNode(node)) => Some(node.into_string()),
                _ => None,
            }
        };
        let mut software = Self {
            version: Self::version(view, &project).await?,
            ..Self::default()
        };
        let confirmed = Self::confirmed_listings(plan).await?;
        software.packages = Self::packages(view, &project, &confirmed).await?;
        if let Some(expression) =
            literal(view.optional(&project, "licenseExpression").await?)
        {
            let url = iri(view
                .optional_by(&project, &predicate(DOAP, "license"))
                .await?);
            software.license = Some((expression, url));
        }
        if let Some(Term::NamedNode(repository)) = view
            .optional_by(&project, &predicate(DOAP, "repository"))
            .await? &&
            let Some(url) = iri(view
                .optional_by(&repository, &predicate(DOAP, "browse"))
                .await?)
        {
            software.push("Repository", url);
        }
        if let Some(url) = iri(view
            .optional_by(&project, &predicate(DOAP, "bug-database"))
            .await?)
        {
            software.push("Issues", url);
        }
        if let Some(url) = iri(view
            .optional_by(&project, &predicate(SCHEMA, "discussionUrl"))
            .await?)
        {
            software.push("Discussions", url);
        }
        if let Some(Term::NamedNode(release)) = view
            .optional_by(&project, &predicate(DOAP, "release"))
            .await? &&
            let Some(url) =
                iri(view.optional(&release, "releaseNotes").await?)
        {
            let tag = literal(
                view.optional_by(&release, &predicate(DOAP, "revision"))
                    .await?,
            );
            software.push(
                &format!("Release {}", tag.unwrap_or_default()),
                url,
            );
        }
        if let Some(url) = iri(view
            .optional_by(&project, &predicate(DOAP, "homepage"))
            .await?)
        {
            software.push("Homepage", url);
        }
        if let Some(Term::NamedNode(package)) =
            view.optional(&project, "primaryPackage").await?
        {
            if let Some(url) =
                iri(view.optional(&package, "registryPage").await?) &&
                confirmed.contains(&url)
            {
                software.push_listing(url);
            }
            if let Some(url) =
                iri(view.optional(&package, "apiReference").await?)
            {
                software.push(&registry_label("API reference", &url), url);
            }
        }
        let license = term("RepositoryLicense");
        let contributing = term("ContributionGuide");
        let listing = term("PackageRegistryListing");
        let resources = view.pattern(
            &format!(
                "{} {} ?resource",
                plan.project,
                term("repositoryResource")
            ),
            0,
        );
        let types = view.pattern("?resource a ?kind", 1);
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?resource ?kind WHERE {{
                VALUES ?kind {{ {license} {contributing} {listing} }}
                {resources} {types}
            }} ORDER BY ?resource ?kind"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(resource), Term::NamedNode(kind)) =
                (&row["resource"], &row["kind"])
            else {
                anyhow::bail!("repository resource and its type must be IRIs");
            };
            if kind == &listing {
                let url = url::Url::parse(resource.as_str())?;
                anyhow::ensure!(
                    matches!(url.scheme(), "http" | "https") && url.has_host(),
                    "invalid registry listing URL: {resource}"
                );
                if confirmed.contains(resource.as_str()) {
                    software.push_listing(resource.as_str().to_owned());
                }
            } else if let Some(page) = catalog.pages.get(resource.as_str()) {
                if kind == &license && software.licenses.len() < MAX_LINKS {
                    software.licenses.push(FactLink {
                        label: page.source.clone(),
                        url:   page.route.clone(),
                    });
                } else if kind == &contributing {
                    software.contributing = Some(FactLink {
                        label: "Contributing guide".into(),
                        url:   page.route.clone(),
                    });
                }
            }
        }
        software.licenses.sort_by(|a, b| a.label.cmp(&b.label));
        Ok(Some(software))
    }

    /// The registry pages something shows to exist: the README links them, or
    /// a workflow publishes to them. A manifest alone proves neither.
    async fn confirmed_listings(
        plan: &Plan,
    ) -> Result<std::collections::HashSet<String>> {
        let linked = plan.source.pattern(
            &format!(
                "?reference {} ?listing",
                term("linkedRegistryListing")
            ),
            0,
        );
        let published = plan.source.pattern(
            &format!(
                "?deliverable {} ?listing",
                term("publishedListing")
            ),
            1,
        );
        let mut confirmed = std::collections::HashSet::new(); // bounded: MAX_CONFIRMED.
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT DISTINCT ?listing WHERE {{ {{ {linked} }} UNION {{ \
                 {published} }} }}"
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(listing) = &row["listing"] {
                anyhow::ensure!(
                    confirmed.len() < MAX_CONFIRMED,
                    "repository registry observations exceed budget"
                );
                confirmed.insert(listing.as_str().to_owned());
            }
        }
        Ok(confirmed)
    }

    async fn packages(
        view: &RevisionView,
        project: &NamedNode,
        confirmed: &std::collections::HashSet<String>,
    ) -> Result<Vec<PackageFact>> {
        let mut packages = Vec::new(); // bounded: MAX_PACKAGES.
        let mut rows = view.objects(project, "codePackage").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(package) = &row["value"] else {
                continue
            };
            if packages.len() == MAX_PACKAGES {
                break;
            }
            let text = |term: Option<Term>| {
                match term {
                    Some(Term::Literal(value)) => {
                        Some(value.value().to_owned())
                    },
                    Some(Term::NamedNode(node)) => Some(node.into_string()),
                    _ => None,
                }
            };
            let Some(name) = text(
                view.optional_by(package, &predicate(DOAP, "name")).await?,
            ) else {
                continue;
            };
            packages.push(PackageFact {
                name,
                manifest: view.text(package, "manifestPath").await?,
                description: text(
                    view.optional_by(package, &predicate(DOAP, "shortdesc"))
                        .await?,
                ),
                python: python::PackageMetadata::read(view, package).await?,
                version: text(
                    view.optional_by(
                        package,
                        &predicate(SCHEMA, "softwareVersion"),
                    )
                    .await?,
                ),
                ecosystem: match view.optional(package, "ecosystem").await? {
                    Some(Term::NamedNode(kind)) => {
                        Ecosystem::ALL
                            .into_iter()
                            .find(|ecosystem| term(ecosystem.term()) == kind)
                    },
                    _ => None,
                },
                listing: text(view.optional(package, "registryPage").await?)
                    .filter(|url| confirmed.contains(url)),
                reference: text(view.optional(package, "apiReference").await?),
                executable: PackageFact::executable(view, package).await?,
            });
        }
        packages.sort_by(|a, b| {
            (&a.name, &a.manifest).cmp(&(&b.name, &b.manifest))
        });
        Ok(packages)
    }

    fn push(&mut self, label: &str, url: String) {
        if self.links.len() < MAX_LINKS &&
            !self.links.iter().any(|link| link.url == url)
        {
            self.links
                .push(FactLink { label: label.trim().to_owned(), url });
        }
    }

    fn push_listing(&mut self, url: String) {
        if self.listings.len() >= MAX_LINKS ||
            self.listings.iter().any(|link| link.url == url)
        {
            return;
        }
        self.listings
            .push(FactLink { label: registry_label("Registry", &url), url });
    }
}

/// Name a registry link by its host, such as `crates.io` or `docs.rs`.
fn registry_label(fallback: &str, url: &str) -> String {
    match url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
    {
        Some(host) => {
            match host.trim_start_matches("www.") {
                "npmjs.com" => "npm".into(),
                "pypi.org" => "PyPI".into(),
                host => host.to_owned(),
            }
        },
        None => fallback.to_owned(),
    }
}
