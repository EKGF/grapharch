//! The addresses of a website's pages. When two files have the same address,
//! one of them is published and the other is reported.
use {
    anyhow::{Result, bail},
    grapharch_core::{
        namespace::{RDF_TYPE, term},
        page::{PageFormat, route},
        site_issue::SiteIssue,
        view::RevisionView,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::collections::{BTreeMap, BTreeSet, btree_map::Entry},
};

/// A page and its address. The first in order keeps the address.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AddressedPage {
    /// Whether the page has a file. The website cannot do without the pages
    /// that it makes itself, such as the overview of a chapter.
    authored: bool,
    /// Whether another part of the website needs this page.
    optional: bool,
    /// Whether the address follows from the file's name, and is not one that
    /// the page or the build states.
    by_name:  bool,
    format:   PageFormat,
    /// Whether it is the README of a folder, which often has an index page
    /// for its website.
    readme:   bool,
    path:     String,
    route:    String,
    page:     NamedNode,
}

impl AddressedPage {
    fn new(
        page: NamedNode,
        path: String,
        address: String,
        needed: Option<&str>,
        authored: bool,
    ) -> Option<Self> {
        Some(Self {
            authored,
            optional: needed != Some(path.as_str()),
            by_name: route(&path, None).is_ok_and(|own| own == address),
            format: PageFormat::of(path.as_ref())?,
            readme: PageFormat::stem(&path)
                .is_some_and(|stem| stem.rsplit('/').next() == Some("README")),
            path,
            route: address,
            page,
        })
    }

    /// The website address as every file system tells it apart: some hold no
    /// two names that differ only in upper and lower case.
    fn key(&self) -> String { self.route.to_ascii_lowercase() }

    /// A digest of the title and the text.
    async fn content(&self, view: &RevisionView) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        digest.update(
            grapharch_render_engine::page_title(view, &self.page).await?,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?body WHERE {{ {} }} ORDER BY ?order",
                view.pattern(
                    &format!(
                        "?part <{RDF_TYPE}> {} ; {} {} ; {} ?order ; {} ?body",
                        term("Fragment"),
                        term("partOf"),
                        self.page,
                        term("order"),
                        term("body")
                    ),
                    0
                )
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(body) = &row["body"] else {
                bail!("fragment body must be a literal")
            };
            digest.update([0]);
            digest.update(body.value());
        }
        Ok(digest.finalize().into())
    }
}

/// A page that is not published, and the one that has its address.
struct Claim {
    dropped: AddressedPage,
    kept:    AddressedPage,
    /// Both files have the same title and text.
    same:    bool,
}

/// A former address that does not redirect to its page, because another page
/// has it, or a former address of another page.
struct ClaimedAlias {
    alias: String,
    path:  String,
}

/// Which pages of a website have an address, and which lose theirs to another
/// page.
pub(crate) struct PageAddresses {
    // bounded: the discovery source budget.
    claims:  BTreeMap<NamedNode, Claim>,
    // bounded: the former addresses of the pages.
    aliases: Vec<ClaimedAlias>,
}

impl PageAddresses {
    /// The pages of `view` that have an address, and the authored pages that
    /// lose theirs. A page that the website makes itself keeps its address,
    /// then the one at the path `needed`, then one that states its address,
    /// then a Markdown page before an MDX page, then another page before a
    /// README, and then the first in path order.
    async fn assign(
        view: &RevisionView,
        needed: Option<&str>,
    ) -> Result<(
        BTreeMap<String, AddressedPage>,
        Vec<AddressedPage>,
    )> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page ?path ?route ?generated WHERE {{ {} \
                 OPTIONAL {{ {{ {} }} UNION {{ {} }} BIND(true AS ?generated) \
                 }} }}",
                view.pattern(
                    &format!(
                        "?page <{RDF_TYPE}> {} ; {} ?path ; {} ?route",
                        term("Page"),
                        term("sourcePath"),
                        term("route")
                    ),
                    0
                ),
                view.pattern(&format!("?page {} ?section", term("section")), 1),
                view.pattern(
                    &format!(
                        "?page <{RDF_TYPE}> {}",
                        term("ChapterLandingPage")
                    ),
                    2
                )
            ))
            .await?;
        // bounded: the discovery source budget.
        let mut kept: BTreeMap<String, AddressedPage> = BTreeMap::new();
        let mut dropped = Vec::new(); // bounded: the discovery source budget.
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(page),
                Term::Literal(path),
                Term::Literal(address),
            ) = (&row["page"], &row["path"], &row["route"])
            else {
                bail!("a page has an IRI, a source path and a route")
            };
            let Some(mut page) = AddressedPage::new(
                page.clone(),
                path.value().to_owned(),
                address.value().to_owned(),
                needed,
                row.get("generated").is_none(),
            ) else {
                continue;
            };
            match kept.entry(page.key()) {
                Entry::Vacant(free) => {
                    free.insert(page);
                },
                Entry::Occupied(mut holder) => {
                    if page < *holder.get() {
                        std::mem::swap(holder.get_mut(), &mut page);
                    }
                    if page.authored {
                        dropped.push(page);
                    }
                },
            }
        }
        Ok((kept, dropped))
    }

    /// The page at the root of the website, if there is one.
    pub(crate) async fn home(view: &RevisionView) -> Result<Option<NamedNode>> {
        let (mut kept, _) = Self::assign(view, None).await?;
        Ok(kept.remove("").map(|home| home.page))
    }

    /// The paths of the pages that are not published.
    pub(crate) async fn left_out(
        view: &RevisionView,
    ) -> Result<BTreeSet<String>> {
        let (_, dropped) = Self::assign(view, None).await?;
        Ok(dropped.into_iter().map(|page| page.path).collect())
    }

    /// Give each address to one page.
    pub(super) async fn read(
        view: &RevisionView,
        needed: Option<&str>,
    ) -> Result<Self> {
        let (kept, dropped) = Self::assign(view, needed).await?;
        let mut claims = BTreeMap::new(); // bounded: as `dropped`.
        for dropped in dropped {
            let kept = kept[&dropped.key()].clone();
            let same =
                dropped.content(view).await? == kept.content(view).await?;
            claims.insert(dropped.page.clone(), Claim {
                dropped,
                kept,
                same,
            });
        }
        let taken = kept.into_keys().collect();
        let aliases = Self::claimed_aliases(view, taken, &claims).await?;
        Ok(Self { claims, aliases })
    }

    /// The former addresses that are in `taken`, or that an earlier page has.
    /// Those of a part of a page come first, as in the website's redirects.
    async fn claimed_aliases(
        view: &RevisionView,
        mut taken: BTreeSet<String>,
        claims: &BTreeMap<NamedNode, Claim>,
    ) -> Result<Vec<ClaimedAlias>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?owner ?alias ?path WHERE {{ {} OPTIONAL {{ \
                 {} }} }} ORDER BY BOUND(?path) ?path ?alias",
                view.pattern(
                    &format!("?owner {} ?alias", term("routeAlias")),
                    0
                ),
                view.pattern(
                    &format!(
                        "?owner <{RDF_TYPE}> {} ; {} ?path",
                        term("Page"),
                        term("sourcePath")
                    ),
                    1
                )
            ))
            .await?;
        let mut claimed = Vec::new(); // bounded: the former addresses of the pages.
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(owner), Term::Literal(alias)) =
                (&row["owner"], &row["alias"])
            else {
                bail!("a former address is a literal of a page")
            };
            if claims.contains_key(owner) ||
                taken.insert(alias.value().to_ascii_lowercase())
            {
                continue;
            }
            if let Some(Term::Literal(path)) = row.get("path") {
                claimed.push(ClaimedAlias {
                    alias: alias.value().to_owned(),
                    path:  path.value().to_owned(),
                });
            }
        }
        Ok(claimed)
    }

    /// Whether `page` is not published.
    pub(super) fn drops(&self, page: &NamedNode) -> bool {
        self.claims.contains_key(page)
    }

    /// The files that have the same content as the page at their address. A
    /// link to such a file leads to that page.
    pub(super) fn copies(&self) -> impl Iterator<Item = Quad> {
        self.claims
            .values()
            .filter(|claim| claim.same)
            .map(|claim| {
                Quad::new(
                    claim.kept.page.clone(),
                    term("copySourcePath"),
                    Literal::new_simple_literal(&claim.dropped.path),
                    GraphName::DefaultGraph,
                )
            })
    }

    pub(super) fn issues(self) -> impl Iterator<Item = SiteIssue> {
        let aliases =
            self.aliases
                .into_iter()
                .map(|ClaimedAlias { alias, path }| {
                    SiteIssue::ClaimedPageAlias { alias, path }
                });
        self.claims
            .into_values()
            .map(|Claim { dropped, kept, .. }| {
                SiteIssue::ClaimedPageAddress {
                    same_case: dropped.route == kept.route,
                    route:     kept.route,
                    kept:      if kept.authored {
                        kept.path
                    } else {
                        "a page that GraphArch makes".to_owned()
                    },
                    dropped:   dropped.path,
                }
            })
            .chain(aliases)
    }
}

#[cfg(test)]
mod tests {
    use {super::AddressedPage, oxrdf::NamedNode};

    #[test]
    fn a_stated_address_goes_before_a_name_and_markdown_before_mdx() {
        let order = |needed: Option<&str>| {
            let mut pages = [
                ("a/index.md", "a/"),
                ("a.mdx", "a/"),
                ("a/README.md", "a/"),
                ("A.md", "A/"),
                ("z.md", "a/"),
                ("a.md", "a/"),
            ]
            .map(|(path, route)| {
                AddressedPage::new(
                    NamedNode::new_unchecked("urn:page"),
                    path.into(),
                    route.into(),
                    needed,
                    true,
                )
                .unwrap()
            });
            assert!(pages.iter().all(|page| page.key() == "a/"));
            pages.sort();
            pages.map(|page| page.path)
        };
        assert_eq!(order(None), [
            "z.md",
            "A.md",
            "a.md",
            "a/index.md",
            "a/README.md",
            "a.mdx"
        ]);
        assert_eq!(order(Some("a/index.md"))[0], "a/index.md");
    }
}
