//! Sibling websites of a family of documentation sites.
//!
//! A profile may declare `ga:siteRegistry`, an RDF list of
//! `ga:RegisteredSite` entries, each pairing a repository (`ga:repository`)
//! with the URL of the website published from it (`ga:url`). A Markdown link
//! to such a repository then leads to its website where the website has a
//! page for it: the repository itself leads to the site's home, and a
//! Markdown file beneath the site's content directory (`ga:contentSource`) at
//! its published reference (`ga:gitRef`, when declared) leads to that page.
//! For this website's own repository a page must also exist in this build.
//! Every other repository path, such as source code, stays on the host.
//! A site's `ga:termNamespace` maps term IRIs to its term pages.
use {
    super::repository_path::RepositoryPath,
    anyhow::{Result, bail, ensure},
    grapharch_core::reference::{
        NamespaceTarget,
        NamespaceTargets,
        TermNamespace,
        TermPage,
    },
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
    url::Url,
};

/// Most websites one registry lists.
const MAX_SITES: usize = 4096;
/// Most websites the footer's related-sites column lists.
pub(super) const FOOTER_SITES: usize = 64;
/// Most term namespaces one registered website declares.
const MAX_NAMESPACES: usize = 256;

/// Where a repository link leads.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Destination {
    /// A page of this website, by its source path below the content root.
    Local(String, Option<String>),
    /// A page of a sibling website.
    Sibling(Url),
}

#[derive(Clone, Debug)]
struct RegisteredSite {
    repository: RepositoryUrl,
    /// The `dct:title` a footer lists the site under.
    title:      Option<String>,
    site:       Url,
    content:    String,
    reference:  Option<String>,
    // bounded: MAX_NAMESPACES per site.
    namespaces: Vec<TermNamespace>,
}

/// A repository web URL, compared without a trailing slash or `.git`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RepositoryUrl {
    host: String,
    path: String,
}

impl RepositoryUrl {
    pub fn try_new(value: &str) -> Result<Self> {
        let url = Url::parse(value)?;
        ensure!(
            url.scheme() == "https" &&
                url.username().is_empty() &&
                url.password().is_none() &&
                url.query().is_none() &&
                url.fragment().is_none(),
            "registered repository {value} must be an HTTPS URL without \
             credentials, query or fragment"
        );
        let host = url
            .host_str()
            .ok_or_else(|| anyhow::anyhow!("repository {value} lacks a host"))?
            .to_ascii_lowercase();
        let path = url.path().trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        ensure!(
            path.matches('/').count() == 2 && !path.contains("//"),
            "registered repository {value} must name an owner and a repository"
        );
        Ok(Self { host, path: path.to_ascii_lowercase() })
    }

    /// The repository path of `url`, when `url` lies in this repository.
    fn locate<'a>(&self, url: &'a Url) -> Option<RepositoryPath<'a>> {
        if url.scheme() != "https" ||
            url.host_str().map(str::to_ascii_lowercase).as_deref() !=
                Some(self.host.as_str())
        {
            return None;
        }
        let path = url.path();
        let rest = path.get(self.path.len()..)?;
        if !path[..self.path.len()].eq_ignore_ascii_case(&self.path) ||
            !(rest.is_empty() || rest.starts_with('/'))
        {
            return None;
        }
        Some(RepositoryPath::parse(
            rest.trim_start_matches('/'),
        ))
    }
}

#[derive(Default)]
pub(super) struct SiteRegistry {
    // bounded: at most MAX_SITES registered websites.
    sites: Vec<RegisteredSite>,
    own:   Option<RepositoryUrl>,
    terms: NamespaceTargets,
}

impl SiteRegistry {
    /// The registered websites of `plan`, and which repository is its own.
    async fn sites(
        plan: &Plan,
    ) -> Result<(Vec<RegisteredSite>, Option<RepositoryUrl>)> {
        let Some(head) =
            plan.source.optional(&plan.profile, "siteRegistry").await?
        else {
            return Ok((Vec::new(), None));
        };
        let members =
            grapharch_core::rdf_list::RdfList::new(&plan.source, head)
                .resources("site registry")
                .await?;
        ensure!(
            members.len() <= MAX_SITES,
            "site registry exceeds {MAX_SITES} websites"
        );
        let mut sites: Vec<RegisteredSite> = Vec::new();
        for member in members {
            let site = RegisteredSite::read(plan, &member).await?;
            ensure!(
                !sites
                    .iter()
                    .any(|known| known.repository == site.repository),
                "site registry lists repository {} twice",
                site.repository.path
            );
            sites.push(site);
        }
        let own =
            match plan.source.optional(&plan.project, "repository").await? {
                Some(Term::NamedNode(repository)) => {
                    RepositoryUrl::try_new(repository.as_str()).ok()
                },
                _ => None,
            };
        Ok((sites, own))
    }

    /// The addresses of the registered websites other than this one.
    pub async fn other_websites(plan: &Plan) -> Result<Vec<Url>> {
        let (sites, own) = Self::sites(plan).await?;
        Ok(sites
            .into_iter()
            .filter(|site| own.as_ref() != Some(&site.repository))
            .map(|site| site.site)
            .collect()) // bounded: MAX_SITES.
    }

    pub async fn read(plan: &Plan) -> Result<Self> {
        let (sites, own) = Self::sites(plan).await?;
        let mut terms = NamespaceTargets::default();
        for site in &sites {
            for namespace in &site.namespaces {
                terms.add(NamespaceTarget {
                    namespace: namespace.clone(),
                    page:      TermPage::site(site.site.clone())?,
                })?;
            }
        }
        // Terms of known vocabularies that no registered website documents
        // link to their official specifications.
        grapharch_known_vocabularies::Registry::shipped()
            .await?
            .add_term_targets(&mut terms)?;
        Ok(Self { sites, own, terms })
    }

    /// Where the terms of each registered website's namespaces are
    /// documented.
    pub fn terms(&self) -> &NamespaceTargets { &self.terms }

    /// The registered websites other than this one, in registry order, as
    /// (label, website URL): the `dct:title`, else the repository path.
    pub fn siblings(&self) -> impl Iterator<Item = (&str, &Url)> {
        self.sites
            .iter()
            .filter(|site| self.own.as_ref() != Some(&site.repository))
            .map(|site| {
                (
                    site.title.as_deref().unwrap_or(
                        site.repository.path.trim_start_matches('/'),
                    ),
                    &site.site,
                )
            })
    }

    /// Where an absolute link leads, when it is a page of a registered
    /// website.
    pub fn destination(&self, url: &Url) -> Option<Destination> {
        self.sites.iter().find_map(|site| {
            let path = site.repository.locate(url)?;
            let own = self.own.as_ref() == Some(&site.repository);
            site.destination(&path, url.fragment(), own)
        })
    }
}

impl RegisteredSite {
    async fn read(plan: &Plan, entry: &NamedNode) -> Result<Self> {
        ensure!(
            plan.source.has_type(entry, "RegisteredSite").await?,
            "{entry} is not a declared ga:RegisteredSite"
        );
        let repository = match plan.source.optional(entry, "repository").await?
        {
            Some(Term::NamedNode(repository)) => {
                RepositoryUrl::try_new(repository.as_str())?
            },
            _ => bail!("registered site {entry} requires a ga:repository IRI"),
        };
        let site = Url::parse(&plan.source.text(entry, "url").await?)?;
        ensure!(
            matches!(site.scheme(), "https" | "http") &&
                site.host_str().is_some() &&
                site.query().is_none() &&
                site.fragment().is_none() &&
                site.path().ends_with('/'),
            "registered site {entry} ga:url must be an absolute HTTP(S) \
             directory URL"
        );
        let content = match plan.source.optional(entry, "contentSource").await?
        {
            None => String::new(),
            Some(Term::Literal(content)) => {
                let content = content.value().trim_matches('/');
                ensure!(
                    !content.split('/').any(|part| matches!(part, "." | "..")),
                    "registered site {entry} content directory must stay \
                     inside the repository"
                );
                content.to_owned()
            },
            Some(_) => {
                bail!(
                    "registered site {entry} ga:contentSource must be a \
                     literal"
                )
            },
        };
        let reference = match plan.source.optional(entry, "gitRef").await? {
            None => None,
            Some(Term::Literal(reference)) => {
                Some(reference.value().to_owned())
            },
            Some(_) => {
                bail!("registered site {entry} ga:gitRef must be a literal")
            },
        };
        let title = match plan
            .source
            .optional_by(
                entry,
                &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            )
            .await?
        {
            None => None,
            Some(Term::Literal(title)) if !title.value().trim().is_empty() => {
                Some(title.value().to_owned())
            },
            Some(_) => {
                bail!(
                    "registered site {entry} dct:title must be a nonempty \
                     literal"
                )
            },
        };
        let mut namespaces = Vec::new();
        let mut rows = plan.source.objects(entry, "termNamespace").await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(value) = &row["value"] else {
                bail!(
                    "registered site {entry} ga:termNamespace must be a \
                     literal"
                )
            };
            ensure!(
                namespaces.len() < MAX_NAMESPACES,
                "registered site {entry} declares more than {MAX_NAMESPACES} \
                 term namespaces"
            );
            namespaces.push(TermNamespace::try_new(value.value())?);
        }
        namespaces.sort();
        Ok(Self {
            repository,
            title,
            site,
            content,
            reference,
            namespaces,
        })
    }

    fn destination(
        &self,
        path: &RepositoryPath<'_>,
        fragment: Option<&str>,
        own: bool,
    ) -> Option<Destination> {
        let source = match path {
            RepositoryPath::Root => {
                return Some(
                    if own {
                        Destination::Local(String::new(), None)
                    } else {
                        Destination::Sibling(self.site.clone())
                    },
                );
            },
            RepositoryPath::File { reference, path } => {
                if self
                    .reference
                    .as_deref()
                    .is_some_and(|known| known != *reference)
                {
                    return None;
                }
                let source = if self.content.is_empty() {
                    *path
                } else {
                    path.strip_prefix(self.content.as_str())?
                        .strip_prefix('/')?
                };
                grapharch_core::page::PageFormat::stem(source)?;
                source
            },
            RepositoryPath::Other => return None,
        };
        if own {
            return Some(Destination::Local(
                source.to_owned(),
                fragment.map(str::to_owned),
            ));
        }
        let route = grapharch_core::page::route(source, None).ok()?;
        let mut url = self.site.join(&route).ok()?;
        url.set_fragment(fragment);
        Some(Destination::Sibling(url))
    }
}
